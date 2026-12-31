// Compiled only for the isolated live probe. The VZ main queue owns the
// consumer and AppKit; never expose a writable staging mapping to the view.
#import <AppKit/AppKit.h>
#include <sys/socket.h>
#include <fcntl.h>
#include <unistd.h>
#include <zlib.h>
#include "live_wire.h"

static NSWindow *liveWindow;
static NSImageView *liveView;
static dispatch_source_t liveSource;
static uint32_t consumed;
static int stageFD;
static NSString *stagePath;
static void liveFail(const char *reason){
    fprintf(stderr,"LIVE failure: %s\n",reason);
    exit(2);
}
static void showFrame(NSData *snapshot){
    CGDataProviderRef provider=CGDataProviderCreateWithCFData((__bridge CFDataRef)snapshot);
    CGColorSpaceRef space=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGImageRef image=CGImageCreate(540,960,8,32,2160,space,
        kCGBitmapByteOrder32Big|kCGImageAlphaLast,provider,NULL,false,kCGRenderingIntentDefault);
    CGColorSpaceRelease(space);
    CGDataProviderRelease(provider);
    if(!image)liveFail("CGImage");
    liveView.image=[[NSImage alloc] initWithCGImage:image size:NSMakeSize(540,960)];
    CGImageRelease(image);
    if(!liveWindow.visible)[liveWindow orderFrontRegardless];
    [liveWindow display];
    if(!liveWindow.visible)liveFail("window not visible");
}
static void consume(int fd,struct notification msg){
    if(vm.state!=VZVirtualMachineStateRunning || msg.kind!=FRAME_READY ||
       msg.seq!=consumed+1 || msg.seq>FRAME_COUNT || msg.slot!=consumed%3)
        liveFail("invalid state or sequence");
    const size_t bytes=540*960*4;
    off_t offset=(8+2*msg.slot)<<20;
    NSMutableData *snapshot=[NSMutableData dataWithLength:bytes];
    if(pread(stageFD,snapshot.mutableBytes,bytes,offset)!=bytes ||
       crc32(0,snapshot.bytes,(uInt)bytes)!=msg.crc)liveFail("short or torn frame");
    if(msg.seq==1 || msg.seq==FRAME_COUNT){
        NSString *path=[stagePath stringByAppendingFormat:@".%u",msg.seq];
        if(![snapshot writeToFile:path atomically:YES])liveFail("snapshot write");
    }
    if(liveWindow)showFrame(snapshot);
    if(vm.state!=VZVirtualMachineStateRunning)liveFail("VM stopped before ACK");
    fprintf(stderr,"LIVE running seq=%u slot=%u crc=%08x window=%d t=%.3f\n",
            msg.seq,msg.slot,msg.crc,liveWindow!=nil,NSProcessInfo.processInfo.systemUptime);
    msg.kind=FRAME_ACK;
    if(write(fd,&msg,sizeof msg)!=sizeof msg)liveFail("ACK write");
    consumed++;
    if(consumed==FRAME_COUNT){
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW,600*NSEC_PER_MSEC),dispatch_get_main_queue(),^{
            if(vm.state!=VZVirtualMachineStateRunning)liveFail("guest stopped early");
            if(liveWindow){
                [liveWindow close];
                fprintf(stderr,"LIVE window closed\n");
            }
            fprintf(stderr,"LIVE complete before exit t=%.3f\n",NSProcessInfo.processInfo.systemUptime);
            exit(0);
        });
    }
}
static VZVirtioConsoleDeviceSerialPortConfiguration *livePort(void){
    stagePath=NSProcessInfo.processInfo.environment[@"GW_PIPE_STAGE"];
    if(!stagePath || (stageFD=open(stagePath.fileSystemRepresentation,O_RDONLY|O_CLOEXEC))<0)
        liveFail("stage open");
    if([NSProcessInfo.processInfo.environment[@"GW_LIVE"] isEqualToString:@"window"]){
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
        liveWindow=[[NSWindow alloc] initWithContentRect:NSMakeRect(0,0,324,576)
            styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
        liveWindow.releasedWhenClosed=NO;
        liveWindow.title=@"Gawai • HWC2 live test";
        liveView=[[NSImageView alloc] initWithFrame:liveWindow.contentView.bounds];
        liveView.imageScaling=NSImageScaleProportionallyUpOrDown;
        liveWindow.contentView=liveView;
        [liveWindow center];
    }
    int pair[2];
    if(socketpair(AF_UNIX,SOCK_STREAM,0,pair))liveFail("socketpair");
    int fd=pair[0];
    NSFileHandle *ep=[[NSFileHandle alloc] initWithFileDescriptor:pair[1] closeOnDealloc:YES];
    VZVirtioConsoleDeviceSerialPortConfiguration *port=[[VZVirtioConsoleDeviceSerialPortConfiguration alloc] init];
    port.attachment=[[VZFileHandleSerialPortAttachment alloc] initWithFileHandleForReading:ep fileHandleForWriting:ep];
    liveSource=dispatch_source_create(DISPATCH_SOURCE_TYPE_READ,fd,0,dispatch_get_main_queue());
    dispatch_source_set_event_handler(liveSource,^{ @autoreleasepool {
        static struct notification msg;
        static size_t used;
        ssize_t n=recv(fd,(char*)&msg+used,sizeof msg-used,MSG_DONTWAIT);
        if(n<0 && (errno==EAGAIN || errno==EINTR))return;
        if(n<=0)liveFail("channel closed");
        used+=n;
        if(used==sizeof msg){consume(fd,msg);used=0;}
    }});
    dispatch_resume(liveSource);
    return port;
}
