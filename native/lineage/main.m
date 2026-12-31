#import <AppKit/AppKit.h>
#import <Virtualization/Virtualization.h>
#include <unistd.h>
#include <sys/file.h>
#include <sys/stat.h>
static VZVirtualMachine *vm;
static NSWindow *window;
#import "desktop.h"
static NSURL *local(NSString *name) {return [NSURL fileURLWithPath:name];}
int main(int argc, char **argv) { @autoreleasepool {
    BOOL appCheck=argc==2 && !strcmp(argv[1],"--app-check");
    BOOL desktop=[NSBundle.mainBundle.bundleIdentifier isEqualToString:@"local.gawai.lineage"];
    if(desktop && chdir(NSBundle.mainBundle.resourcePath.fileSystemRepresentation)) return 1;
    BOOL check=(argc==2 && !strcmp(argv[1],"check")) || appCheck;
    int seconds=argc>=2 ? atoi(argv[1]) : 0;
    if (!desktop && !check && (seconds<1 || seconds>900)) return 64;
    if (!desktop || check) alarm(check?10:seconds+10);
    VZVirtualMachineConfiguration *c=[[VZVirtualMachineConfiguration alloc] init];
    VZLinuxBootLoader *boot=[[VZLinuxBootLoader alloc] initWithKernelURL:local(@"kernel")];
    boot.initialRamdiskURL=local(@"initrd.img");
    boot.commandLine=[@"root=/dev/ram0 console=tty0 console=hvc0 androidboot.console=hvc0 loglevel=7 panic=0 " stringByAppendingString:argc>2 ? @(argv[2]) : @""];
    c.bootLoader=boot; c.CPUCount=2; c.memorySize=3072ULL<<20;
    c.networkDevices=@[]; c.directorySharingDevices=@[];
    c.entropyDevices=@[[[VZVirtioEntropyDeviceConfiguration alloc] init]];
    VZVirtioConsoleDeviceSerialPortConfiguration *port=[[VZVirtioConsoleDeviceSerialPortConfiguration alloc] init];
    port.attachment=[[VZFileHandleSerialPortAttachment alloc] initWithFileHandleForReading:check?nil:NSFileHandle.fileHandleWithStandardInput fileHandleForWriting:NSFileHandle.fileHandleWithStandardOutput];
    c.serialPorts=@[port];
    if(desktop){
        commands=[NSPipe pipe];
        NSFileHandle *sink=[NSFileHandle fileHandleForWritingAtPath:@"/dev/null"];
        port.attachment=[[VZFileHandleSerialPortAttachment alloc] initWithFileHandleForReading:commands.fileHandleForReading fileHandleForWriting:sink];
        c.serialPorts=@[port];
    }
    NSString *path=[NSHomeDirectory() stringByAppendingPathComponent:@"Library/Application Support/Gawai/native/lineage/cm-x86_64-14.1-r5-k419.iso"];
    NSError *err=nil;
    VZDiskImageStorageDeviceAttachment *disk=[[VZDiskImageStorageDeviceAttachment alloc] initWithURL:local(path) readOnly:YES error:&err];
    if(!disk){NSLog(@"%@",err);return 1;}
    c.storageDevices=@[[[VZVirtioBlockDeviceConfiguration alloc] initWithAttachment:disk]];
    BOOL persistent=desktop || appCheck || [NSProcessInfo.processInfo.environment[@"GW_LINEAGE_DATA"] isEqualToString:@"1"];
    if (persistent) {
        NSString *data=[path.stringByDeletingLastPathComponent stringByAppendingPathComponent:@"data-v1.img"];
        // VZ takes its own exclusive lock on the writable image.
        int fd=open([data stringByAppendingString:@".lock"].fileSystemRepresentation,O_RDWR|O_CREAT|O_NOFOLLOW|O_CLOEXEC,0600);
        struct stat st;
        if(fd<0 || lstat(data.fileSystemRepresentation,&st) || !S_ISREG(st.st_mode) || st.st_uid!=getuid() || st.st_nlink!=1 || st.st_size!=(4LL<<30) || flock(fd,LOCK_EX|LOCK_NB)) { NSLog(@"Data disk missing, invalid or in use"); return 6; }
        VZDiskImageStorageDeviceAttachment *rw=[[VZDiskImageStorageDeviceAttachment alloc] initWithURL:local(data) readOnly:NO error:&err];
        if (!rw || rw.readOnly) {NSLog(@"%@",err);return 6;}
        c.storageDevices=[c.storageDevices arrayByAddingObject:[[VZVirtioBlockDeviceConfiguration alloc] initWithAttachment:rw]];
        boot.commandLine=@"root=/dev/ram0 console=tty0 console=hvc0 androidboot.console=hvc0 loglevel=7 panic=0 SRC= DATA=/dev/vdb SETUPWIZARD=0 HWACCEL=0";
        c.bootLoader=boot;
    }
    VZVirtioGraphicsDeviceConfiguration *gpu=[[VZVirtioGraphicsDeviceConfiguration alloc] init];
    gpu.scanouts=@[[[VZVirtioGraphicsScanoutConfiguration alloc] initWithWidthInPixels:1024 heightInPixels:768]];
    c.graphicsDevices=@[gpu]; c.keyboards=@[[[VZUSBKeyboardConfiguration alloc] init]];
    c.pointingDevices=@[[[VZUSBScreenCoordinatePointingDeviceConfiguration alloc] init]];
    if(!disk.readOnly || c.storageDevices.count!=(persistent?2:1) || c.networkDevices.count || c.directorySharingDevices.count || ![c validateWithError:&err]) {NSLog(@"configuration: %@",err);return 2;}
    fprintf(stderr,"validated: 1 ISO ro, %d data rw, 0 NIC, 0 shares\n",persistent);
    if(check) return 0;
    [NSApplication sharedApplication]; [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
    vm=[[VZVirtualMachine alloc] initWithConfiguration:c];
    NSRect r=NSMakeRect(0,0,768,576);
    window=[[NSWindow alloc] initWithContentRect:r styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable backing:NSBackingStoreBuffered defer:NO];
    window.title=@"Gawai • LineageOS 14.1 • offline"; window.releasedWhenClosed=NO;
    VZVirtualMachineView *view=[[VZVirtualMachineView alloc] initWithFrame:r];
    view.virtualMachine=vm; view.capturesSystemKeys=NO; window.contentView=view;
    [window center]; [window orderFront:nil]; [window makeFirstResponder:view];
    if(desktop){
        [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];desktopMenu();
        window.styleMask|=NSWindowStyleMaskResizable|NSWindowStyleMaskMiniaturizable;
        window.contentAspectRatio=NSMakeSize(4,3);
        [window makeKeyAndOrderFront:nil]; [window makeFirstResponder:view];
    }
    [NSNotificationCenter.defaultCenter addObserverForName:NSWindowWillCloseNotification object:window queue:nil usingBlock:^(NSNotification *note){if(desktop) [NSApp terminate:nil]; else exit(0);}];
    [vm startWithCompletionHandler:^(NSError *e){
        if(e){NSLog(@"%@",e);exit(3);}
        fprintf(stderr,"started window=%ld\n",(long)window.windowNumber);
    }];
    if(!desktop) dispatch_after(dispatch_time(DISPATCH_TIME_NOW,(int64_t)seconds*NSEC_PER_SEC),dispatch_get_main_queue(),^{
        fprintf(stderr,"deadline state=%ld\n",(long)vm.state);
        if(vm.canStop) [vm stopWithCompletionHandler:^(NSError *e){if(e) NSLog(@"%@",e);exit(e?4:0);}];
        else exit(5);
    });
    [NSApp run]; return 0;
}}