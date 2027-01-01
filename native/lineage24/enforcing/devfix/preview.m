#include <sys/clonefile.h>
#include <copyfile.h>
#include <errno.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <sys/sysctl.h>
#import <Cocoa/Cocoa.h>
#import <Virtualization/Virtualization.h>
#import <IOKit/pwr_mgt/IOPMLib.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <CommonCrypto/CommonDigest.h>
static BOOL networkWanted(void){
    const char *flag=getenv("AGENTFONE_NETWORK");
    if(flag && strcmp(flag,"on")==0)return YES;
    NSString *path=[NSHomeDirectory() stringByAppendingPathComponent:@".agentfone/network"];
    NSString *text=[NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:nil];
    return text && [[text stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet] isEqualToString:@"on"];
}
static BOOL matches(NSURL *url, NSString *digest){
    FILE *file=fopen(url.fileSystemRepresentation,"rb"); if(!file)return NO;
    unsigned char block[65536],sum[CC_SHA256_DIGEST_LENGTH]; size_t n;
    CC_SHA256_CTX ctx; CC_SHA256_Init(&ctx);
    while((n=fread(block,1,sizeof block,file))) CC_SHA256_Update(&ctx,block,(CC_LONG)n);
    BOOL done=feof(file) && !ferror(file); fclose(file); CC_SHA256_Final(sum,&ctx);
    NSMutableString *hex=[NSMutableString string];
    for(size_t i=0;i<sizeof sum;i++)[hex appendFormat:@"%02x",sum[i]];
    return done && [hex isEqualToString:digest];
}
// Authenticate every byte against an ordered, compiled-in part manifest. No cache.
static BOOL matchesPartList(NSURL *url, off_t length, off_t piece, NSArray<NSString *> *pins){
    if(piece<=0 || length<=0 || pins.count!=(NSUInteger)(1+(length-1)/piece))return NO;
    int fd=open(url.fileSystemRepresentation,O_RDONLY|O_CLOEXEC|O_NOFOLLOW|O_NONBLOCK);
    if(fd<0)return NO;
    struct stat before,after;
    if(fstat(fd,&before)||!S_ISREG(before.st_mode)||before.st_size!=length){close(fd);return NO;}
    size_t lanes=MIN((NSUInteger)3,pins.count);
    BOOL ok[3]={NO,NO,NO};BOOL *results=ok;
    dispatch_apply(lanes,dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0),^(size_t lane){@autoreleasepool{
        const size_t capacity=256*1024;
        unsigned char *buf=malloc(capacity);
        if(!buf)return;
        BOOL valid=YES;
        for(NSUInteger k=lane;k<pins.count && valid;k+=lanes){
            off_t offset=(off_t)k*piece,left=MIN(piece,length-offset);
            CC_SHA256_CTX ctx;CC_SHA256_Init(&ctx);
            while(left>0){
                ssize_t n=pread(fd,buf,(size_t)MIN((off_t)capacity,left),offset);
                if(n<0&&errno==EINTR)continue;
                if(n<=0){valid=NO;break;}
                CC_SHA256_Update(&ctx,buf,(CC_LONG)n);offset+=n;left-=n;
            }
            unsigned char digest[CC_SHA256_DIGEST_LENGTH];CC_SHA256_Final(digest,&ctx);
            NSMutableString *hex=[NSMutableString string];
            for(size_t i=0;i<sizeof digest;i++)[hex appendFormat:@"%02x",digest[i]];
            valid=valid&&[pins[k] isEqualToString:hex];
        }
        free(buf);results[lane]=valid;
    }});
    BOOL same=!lstat(url.fileSystemRepresentation,&after)&&before.st_dev==after.st_dev&&before.st_ino==after.st_ino&&before.st_size==after.st_size&&before.st_ctimespec.tv_sec==after.st_ctimespec.tv_sec&&before.st_ctimespec.tv_nsec==after.st_ctimespec.tv_nsec;
    close(fd);
    for(size_t i=0;i<lanes;i++)if(!ok[i])return NO;
    return same;
}
#include "vz_pins.h"
static VZVirtualMachine *vm;
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
extern int gw_write_usb(const char *source, const char *destination, const char *monitor);
static NSURL *gpsAPK(void){
    return [NSBundle.mainBundle URLForResource:@"Gawai-GPS-Test" withExtension:@"apk"];
}
#include "gps_pins.h"
static BOOL validGPS(NSURL *url){return url && matches(url,gwGPSTestPin());}
static NSURL *driveAPK(void){return [NSBundle.mainBundle URLForResource:@"Gawai-GPS-Drive" withExtension:@"apk"];}
static BOOL validDrive(NSURL *url){return url && matches(url,gwGPSDrivePin());}
static NSURL *monitorAPK(void){
    return [NSBundle.mainBundle URLForResource:@"Gawai-GPS-Monitor" withExtension:@"apk"];
}
static BOOL validMonitor(NSURL *url){return url && matches(url,gwGPSMonitorPin());}

static NSURL *asset(NSString *name);
static NSPipe *serialPipe;
static NSFileHandle *serialLog;
static unsigned long long serialBytes;
static BOOL androidReady;
static NSString *serialTail;
static IOPMAssertionID awakeAssertion;
static BOOL shuttingDown;

static BOOL intelGuestSupported(void){
#if defined(__x86_64__)
    return YES;
#else
    return NO;
#endif
}
static NSString *hostArch(void){
#if defined(__arm64__)
    return @"arm64";
#else
    return @"x86_64";
#endif
}
static NSURL *sessionDir(void){
    return [asset(@"preview5") URLByAppendingPathComponent:@"phone-v1"];
}
static NSURL *sessionDisk(void){
    return [sessionDir() URLByAppendingPathComponent:@"data.img"];
}
static void rotateSerialIfNeeded(void){
    if(serialBytes<4*1024*1024 || !serialLog)return;
    [serialLog closeFile];
    NSURL *log=[sessionDir() URLByAppendingPathComponent:@"serial.log"];
    NSURL *old=[sessionDir() URLByAppendingPathComponent:@"serial.log.1"];
    [[NSFileManager defaultManager] removeItemAtURL:old error:nil];
    [[NSFileManager defaultManager] moveItemAtURL:log toURL:old error:nil];
    [[NSFileManager defaultManager] createFileAtPath:log.path contents:nil attributes:@{NSFilePosixPermissions:@0600}];
    serialLog=[NSFileHandle fileHandleForWritingAtPath:log.path];
    serialBytes=0;
}
static void noteSerialText(NSString *text){
    if(!text.length)return;
    serialTail=[(serialTail?:@"") stringByAppendingString:text];
    if(serialTail.length>8000)serialTail=[serialTail substringFromIndex:serialTail.length-8000];
    if([serialTail containsString:@"sys.boot_completed=1"] || [serialTail containsString:@"Boot is finished"])
        androidReady=YES;
}
static void startSerialCapture(void){
    serialPipe=[NSPipe pipe];
    serialBytes=0;androidReady=NO;serialTail=@"";
    NSFileManager *fm=NSFileManager.defaultManager;
    [fm createDirectoryAtURL:sessionDir() withIntermediateDirectories:YES attributes:@{NSFilePosixPermissions:@0700} error:nil];
    NSURL *log=[sessionDir() URLByAppendingPathComponent:@"serial.log"];
    if(![fm fileExistsAtPath:log.path])
        [fm createFileAtPath:log.path contents:nil attributes:@{NSFilePosixPermissions:@0600}];
    serialLog=[NSFileHandle fileHandleForWritingAtPath:log.path];
    [serialLog seekToEndOfFile];
    serialPipe.fileHandleForReading.readabilityHandler=^(NSFileHandle *handle){
        NSData *chunk=handle.availableData;
        if(!chunk.length)return;
        rotateSerialIfNeeded();
        [serialLog writeData:chunk];
        serialBytes+=chunk.length;
        NSString *text=[[NSString alloc] initWithData:chunk encoding:NSUTF8StringEncoding];
        if(!text)text=[[NSString alloc] initWithData:chunk encoding:NSISOLatin1StringEncoding];
        noteSerialText(text);
    };
}
static void setKeepAwake(BOOL on){
    if(on && !awakeAssertion){
        IOPMAssertionCreateWithName(kIOPMAssertionTypePreventUserIdleDisplaySleep,
            kIOPMAssertionLevelOn, CFSTR("Agentfone Phone testing"), &awakeAssertion);
    }else if(!on && awakeAssertion){
        IOPMAssertionRelease(awakeAssertion);awakeAssertion=0;
    }
}
static unsigned long long fileSize(NSURL *url){
    struct stat st; if(lstat(url.fileSystemRepresentation,&st) || !S_ISREG(st.st_mode))return 0;
    return (unsigned long long)st.st_size;
}
static unsigned long long volumeFreeBytes(NSURL *url){
    NSDictionary *info=[[NSFileManager defaultManager] attributesOfFileSystemForPath:url.path error:nil];
    return [info[NSFileSystemFreeSize] unsignedLongLongValue];
}

static NSURL *makeMedia(NSURL *source,BOOL pair){
    if(pair && (![source isEqual:gpsAPK()] || !validGPS(source) || !validMonitor(monitorAPK())))return nil;
    if(!source.isFileURL)return nil;
    NSFileManager *fm=NSFileManager.defaultManager;
    NSURL *tmp=[fm.temporaryDirectory URLByAppendingPathComponent:[@"gw-" stringByAppendingString:NSUUID.UUID.UUIDString] isDirectory:YES];
    if(![fm createDirectoryAtURL:tmp withIntermediateDirectories:NO attributes:@{NSFilePosixPermissions:@0700} error:nil])return nil;
    NSURL *image=[tmp URLByAppendingPathComponent:@"package.img"];
    if(gw_write_usb(source.fileSystemRepresentation,image.fileSystemRepresentation,pair?monitorAPK().fileSystemRepresentation:NULL)!=0 || chmod(image.fileSystemRepresentation,0400)){
        [fm removeItemAtURL:tmp error:nil];return nil;
    }
    return image;
}
static void removeMedia(NSURL *image){
    if(!image)return;
    unlink(image.fileSystemRepresentation);rmdir(image.URLByDeletingLastPathComponent.fileSystemRepresentation);
}
static VZUSBMassStorageDevice *usbDisk(NSURL *image,NSError **err) API_AVAILABLE(macos(15.0));
static VZUSBMassStorageDevice *usbDisk(NSURL *image,NSError **err){
    VZDiskImageStorageDeviceAttachment *a=[[VZDiskImageStorageDeviceAttachment alloc]initWithURL:image readOnly:YES error:err];
    if(!a.readOnly)return nil;
    VZUSBMassStorageDeviceConfiguration *c=[[VZUSBMassStorageDeviceConfiguration alloc]initWithAttachment:a];
    return [[VZUSBMassStorageDevice alloc]initWithConfiguration:c];
}

// One user-chosen file on a read-only FAT image. The guest never sees the Mac path.
static BOOL writeTransferImage(NSURL *source, NSURL *image){
    if(!source.isFileURL)return NO;
    int in=open(source.fileSystemRepresentation,O_RDONLY|O_CLOEXEC|O_NOFOLLOW|O_NONBLOCK);
    if(in<0)return NO;
    struct stat st; if(fstat(in,&st)||!S_ISREG(st.st_mode)||st.st_size<=0||st.st_size>32*1024*1024){close(in);return NO;}
    NSString *ext=source.pathExtension.uppercaseString;
    if(ext.length<1 || ext.length>3)ext=@"BIN";
    while(ext.length<3)ext=[ext stringByAppendingString:@" "];
    char name[11]={'T','R','A','N','S','F','E','R',(char)[ext characterAtIndex:0],(char)[ext characterAtIndex:1],(char)[ext characterAtIndex:2]};
    const uint32_t bytes=(uint32_t)st.st_size;
    const uint16_t spc=8, fatSectors=64, rootSectors=32, reserved=1, fats=2;
    const uint32_t clusters=(bytes+spc*512-1)/(spc*512);
    // 8192 clusters * 8 sectors * 512 bytes covers the 32 MiB prompt.
    if(clusters<1 || clusters>8192){close(in);return NO;}
    const uint32_t dataSectors=clusters*spc;
    const uint32_t total=reserved+fats*fatSectors+rootSectors+dataSectors;
    const uint32_t lba=2048;
    int out=open(image.fileSystemRepresentation,O_WRONLY|O_CREAT|O_EXCL|O_CLOEXEC,0600);
    if(out<0){close(in);return NO;}
    if(ftruncate(out,(off_t)(lba+total)*512)){close(in);close(out);unlink(image.fileSystemRepresentation);return NO;}
    unsigned char sector[512]; memset(sector,0,sizeof sector);
    // Same partitioned layout as the APK USB disk. Android mounts sda1, not a bare superfloppy.
    sector[450]=0x0e;
    sector[454]=(unsigned char)(lba&0xff); sector[455]=(unsigned char)((lba>>8)&0xff);
    sector[456]=(unsigned char)((lba>>16)&0xff); sector[457]=(unsigned char)((lba>>24)&0xff);
    sector[458]=(unsigned char)(total&0xff); sector[459]=(unsigned char)((total>>8)&0xff);
    sector[460]=(unsigned char)((total>>16)&0xff); sector[461]=(unsigned char)((total>>24)&0xff);
    sector[510]=0x55; sector[511]=0xaa;
    if(write(out,sector,512)!=512){close(in);close(out);unlink(image.fileSystemRepresentation);return NO;}
    memset(sector,0,sizeof sector);
    if(lseek(out,(off_t)lba*512,SEEK_SET)<0){close(in);close(out);unlink(image.fileSystemRepresentation);return NO;}
    sector[0]=0xeb;sector[1]=0x3c;sector[2]=0x90; memcpy(sector+3,"MSDOS5.0",8);
    sector[11]=0;sector[12]=2; sector[13]=(unsigned char)spc; sector[14]=1; sector[16]=2;
    sector[17]=0;sector[18]=2; sector[21]=0xf8; sector[22]=(unsigned char)fatSectors; sector[24]=63; sector[26]=255;
    sector[19]=(unsigned char)(total&0xff); sector[20]=(unsigned char)((total>>8)&0xff);
    if(total>65535){
        sector[32]=(unsigned char)(total&0xff); sector[33]=(unsigned char)((total>>8)&0xff);
        sector[34]=(unsigned char)((total>>16)&0xff); sector[35]=(unsigned char)((total>>24)&0xff);
    }
    sector[28]=(unsigned char)(lba&0xff); sector[29]=(unsigned char)((lba>>8)&0xff);
    sector[30]=(unsigned char)((lba>>16)&0xff); sector[31]=(unsigned char)((lba>>24)&0xff);
    memcpy(sector+43,"AGENTFONE  ",11); memcpy(sector+54,"FAT16   ",8); sector[510]=0x55;sector[511]=0xaa;
    if(write(out,sector,512)!=512){close(in);close(out);unlink(image.fileSystemRepresentation);return NO;}
    unsigned char *fat=calloc(fatSectors,512); if(!fat){close(in);close(out);unlink(image.fileSystemRepresentation);return NO;}
    fat[0]=0xf8;fat[1]=0xff;fat[2]=0xff;fat[3]=0xff;
    for(uint32_t c=0;c<clusters;c++){
        uint16_t next=(c+1==clusters)?0xffff:(uint16_t)(c+3);
        fat[(c+2)*2]=(unsigned char)(next&0xff); fat[(c+2)*2+1]=(unsigned char)(next>>8);
    }
    for(int copy=0;copy<2;copy++) if(write(out,fat,fatSectors*512)!=(ssize_t)fatSectors*512){free(fat);close(in);close(out);unlink(image.fileSystemRepresentation);return NO;}
    free(fat);
    unsigned char root[512]; memset(root,0,sizeof root);
    memcpy(root,name,11); root[11]=0x21; root[26]=2; root[27]=0;
    root[28]=(unsigned char)(bytes&0xff); root[29]=(unsigned char)((bytes>>8)&0xff);
    root[30]=(unsigned char)((bytes>>16)&0xff); root[31]=(unsigned char)((bytes>>24)&0xff);
    if(write(out,root,512)!=512){close(in);close(out);unlink(image.fileSystemRepresentation);return NO;}
    unsigned char zero[512]; memset(zero,0,sizeof zero);
    for(int i=1;i<rootSectors;i++) if(write(out,zero,512)!=512){close(in);close(out);unlink(image.fileSystemRepresentation);return NO;}
    unsigned char buf[65536]; uint32_t left=bytes;
    while(left){
        ssize_t n=read(in,buf,left>sizeof buf?sizeof buf:left);
        if(n<=0){close(in);close(out);unlink(image.fileSystemRepresentation);return NO;}
        if(write(out,buf,(size_t)n)!=n){close(in);close(out);unlink(image.fileSystemRepresentation);return NO;}
        left-=(uint32_t)n;
    }
    close(in); fsync(out); close(out); chmod(image.fileSystemRepresentation,0400); return YES;
}

@interface PhoneDisplay : VZVirtualMachineView
@end
@implementation PhoneDisplay
- (BOOL)acceptsFirstMouse:(NSEvent *)event { (void)event;return YES; }
- (void)mouseDown:(NSEvent *)event {
    [self.window makeFirstResponder:self];
    [super mouseDown:event];
}
- (void)mouseEntered:(NSEvent *)event {(void)event;[self.window makeFirstResponder:self];}
- (BOOL)performKeyEquivalent:(NSEvent *)event {
    // The guest view otherwise swallows Command shortcuts before the menu sees them.
    if((event.modifierFlags & NSEventModifierFlagCommand) && event.type==NSEventTypeKeyDown){
        NSString *chars=event.charactersIgnoringModifiers.lowercaseString;
        if([chars isEqualToString:@"b"] || [chars isEqualToString:@"1"] || [chars isEqualToString:@"2"])
            return NO;
    }
    return [super performKeyEquivalent:event];
}
@end

// Forward only fixed navigation keys to this VM, never to other Mac apps.
@interface Rail : NSView
@end
@implementation Rail
- (NSInteger)tag {return 702;}
@end
@interface Tool : NSButton
@end
@implementation Tool
- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    for(NSTrackingArea *a in self.trackingAreas)if(a.owner==self)[self removeTrackingArea:a];
    [self addTrackingArea:[[NSTrackingArea alloc]initWithRect:NSZeroRect options:NSTrackingMouseEnteredAndExited|NSTrackingActiveInKeyWindow|NSTrackingInVisibleRect owner:self userInfo:nil]];
}
- (void)mouseEntered:(NSEvent *)e {(void)e;self.layer.backgroundColor=[NSColor colorWithWhite:1 alpha:.14].CGColor;}
- (void)mouseExited:(NSEvent *)e {(void)e;self.layer.backgroundColor=NSColor.clearColor.CGColor;}
@end
static Tool *icon(NSString *symbol,NSString *title,id target,SEL action){
    Tool *b=[[Tool alloc]initWithFrame:NSMakeRect(0,0,36,34)];
    b.target=target;b.action=action;b.title=title;b.toolTip=title;
    b.bordered=NO;b.wantsLayer=YES;b.layer.cornerRadius=9;b.imagePosition=NSImageOnly;
    b.contentTintColor=[NSColor colorWithWhite:.9 alpha:1];
    b.image=[[NSImage imageWithSystemSymbolName:symbol accessibilityDescription:title] imageWithSymbolConfiguration:[NSImageSymbolConfiguration configurationWithPointSize:15 weight:NSFontWeightMedium]];
    [b setAccessibilityLabel:title];return b;
}
static NSUserDefaults *prefs(void){return NSUserDefaults.standardUserDefaults;}

// Use physical values rather than UI indices so older boolean settings stay valid.
typedef struct { NSInteger width, memoryMiB, cores; } GWProfile;
static const NSInteger widths[]={360,432,540}, memories[]={1024,1536,2048,2560,3072};
static const NSInteger widthCount=sizeof(widths)/sizeof(widths[0]), memoryCount=sizeof(memories)/sizeof(memories[0]);
static NSInteger widthIndex(NSInteger value){
    for(NSInteger i=0;i<widthCount;i++)if(widths[i]==value)return i;
    return 1; // 432
}
static NSInteger memoryIndex(NSInteger value){
    for(NSInteger i=0;i<memoryCount;i++)if(memories[i]==value)return i;
    return 3; // 2560 MiB
}
static GWProfile selectedProfile(void){
    NSUserDefaults *p=prefs();
    if([p boolForKey:@"EcoProfile"]) return (GWProfile){360,2048,2};
    NSInteger width=[p objectForKey:@"DisplayWidth"]?[p integerForKey:@"DisplayWidth"]:([p boolForKey:@"Detail"]?540:432);
    NSInteger memory=[p objectForKey:@"MemoryMiB"]?[p integerForKey:@"MemoryMiB"]:([p boolForKey:@"ExtraRAM"]?3072:2560);
    return (GWProfile){widths[widthIndex(width)],memories[memoryIndex(memory)],
        ([p boolForKey:@"ExtraCore"] && VZVirtualMachineConfiguration.maximumAllowedCPUCount>=3)?3:2};
}
static NSString *describeProfile(GWProfile p){
    BOOL land=[prefs() boolForKey:@"Landscape"];
    NSInteger w=land?p.width*16/9:p.width, h=land?p.width:p.width*16/9;
    return [NSString stringWithFormat:@"%ld inti   ·   %ld × %ld   ·   %ld MiB",(long)p.cores,(long)w,(long)h,(long)p.memoryMiB];
}

@interface Navigation : NSObject <NSWindowDelegate>
@property(nonatomic) GWProfile activeProfile;
@property(nonatomic, weak) VZVirtualMachineView *display;
@property(nonatomic) BOOL handlingBack;
@property(nonatomic) BOOL changing;
@property(nonatomic,strong) NSTimer *coveredTimer;
@property(nonatomic) BOOL coveredReady;
@property(nonatomic) BOOL manualPause;
@property(nonatomic,strong) NSButton *resume;
@property(nonatomic,strong) Tool *power;
- (void)refreshPower;
- (void)syncPower;
@property(nonatomic,strong) Rail *rail;
@property(nonatomic,strong) NSPanel *panel;
@property(nonatomic) NSTimeInterval lastWheel;
@property(nonatomic) BOOL busy;
@property(nonatomic,strong) id device;
@property(nonatomic,strong) NSURL *imageURL;
@property(nonatomic,strong) Tool *package;
@property(nonatomic) BOOL gpsPair;
@property(nonatomic) BOOL scrollHeld;
@property(nonatomic) NSPoint scrollPoint;
@property(nonatomic,strong) NSTimer *awakeTimer;
@property(nonatomic,strong) NSTimer *readyTimer;
@property(nonatomic,copy) NSString *usbStatus;
@property(nonatomic) BOOL closeApproved;
- (void)layoutPhone;
- (void)syncPower;
@end
@implementation Navigation
- (void)tell:(NSString *)title detail:(NSString *)text {
    NSAlert *alert=[NSAlert new];alert.messageText=title;alert.informativeText=text;
    [alert beginSheetModalForWindow:self.display.window completionHandler:nil];
}
- (void)refreshUSB {
    [self syncPower];
    [self refreshPower];
    NSString *hint=self.usbStatus.length?self.usbStatus:(self.busy?@"Menyiapkan USB…":self.device?@"Lepas USB  ⌘O":@"Kirim APK melalui USB  ⌘O");
    self.package.toolTip=hint;[self.package setAccessibilityLabel:hint];
    self.package.contentTintColor=self.device?NSColor.systemMintColor:NSColor.labelColor;
    self.package.image=[NSImage imageWithSystemSymbolName:self.device?@"eject.fill":@"shippingbox" accessibilityDescription:hint];
}
- (void)finishUSB:(NSString *)failure {
    self.busy=NO;
    self.usbStatus=failure?[@"USB gagal: " stringByAppendingString:failure]:(self.device?@"USB terpasang · instalasi tetap manual":@"USB dilepas");
    [self refreshUSB];
    if(failure)[self tell:@"USB APK belum siap" detail:failure];
    else if(self.device && self.gpsPair)[self tell:@"Dua APK siap di USB AGENTFONE" detail:@"Buka Files › ☰ › AGENTFONE di Android. Pilih GPSTEST.APK lalu MONITOR.APK jika kamu ingin memasangnya. Lepas USB (⏏) setelah selesai. Tidak ada izin yang diberikan otomatis."];
    else if(self.device)[self tell:@"USB terhubung ke mesin virtual" detail:@"Cek Files › AGENTFONE di Android. Pengiriman bukan pemasangan. Instalasi tetap perlu persetujuanmu. Setelah selesai, lepaskan USB dengan tombol ⏏."];
}
- (void)attachPackage:(NSURL *)source withMonitor:(BOOL)pair {
    if(self.busy || self.device || !source)return;
    self.gpsPair=pair;
    self.busy=YES;self.usbStatus=@"Menyalin APK ke USB baca-saja…";[self refreshUSB];
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0),^{@autoreleasepool{
        NSURL *image=makeMedia(source,pair);
        dispatch_async(dispatch_get_main_queue(),^{
            if(!image){[self finishUSB:@"Pilih satu APK lokal hingga 512 MiB. Periksa juga ruang kosong di Mac."];return;}
            if(@available(macOS 15.0,*)){
                NSError *error=nil;
                VZUSBController *controller=vm.usbControllers.firstObject;
                VZUSBMassStorageDevice *disk=usbDisk(image,&error);
                if(controller && disk && vm.state==VZVirtualMachineStateRunning){
                    [controller attachDevice:disk completionHandler:^(NSError *e){
                        if(e){removeMedia(image);[self finishUSB:e.localizedDescription];return;}
                        self.imageURL=image;self.device=disk;[self finishUSB:nil];
                    }];return;
                }
            }
            removeMedia(image);[self finishUSB:@"Jalankan Android dan pastikan mesin tidak dijeda."];
        });
    }});
}
- (NSDragOperation)draggingEntered:(id<NSDraggingInfo>)sender {
    NSArray *urls=[sender.draggingPasteboard readObjectsForClasses:@[NSURL.class] options:@{NSPasteboardURLReadingFileURLsOnlyKey:@YES}];
    for(NSURL *url in urls)if([url.pathExtension.lowercaseString isEqualToString:@"apk"])return NSDragOperationCopy;
    return NSDragOperationNone;
}
- (BOOL)performDragOperation:(id<NSDraggingInfo>)sender {
    NSArray *urls=[sender.draggingPasteboard readObjectsForClasses:@[NSURL.class] options:@{NSPasteboardURLReadingFileURLsOnlyKey:@YES}];
    for(NSURL *url in urls){
        if(![url.pathExtension.lowercaseString isEqualToString:@"apk"])continue;
        NSString *adb=@"/usr/bin/adb";
        if(![[NSFileManager defaultManager] isExecutableFileAtPath:adb])adb=@"/opt/homebrew/bin/adb";
        if([[NSFileManager defaultManager] isExecutableFileAtPath:adb]){
            NSTask *task=[NSTask new];
            task.executableURL=[NSURL fileURLWithPath:adb];
            task.arguments=@[@"-s",@"127.0.0.1:5555",@"install",@"-r",url.path];
            NSPipe *pipe=[NSPipe pipe];task.standardOutput=pipe;task.standardError=pipe;
            NSError *error=nil;
            if([task launchAndReturnError:&error]){
                [task waitUntilExit];
                if(task.terminationStatus==0){[self tell:@"APK terpasang" detail:url.lastPathComponent];return YES;}
            }
        }
        [self attachPackage:url withMonitor:NO];
        return YES;
    }
    return NO;
}
- (void)showLogcat:(id)sender {
    (void)sender;
    NSString *adb=@"/usr/bin/adb";
    if(![[NSFileManager defaultManager] isExecutableFileAtPath:adb])adb=@"/opt/homebrew/bin/adb";
    if([[NSFileManager defaultManager] isExecutableFileAtPath:adb]){
        NSTask *task=[NSTask new];
        task.executableURL=[NSURL fileURLWithPath:adb];
        task.arguments=@[@"-s",@"127.0.0.1:5555",@"logcat",@"-d",@"-t",@"200"];
        NSPipe *pipe=[NSPipe pipe];task.standardOutput=pipe;task.standardError=pipe;
        NSError *error=nil;
        if([task launchAndReturnError:&error]){
            [task waitUntilExit];
            NSData *data=[pipe.fileHandleForReading readDataToEndOfFile];
            NSString *text=[[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding]?:@"";
            if(task.terminationStatus==0 && text.length){[self tell:@"Logcat" detail:text];return;}
        }
    }
    [self tell:@"Logcat" detail:serialTail.length?serialTail:@"Belum ada log. ADB localhost belum tersambung, jadi yang tampil adalah log serial."];
}
- (void)chooseAPK:(id)sender {
    if(self.busy || self.changing || self.manualPause)return;
    if(@available(macOS 15.0,*)){
        if(vm.state!=VZVirtualMachineStateRunning || !vm.usbControllers.count){[self tell:@"USB belum siap" detail:@"Tunggu sampai Android menyala."];return;}
        if(self.device){
            if(sender!=self.package){[self tell:@"USB masih terhubung" detail:@"Selesaikan instalasi, lalu lepaskan USB dari panel samping sebelum memilih APK lain."];return;}
            self.busy=YES;self.usbStatus=@"Melepas USB…";[self refreshUSB];
            [vm.usbControllers.firstObject detachDevice:self.device completionHandler:^(NSError *e){
                if(!e){self.device=nil;removeMedia(self.imageURL);self.imageURL=nil;}
                [self finishUSB:e.localizedDescription];
            }];return;
        }
        if([sender isKindOfClass:NSMenuItem.class] && ((NSMenuItem *)sender).tag==718){
            if(!validGPS(gpsAPK()) || !validMonitor(monitorAPK())){[self tell:@"Paket GPS tidak cocok" detail:@"Periksa kembali build Agentfone."];return;}
            [self attachPackage:gpsAPK() withMonitor:YES];return;
        }
        if([sender isKindOfClass:NSMenuItem.class] && ((NSMenuItem *)sender).tag==712){
            if(!validGPS(gpsAPK())){[self tell:@"APK GPS tidak cocok" detail:@"Periksa kembali build Agentfone."];return;}
            [self attachPackage:gpsAPK() withMonitor:NO];return;
        }
        if([sender isKindOfClass:NSMenuItem.class] && ((NSMenuItem *)sender).tag==714){
            if(!validMonitor(monitorAPK())){[self tell:@"APK Monitor tidak cocok" detail:@"Periksa kembali build Agentfone."];return;}
            [self attachPackage:monitorAPK() withMonitor:NO];return;
        }
        if([sender isKindOfClass:NSMenuItem.class] && ((NSMenuItem *)sender).tag==726){
            if(!validDrive(driveAPK())){[self tell:@"APK GPS Drive tidak cocok" detail:@"Periksa kembali build Agentfone."];return;}
            [self attachPackage:driveAPK() withMonitor:NO];return;
        }
        NSOpenPanel *browser=[NSOpenPanel openPanel];browser.allowsMultipleSelection=NO;
        browser.canChooseDirectories=NO;browser.resolvesAliases=NO;browser.prompt=@"Kirim APK";
        browser.message=@"Hanya file ini yang disalin ke USB virtual baca-saja. Pilih APK tepercaya.";
        browser.allowedContentTypes=@[[UTType typeWithFilenameExtension:@"apk"]];
        [browser beginSheetModalForWindow:self.display.window completionHandler:^(NSModalResponse response){
            if(response==NSModalResponseOK)[self attachPackage:browser.URL withMonitor:NO];
        }];
    }else [self tell:@"Perlu macOS 15" detail:@"USB virtual memerlukan macOS 15 atau lebih baru."];
}
- (void)back:(id)sender {
    (void)sender;
    NSButton *back=[self.rail viewWithTag:53];
    if(back)[self send:back];
}
- (NSMenu *)locationMenu {
    NSMenu *menu=[NSMenu new];
    NSMenuItem *pair=[menu addItemWithTitle:@"Kirim Test + Monitor · satu USB" action:@selector(chooseAPK:) keyEquivalent:@""];
    pair.target=self;pair.tag=718;
    NSMenuItem *drive=[menu addItemWithTitle:@"Kirim GPS Drive · tanpa layar terbagi (uji)" action:@selector(chooseAPK:) keyEquivalent:@""];
    drive.target=self;drive.tag=726;
    [menu addItem:NSMenuItem.separatorItem];
    NSArray *labels=@[@"Kirim GPS Test · pengirim",@"Kirim GPS Monitor · penerima"];
    for(NSInteger i=0;i<2;i++){
        NSMenuItem *item=[menu addItemWithTitle:labels[i] action:@selector(chooseAPK:) keyEquivalent:@""];
        item.target=self;item.tag=i?714:712;
    }
    [menu addItem:NSMenuItem.separatorItem];
    [menu addItemWithTitle:@"Cara menguji lokasi…" action:@selector(locationHelp:) keyEquivalent:@""].target=self;
    return menu;
}
- (void)locationHelp:(id)sender {
    (void)sender;
    [self tell:@"Simulasi GPS di Android" detail:@"Kirim APK, lalu buka Files › ☰ › AGENTFONE. Instal hanya jika kamu setuju. Lepas USB sebelum mengirim paket lain.\n\nTanpa layar terbagi: kirim GPS Drive (INSTALL.APK). Pilih Agentfone GPS Drive di Opsi developer › Aplikasi lokasi tiruan. Aktifkan Lokasi. Tekan Mulai dan izinkan notifikasi jika setuju. Tekan Mulai lagi, buka Monitor, lalu Pantau GPS. Hentikan lewat notifikasi. Batas 120 detik.\n\nAlternatif: Test + Monitor (GPSTEST.APK dan MONITOR.APK) perlu layar terbagi. Pilih GPS Test sebagai pengirim, bukan Monitor.\n\nHanya di perangkat uji. Periksa status lokasi tiruan setelah pengujian."];
}
- (void)location:(id)sender {
    (void)sender;
    NSView *anchor=self.rail.hidden?self.display:[self.rail viewWithTag:717];
    NSPoint origin=self.rail.hidden?NSMakePoint(12,NSHeight(anchor.bounds)-12):NSMakePoint(0,NSHeight(anchor.bounds));
    [self.locationMenu popUpMenuPositioningItem:nil atLocation:origin inView:anchor];
}
- (NSEvent *)mouse:(NSEventType)type at:(NSPoint)windowPoint {
    return [NSEvent mouseEventWithType:type location:windowPoint modifierFlags:0
        timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:self.display.window.windowNumber
        context:nil eventNumber:0 clickCount:1 pressure:type==NSEventTypeLeftMouseUp?0:1];
}
- (void)scrollDrag:(NSEvent *)e ending:(BOOL)ending {
    NSPoint loc=e.locationInWindow;
    if(!self.scrollHeld){
        self.scrollHeld=YES;self.scrollPoint=loc;
        [self.display mouseDown:[self mouse:NSEventTypeLeftMouseDown at:loc]];
    }
    NSPoint next=NSMakePoint(self.scrollPoint.x+e.scrollingDeltaX, self.scrollPoint.y+e.scrollingDeltaY);
    NSRect bounds=self.display.bounds;
    NSPoint view=[self.display convertPoint:next fromView:nil];
    view.x=MIN(MAX(view.x,NSMinX(bounds)+2),NSMaxX(bounds)-2);
    view.y=MIN(MAX(view.y,NSMinY(bounds)+2),NSMaxY(bounds)-2);
    next=[self.display convertPoint:view toView:nil];
    [self.display mouseDragged:[self mouse:NSEventTypeLeftMouseDragged at:next]];
    self.scrollPoint=next;
    if(ending){
        [self.display mouseUp:[self mouse:NSEventTypeLeftMouseUp at:next]];
        self.scrollHeld=NO;
    }
}
- (void)installInputMonitor {
    NSWindow *w=self.display.window;
    NSEventMask mask=NSEventMaskRightMouseDown|NSEventMaskRightMouseUp|NSEventMaskRightMouseDragged|NSEventMaskScrollWheel;
    [NSEvent addLocalMonitorForEventsMatchingMask:mask handler:^NSEvent *(NSEvent *e){
        if(e.window==w && w.keyWindow && !w.attachedSheet && e.type==NSEventTypeRightMouseDown){
            self.handlingBack=NSPointInRect([self.display convertPoint:e.locationInWindow fromView:nil],self.display.bounds);
            if(self.handlingBack){[self back:nil];return nil;}
        }
        if(self.handlingBack && e.window==w && (e.type==NSEventTypeRightMouseUp || e.type==NSEventTypeRightMouseDragged)){
            if(e.type==NSEventTypeRightMouseUp)self.handlingBack=NO;
            return nil;
        }
        if(e.window==w && w.keyWindow && e.type==NSEventTypeScrollWheel && ![prefs() boolForKey:@"WheelVolume"] && NSPointInRect([self.display convertPoint:e.locationInWindow fromView:nil],self.display.bounds)){
            BOOL ending=e.phase==NSEventPhaseEnded || e.phase==NSEventPhaseCancelled || e.momentumPhase==NSEventPhaseEnded
                || (e.phase==NSEventPhaseNone && e.momentumPhase==NSEventPhaseNone);
            if(fabs(e.scrollingDeltaY)>0.05 || fabs(e.scrollingDeltaX)>0.05 || ending)
                [self scrollDrag:e ending:ending && self.scrollHeld];
            return nil;
        }
        return e;
    }];
    [NSNotificationCenter.defaultCenter addObserverForName:NSWindowDidResignKeyNotification object:w queue:nil usingBlock:^(NSNotification *n){(void)n;self.handlingBack=NO;if(self.scrollHeld){[self.display mouseUp:[self mouse:NSEventTypeLeftMouseUp at:self.scrollPoint]];self.scrollHeld=NO;}}];
}
// Key chords stay inside VZ. Do not post Command-Tab or Command-H to the Mac.
- (void)emit:(unsigned short)key text:(NSString *)chars meta:(BOOL)meta {
    [self emit:key text:chars flags:meta?(NSEventModifierFlagCommand|0x08):0];
}
- (void)emit:(unsigned short)key text:(NSString *)chars flags:(NSEventModifierFlags)flags {
    VZVirtualMachineView *view=self.display;
    NSWindow *window=view.window;
    if(!window || window.attachedSheet || self.changing || self.manualPause || vm.state!=VZVirtualMachineStateRunning)return;
    [window makeFirstResponder:view];
    BOOL meta=(flags & NSEventModifierFlagCommand)!=0;
    BOOL option=(flags & NSEventModifierFlagOption)!=0;
    NSEvent *(^event)(NSEventType,unsigned short,NSEventModifierFlags,NSString *)=
        ^NSEvent *(NSEventType type,unsigned short code,NSEventModifierFlags mask,NSString *value){
            return [NSEvent keyEventWithType:type location:NSZeroPoint modifierFlags:mask
                timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:window.windowNumber
                context:nil characters:value charactersIgnoringModifiers:value isARepeat:NO keyCode:code];
        };
    // VZ delivers USB HID from key codes. Modifier flagsChanged alone left Option-Tab as a plain Tab.
    if(meta){
        [view flagsChanged:event(NSEventTypeFlagsChanged,55,flags,@"")];
        [view keyDown:event(NSEventTypeKeyDown,55,flags,@"")];
    }
    if(option){
        [view flagsChanged:event(NSEventTypeFlagsChanged,58,flags,@"")];
        [view keyDown:event(NSEventTypeKeyDown,58,flags,@"")];
    }
    BOOL shift=(flags & NSEventModifierFlagShift)!=0;
    if(shift && key!=56){
        [view flagsChanged:event(NSEventTypeFlagsChanged,56,flags,@"")];
        [view keyDown:event(NSEventTypeKeyDown,56,flags,@"")];
    }
    [view keyDown:event(NSEventTypeKeyDown,key,flags,chars)];
    [view keyUp:event(NSEventTypeKeyUp,key,flags,chars)];
    if(shift && key!=56){
        [view keyUp:event(NSEventTypeKeyUp,56,0,@"")];
        [view flagsChanged:event(NSEventTypeFlagsChanged,56,0,@"")];
    }
    if(option){
        [view keyUp:event(NSEventTypeKeyUp,58,0,@"")];
        [view flagsChanged:event(NSEventTypeFlagsChanged,58,0,@"")];
    }
    if(meta){
        [view keyUp:event(NSEventTypeKeyUp,55,0,@"")];
        [view flagsChanged:event(NSEventTypeFlagsChanged,55,0,@"")];
    }
}
static BOOL keyForASCII(unichar ch, unsigned short *code, BOOL *shift) {
    *shift=NO;
    if(ch>='A' && ch<='Z'){ch=(unichar)(ch-'A'+'a');*shift=YES;}
    switch(ch){
        case 'a':*code=0;return YES; case 's':*code=1;return YES; case 'd':*code=2;return YES;
        case 'f':*code=3;return YES; case 'h':*code=4;return YES; case 'g':*code=5;return YES;
        case 'z':*code=6;return YES; case 'x':*code=7;return YES; case 'c':*code=8;return YES;
        case 'v':*code=9;return YES; case 'b':*code=11;return YES; case 'q':*code=12;return YES;
        case 'w':*code=13;return YES; case 'e':*code=14;return YES; case 'r':*code=15;return YES;
        case 'y':*code=16;return YES; case 't':*code=17;return YES; case '1':*code=18;return YES;
        case '2':*code=19;return YES; case '3':*code=20;return YES; case '4':*code=21;return YES;
        case '6':*code=22;return YES; case '5':*code=23;return YES; case '=':*code=24;return YES;
        case '9':*code=25;return YES; case '7':*code=26;return YES; case '-':*code=27;return YES;
        case '8':*code=28;return YES; case '0':*code=29;return YES; case ']':*code=30;return YES;
        case 'o':*code=31;return YES; case 'u':*code=32;return YES; case '[':*code=33;return YES;
        case 'i':*code=34;return YES; case 'p':*code=35;return YES; case 'l':*code=37;return YES;
        case 'j':*code=38;return YES; case '\'':*code=39;return YES; case 'k':*code=40;return YES;
        case ';':*code=41;return YES; case '\\':*code=42;return YES; case ',':*code=43;return YES;
        case '/':*code=44;return YES; case 'n':*code=45;return YES; case 'm':*code=46;return YES;
        case '.':*code=47;return YES; case ' ':*code=49;return YES;
        case '!':*code=18;*shift=YES;return YES; case '@':*code=19;*shift=YES;return YES;
        case '#':*code=20;*shift=YES;return YES; case '$':*code=21;*shift=YES;return YES;
        case '%':*code=23;*shift=YES;return YES; case '^':*code=22;*shift=YES;return YES;
        case '&':*code=26;*shift=YES;return YES; case '*':*code=28;*shift=YES;return YES;
        case '(':*code=25;*shift=YES;return YES; case ')':*code=29;*shift=YES;return YES;
        case '_':*code=27;*shift=YES;return YES; case '+':*code=24;*shift=YES;return YES;
        case '{':*code=33;*shift=YES;return YES; case '}':*code=30;*shift=YES;return YES;
        case '|':*code=42;*shift=YES;return YES; case ':':*code=41;*shift=YES;return YES;
        case '"':*code=39;*shift=YES;return YES; case '<':*code=43;*shift=YES;return YES;
        case '>':*code=47;*shift=YES;return YES; case '?':*code=44;*shift=YES;return YES;
        case '~':*code=50;*shift=YES;return YES; case '`':*code=50;return YES;
        default:return NO;
    }
}
- (void)send:(NSButton *)button {[self emit:(unsigned short)button.tag text:button.identifier meta:NO];}
- (void)home:(id)sender {(void)sender;[self emit:4 text:@"h" meta:YES];}
- (void)recent:(id)sender {(void)sender;[self emit:48 text:@"\t" flags:NSEventModifierFlagOption];}
- (void)androidSettings:(id)sender {(void)sender;[self emit:34 text:@"i" meta:YES];}
- (void)notifications:(id)sender {(void)sender;[self emit:45 text:@"n" meta:YES];}
- (void)wakeScreen:(id)sender {
    (void)sender;
    // Shift wakes many Android builds and does not insert a character.
    [self emit:56 text:@"" flags:NSEventModifierFlagShift];
    NSPoint loc=self.display.window.mouseLocationOutsideOfEventStream;
    [self.display mouseMoved:[NSEvent mouseEventWithType:NSEventTypeMouseMoved location:loc modifierFlags:0
        timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:self.display.window.windowNumber
        context:nil eventNumber:0 clickCount:0 pressure:0]];
}
- (void)refreshPower {
    BOOL paused=vm.state==VZVirtualMachineStatePaused;
    BOOL ready=!self.changing && vm.state==VZVirtualMachineStateRunning;
    self.resume.hidden=!paused; self.resume.enabled=!self.changing;
    self.package.enabled=ready && !self.busy;
    self.power.enabled=!self.busy && !self.changing && (vm.canPause || vm.canResume);
    NSString *label=paused?@"Lanjutkan Android  ⌘P":@"Jeda Android dan semua pengujian  ⌘P";
    if(![self.power.toolTip isEqualToString:label]){
        self.power.image=[NSImage imageWithSystemSymbolName:paused?@"play.fill":@"pause.fill" accessibilityDescription:label];
        self.power.toolTip=label;[self.power setAccessibilityLabel:label];
        self.power.contentTintColor=paused?NSColor.systemMintColor:NSColor.whiteColor;
    }
    for(NSNumber *k in @[@53,@721,@722,@724,@717,@49]){
        NSButton *b=[self.rail viewWithTag:k.integerValue];b.enabled=ready;
    }
    NSString *state=paused?@"Dijeda":(androidReady?@"Siap":@"Menyalakan");
    if(self.usbStatus.length)state=[state stringByAppendingFormat:@"  ·  %@",self.usbStatus];
    if(!shuttingDown)self.display.window.title=[@"Agentfone  ·  Phone  ·  " stringByAppendingString:state];
}
- (void)togglePause:(id)sender {
    (void)sender;
    if(self.changing || self.busy || self.display.window.attachedSheet)return;
    if(vm.canPause)self.manualPause=YES;
    else if(vm.canResume){self.manualPause=NO;self.coveredReady=NO;}
    else return;
    [self syncPower];
}
- (void)syncPower {
    NSWindow *window=self.display.window;
    if(!window)return;
    // A partially visible VM can still be running a user-observed test.
    [self refreshPower];
    BOOL testing=[prefs() boolForKey:@"KeepRunning"] || [prefs() boolForKey:@"TestingMode"];
    BOOL covered=!self.manualPause && !window.miniaturized && !(window.occlusionState & NSWindowOcclusionStateVisible)
        && [prefs() boolForKey:@"PauseCovered"] && !self.busy && !testing;
    if(!covered){
        [self.coveredTimer invalidate];self.coveredTimer=nil;self.coveredReady=NO;
    }else if(!self.coveredReady && !self.coveredTimer){
        __weak Navigation *weakNav=self;
        self.coveredTimer=[NSTimer scheduledTimerWithTimeInterval:15 repeats:NO block:^(NSTimer *timer){
            Navigation *nav=weakNav;
            if(nav.coveredTimer!=timer)return;
            nav.coveredTimer=nil;nav.coveredReady=YES;[nav syncPower];
        }];
    }
    if(self.changing || self.busy)return;
    BOOL pause=self.manualPause || self.coveredReady || (window.miniaturized && !testing);
    if(pause?!vm.canPause:!vm.canResume)return;
    self.changing=YES;[self refreshPower];
    void (^done)(NSError *)=^(NSError *error){
        self.changing=NO;
        if(error){
            self.manualPause=vm.state==VZVirtualMachineStatePaused;[self refreshPower];
            NSLog(@"Power transition: %@",error);
            if(window.keyWindow && !window.attachedSheet)[self tell:@"Status mesin tidak berubah" detail:error.localizedDescription];
            return;
        }
        fprintf(stderr,"guest %s\n",pause?"paused":"resumed");
        if(!pause){[window makeFirstResponder:self.display];}
        [self syncPower];
    };
    if(pause)[vm pauseWithCompletionHandler:done];else [vm resumeWithCompletionHandler:done];
}
- (void)refreshProfile {
    GWProfile next=selectedProfile();
    NSView *root=self.panel.contentView;
    NSSegmentedControl *cores=[root viewWithTag:703], *display=[root viewWithTag:704], *memory=[root viewWithTag:710];
    cores.selectedSegment=next.cores-2;
    display.selectedSegment=widthIndex(next.width);
    memory.selectedSegment=memoryIndex(next.memoryMiB);
    NSTextField *summary=[root viewWithTag:716];
    summary.stringValue=[@"Saat dibuka lagi:  " stringByAppendingString:describeProfile(next)];
    summary.textColor=next.width==360 || next.memoryMiB<=2048?NSColor.systemOrangeColor:NSColor.secondaryLabelColor;
}
- (void)restoreProfile:(id)sender {
    (void)sender;
    for(NSString *key in @[@"DisplayWidth",@"MemoryMiB",@"ExtraRAM",@"Detail",@"ExtraCore",@"EcoProfile",@"Landscape"])[prefs() removeObjectForKey:key];
    [self refreshProfile];
}
- (void)option:(NSControl *)control {
    if([control isKindOfClass:NSSegmentedControl.class]){
        NSInteger i=((NSSegmentedControl *)control).selectedSegment;
        if(i<0 || i>=((NSSegmentedControl *)control).segmentCount)return;
        if(control.tag==703)[prefs() setBool:i==1 forKey:@"ExtraCore"];
        else if(control.tag==704 && i<widthCount)[prefs() setInteger:widths[i] forKey:@"DisplayWidth"];
        else if(control.tag==710 && i<memoryCount)[prefs() setInteger:memories[i] forKey:@"MemoryMiB"];
        [self refreshProfile];
    }else{
        BOOL on=((NSButton *)control).state==NSControlStateValueOn;
        if(control.tag==706)on=!on;
        [prefs() setBool:on forKey:control.identifier];
        self.display.capturesSystemKeys=[prefs() boolForKey:@"CaptureKeys"];
        if([control.identifier isEqual:@"KeepAwake"] || [control.identifier isEqual:@"TestingMode"])
            [self applyTestingPower];
        [self syncPower];
    }
}
- (void)applyTestingPower {
    BOOL keep=[prefs() boolForKey:@"KeepAwake"] || [prefs() boolForKey:@"TestingMode"];
    setKeepAwake(keep);
    [self.awakeTimer invalidate];self.awakeTimer=nil;
    if(keep){
        __weak Navigation *weakNav=self;
        self.awakeTimer=[NSTimer scheduledTimerWithTimeInterval:20 repeats:YES block:^(NSTimer *timer){
            (void)timer; Navigation *nav=weakNav; if(nav)[nav wakeScreen:nil];
        }];
    }
}
- (void)settings:(id)sender {
    (void)sender;
    if(self.panel){[self.panel makeKeyAndOrderFront:nil];return;}
    NSPanel *p=[[NSPanel alloc]initWithContentRect:NSMakeRect(0,0,460,700) styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable backing:NSBackingStoreBuffered defer:NO];
    self.panel=p;p.releasedWhenClosed=NO;p.title=@"Pengaturan Agentfone";p.hidesOnDeactivate=NO;
    p.appearance=[NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
    NSView *root=p.contentView;
    void (^text)(NSString *,CGFloat,CGFloat,CGFloat)=^(NSString *s,CGFloat x,CGFloat y,CGFloat size){
        NSTextField *l=[NSTextField labelWithString:s];
        l.font=[NSFont systemFontOfSize:size weight:size>=15?NSFontWeightSemibold:NSFontWeightRegular];
        l.textColor=size>=15?NSColor.systemMintColor:size<13?NSColor.secondaryLabelColor:NSColor.labelColor;
        [l sizeToFit];[l setFrameOrigin:NSMakePoint(x,y)];[root addSubview:l];
    };
    text(@"Performa",22,656,16);
    NSButton *reset=[NSButton buttonWithTitle:@"Pulihkan standar" target:self action:@selector(restoreProfile:)];
    reset.tag=715;reset.frame=NSMakeRect(294,651,145,31);[root addSubview:reset];
    text([@"Aktif:  " stringByAppendingString:describeProfile(self.activeProfile)],22,630,12);
    NSArray *keys=@[@"ExtraCore",@"DisplayWidth",@"MemoryMiB"];
    NSArray *titles=@[@"Prosesor",@"Layar",@"Memori"];
    NSArray *choices=@[@[@"2 inti",@"3 inti"],@[@"360 × 640",@"432 × 768",@"540 × 960"],@[@"1 GiB",@"1,5 GiB",@"2 GiB",@"2,5 GiB",@"3 GiB"]];
    for(NSInteger i=0;i<3;i++){
        CGFloat y=586-i*38;text(titles[i],22,y+6,13);
        NSSegmentedControl *s=[NSSegmentedControl segmentedControlWithLabels:choices[i] trackingMode:NSSegmentSwitchTrackingSelectOne target:self action:@selector(option:)];
        s.frame=NSMakeRect(112,y,326,29);s.identifier=keys[i];s.tag=i==2?710:703+i;
        if(i==0)[s setEnabled:(VZVirtualMachineConfiguration.maximumAllowedCPUCount>=3) forSegment:1];
        [s setAccessibilityLabel:titles[i]];[root addSubview:s];
    }
    NSTextField *summary=[NSTextField labelWithString:@""];
    summary.tag=716;summary.frame=NSMakeRect(22,481,413,20);summary.font=[NSFont systemFontOfSize:13];
    [root addSubview:summary];[self refreshProfile];
    text(@"Eksperimental: 360 × 640 atau RAM ≤ 2 GiB. Aplikasi bisa dimuat ulang.",22,458,11);
    NSBox *division=[NSBox new];division.boxType=NSBoxSeparator;division.frame=NSMakeRect(22,442,414,1);[root addSubview:division];
    text(@"Lanjutan",22,411,16);
    NSArray *names=@[@"Jeda mesin saat jendela diminimalkan",@"Kirim tombol sistem ke Android",@"Gunakan roda mouse untuk volume"];
    keys=@[@"KeepRunning",@"CaptureKeys",@"WheelVolume"];
    for(NSInteger i=0;i<(NSInteger)names.count;i++){
        NSButton *b=[NSButton checkboxWithTitle:names[i] target:self action:@selector(option:)];
        b.tag=i+706;b.identifier=keys[i];b.state=([prefs() boolForKey:keys[i]]!=(i==0))?NSControlStateValueOn:NSControlStateValueOff;
        b.frame=NSMakeRect(22,376-i*28,365,24);[root addSubview:b];
    }
    NSButton *eco=[NSButton checkboxWithTitle:@"Jeda jika tertutup penuh selama 15 detik" target:self action:@selector(option:)];
    eco.identifier=@"PauseCovered";eco.tag=713;eco.frame=NSMakeRect(22,264,365,24);
    eco.state=[prefs() boolForKey:eco.identifier]?NSControlStateValueOn:NSControlStateValueOff;
    eco.toolTip=@"Jeda juga menghentikan tes Android. Mesin lanjut saat jendela terlihat kembali.";
    [root addSubview:eco];
    NSArray *moreNames=@[@"Tetap nyala selama pengujian",@"Mode pengujian: jangan jeda otomatis",@"Profil hemat 360 × 640 · 2 GiB · 2 inti",@"Tata letak lanskap pada boot berikutnya"];
    NSArray *moreKeys=@[@"KeepAwake",@"TestingMode",@"EcoProfile",@"Landscape"];
    for(NSInteger i=0;i<4;i++){
        NSButton *b=[NSButton checkboxWithTitle:moreNames[i] target:self action:@selector(option:)];
        b.tag=730+i;b.identifier=moreKeys[i];
        b.state=[prefs() boolForKey:moreKeys[i]]?NSControlStateValueOn:NSControlStateValueOff;
        b.frame=NSMakeRect(22,232-i*28,414,24);[root addSubview:b];
    }
    unsigned long long disk=fileSize(sessionDisk());
    unsigned long long free=volumeFreeBytes(sessionDir());
    text([NSString stringWithFormat:@"Disk sesi: %.2f GiB   ·   ruang Mac tersisa: %.2f GiB", disk/1024.0/1024.0/1024.0, free/1024.0/1024.0/1024.0],22,112,12);
    text(@"Layar tidur Android: Settings › Display. ☀ mengirim Shift, bukan spasi.",22,88,12);
    text(@"⌘1 Beranda   ·   ⌘2 Terbaru (Option-Tab)   ·   ⌘P Jeda   ·   ⌘B Navigasi",22,64,12);
    text(@"Kamera, Bluetooth, biometrik: tidak tersedia di profil ini.",22,40,12);
    text(@"LineageOS 24   ·   Softpipe (CPU)   ·   Offline   ·   SELinux enforcing",22,16,12);
    [p center];[p makeKeyAndOrderFront:nil];
}
- (NSMenu *)toolsMenu {
    NSMenu *menu=[NSMenu new];
    [menu addItemWithTitle:@"Setelan Android" action:@selector(androidSettings:) keyEquivalent:@""].target=self;
    [menu addItemWithTitle:@"Panel notifikasi" action:@selector(notifications:) keyEquivalent:@""].target=self;
    [menu addItem:NSMenuItem.separatorItem];
    NSArray *names=@[@"Tab",@"Enter",@"Spasi",@"Esc",@"↑   Atas",@"↓   Bawah",@"←   Kiri",@"→   Kanan"];
    NSArray *glyphs=@[@"\t",@"\r",@" ",@"\033",@"\uF700",@"\uF701",@"\uF702",@"\uF703"];
    const int codes[]={48,36,49,53,126,125,123,124};
    for(NSUInteger i=0;i<names.count;i++){
        if(i==4)[menu addItem:NSMenuItem.separatorItem];
        NSMenuItem *item=[menu addItemWithTitle:names[i] action:@selector(send:) keyEquivalent:@""];
        item.target=self;item.tag=codes[i];item.identifier=glyphs[i];
    }
    return menu;
}
- (void)tools:(NSButton *)sender {
    [self.toolsMenu popUpMenuPositioningItem:nil atLocation:NSMakePoint(0,0) inView:sender];
}
- (void)layoutPhone {
    NSView *root=self.display.superview;
    BOOL land=[prefs() boolForKey:@"Landscape"];
    CGFloat gap=self.rail.hidden?0:56, w=NSWidth(root.bounds)-gap,h=NSHeight(root.bounds);
    CGFloat rw=land?16:9, rh=land?9:16;
    CGFloat scale=MIN(w/rw,h/rh);
    self.display.frame=NSMakeRect((w-rw*scale)/2,(h-rh*scale)/2,rw*scale,rh*scale);
    self.resume.frame=NSMakeRect(round(NSMidX(self.display.frame))-101,round(NSMidY(self.display.frame))-21,202,42);
    self.rail.frame=NSMakeRect(w,0,56,h);
    self.display.window.contentMinSize=NSMakeSize((land?432:243)+gap,land?243:432);
}
- (void)toggleRail:(id)sender {
    (void)sender;NSWindow *w=self.display.window;NSRect f=w.frame;
    self.rail.hidden=!self.rail.hidden;
    [prefs() setBool:self.rail.hidden forKey:@"Compact"];
    if(!(w.styleMask&NSWindowStyleMaskFullScreen)){
        w.contentMinSize=NSMakeSize(243,432);f.size.width+=self.rail.hidden?-56:56;
        if(w.screen)f=[w constrainFrameRect:f toScreen:w.screen];
        [w setFrame:f display:YES];
    }
    [self layoutPhone];[w makeFirstResponder:self.display];
}
- (void)pasteToGuest:(id)sender {
    (void)sender;
    NSString *text=[[NSPasteboard generalPasteboard] stringForType:NSPasteboardTypeString];
    if(!text.length){[self tell:@"Papan klip kosong" detail:@"Salin teks di Mac, lalu pilih Tempel ke Android."];return;}
    if(text.length>500){[self tell:@"Teks terlalu panjang" detail:@"Tempel paling banyak 500 karakter sekali kirim."];return;}
    for(NSUInteger i=0;i<text.length;i++){
        unichar ch=[text characterAtIndex:i];
        if(ch=='\n' || ch=='\r'){[self emit:36 text:@"\r" meta:NO];continue;}
        if(ch=='\t'){[self emit:48 text:@"\t" meta:NO];continue;}
        if(ch<32 || ch>126)continue;
        unsigned short code=0; BOOL shift=NO;
        if(!keyForASCII(ch,&code,&shift))continue;
        NSString *one=[NSString stringWithCharacters:&ch length:1];
        [self emit:code text:one flags:shift?NSEventModifierFlagShift:0];
    }
}
- (void)sendFile:(id)sender {
    (void)sender;
    if(self.busy || self.device || self.manualPause)return;
    if(@available(macOS 15.0,*)){
        if(vm.state!=VZVirtualMachineStateRunning){[self tell:@"USB belum siap" detail:@"Tunggu sampai Android menyala."];return;}
        NSOpenPanel *browser=[NSOpenPanel openPanel];browser.canChooseDirectories=NO;browser.allowsMultipleSelection=NO;
        browser.prompt=@"Kirim berkas";browser.message=@"Hanya berkas ini yang disalin ke USB baca-saja, hingga 32 MiB.";
        [browser beginSheetModalForWindow:self.display.window completionHandler:^(NSModalResponse response){
            if(response!=NSModalResponseOK)return;
            self.busy=YES;self.usbStatus=@"Menyalin berkas…";[self refreshUSB];
            NSURL *source=browser.URL;
            dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0),^{
                NSFileManager *fm=NSFileManager.defaultManager;
                NSURL *tmp=[fm.temporaryDirectory URLByAppendingPathComponent:[@"gw-" stringByAppendingString:NSUUID.UUID.UUIDString] isDirectory:YES];
                [fm createDirectoryAtURL:tmp withIntermediateDirectories:NO attributes:@{NSFilePosixPermissions:@0700} error:nil];
                NSURL *image=[tmp URLByAppendingPathComponent:@"package.img"];
                BOOL ok=writeTransferImage(source,image);
                dispatch_async(dispatch_get_main_queue(),^{
                    if(!ok){[fm removeItemAtURL:tmp error:nil];[self finishUSB:@"Pilih satu berkas lokal hingga 32 MiB."];return;}
                    NSError *error=nil; VZUSBMassStorageDevice *disk=usbDisk(image,&error);
                    VZUSBController *controller=vm.usbControllers.firstObject;
                    if(controller && disk){
                        [controller attachDevice:disk completionHandler:^(NSError *e){
                            if(e){removeMedia(image);[self finishUSB:e.localizedDescription];return;}
                            self.imageURL=image;self.device=disk;self.usbStatus=@"Berkas di USB · buka Files › AGENTFONE";[self finishUSB:nil];
                        }];
                    }else{removeMedia(image);[self finishUSB:@"USB tidak tersedia."];}
                });
            });
        }];
    }else [self tell:@"Perlu macOS 15" detail:@"USB virtual memerlukan macOS 15 atau lebih baru."];
}
- (BOOL)copyDisk:(NSURL *)from to:(NSURL *)to replace:(BOOL)replace {
    struct stat st;
    if(lstat(from.fileSystemRepresentation,&st) || !S_ISREG(st.st_mode) || st.st_size<=0)return NO;
    NSURL *tmp=[to URLByAppendingPathExtension:NSUUID.UUID.UUIDString];
    const char *path=tmp.fileSystemRepresentation;
    // Only unsupported cloning falls back. Never retry ENOSPC or permission failures.
    if(clonefile(from.fileSystemRepresentation,path,CLONE_NOFOLLOW)){
        int reason=errno;
        if(reason==EEXIST)return NO;
        if(unlink(path) && errno!=ENOENT)return NO;
        if(reason!=ENOTSUP && reason!=EXDEV && reason!=ENOSYS)return NO;
        int in=open(from.fileSystemRepresentation,O_RDONLY|O_NOFOLLOW|O_CLOEXEC);
        if(in<0)return NO;
        int out=open(path,O_WRONLY|O_CREAT|O_EXCL|O_CLOEXEC,0600);
        BOOL saved=out>=0 && !fcopyfile(in,out,NULL,COPYFILE_DATA) && !fsync(out);
        if(close(in))saved=NO;
        if(out<0)return NO;
        if(close(out) || !saved){unlink(path);return NO;}
    }
    struct stat copied;
    BOOL ok=!lstat(path,&copied) && S_ISREG(copied.st_mode) && copied.st_size==st.st_size &&
        !chmod(path,0600) && (replace ? rename(path,to.fileSystemRepresentation) :
                              renamex_np(path,to.fileSystemRepresentation,RENAME_EXCL))==0;
    if(!ok)unlink(path);
    return ok;
}
- (BOOL)requireStoppedDisk {
    if(vm && vm.state==VZVirtualMachineStateStopped)return YES;
    [self tell:@"Matikan Android dulu" detail:@"Tunggu sampai mesin berhenti sepenuhnya. Jeda saja tidak cukup."];
    return NO;
}
- (BOOL)stageBackup:(NSURL *)source at:(NSURL *)target {
    if(!link(source.fileSystemRepresentation,target.fileSystemRepresentation))return YES;
    if(errno!=ENOTSUP && errno!=EPERM && errno!=ENOSYS)return NO;
    return [self copyDisk:source to:target replace:NO];
}
- (BOOL)publishBackup:(NSURL *)next to:(NSURL *)dest previous:(NSURL *)prev rescue:(NSURL **)rescue {
    struct stat primary, previous;
    if(lstat(dest.fileSystemRepresentation,&primary))
        return errno==ENOENT && !rename(next.fileSystemRepresentation,dest.fileSystemRepresentation);
    if(!S_ISREG(primary.st_mode))return NO;
    NSURL *rollback=nil;
    if(!lstat(prev.fileSystemRepresentation,&previous)){
        if(!S_ISREG(previous.st_mode))return NO;
        // Already rotated: neither publication nor failure needs to change prev.
        if(previous.st_dev==primary.st_dev && previous.st_ino==primary.st_ino)
            return !rename(next.fileSystemRepresentation,dest.fileSystemRepresentation);
        rollback=[prev URLByAppendingPathExtension:NSUUID.UUID.UUIDString];
        if(![self stageBackup:prev at:rollback])return NO;
    }else if(errno!=ENOENT)return NO;

    // Replace prev atomically without moving the live primary out of the way.
    NSURL *alias=[prev URLByAppendingPathExtension:NSUUID.UUID.UUIDString];
    BOOL staged=[self stageBackup:dest at:alias];
    if(!staged || rename(alias.fileSystemRepresentation,prev.fileSystemRepresentation)){
        if(staged)unlink(alias.fileSystemRepresentation);
        if(rollback)unlink(rollback.fileSystemRepresentation); // prev is still intact
        return NO;
    }
    if(rename(next.fileSystemRepresentation,dest.fileSystemRepresentation)){
        if(rollback){
            if(rename(rollback.fileSystemRepresentation,prev.fileSystemRepresentation))*rescue=rollback;
        }else if(unlink(prev.fileSystemRepresentation) && errno!=ENOENT)*rescue=prev;
        return NO;
    }
    if(rollback)unlink(rollback.fileSystemRepresentation);
    return YES;
}
- (void)backupData:(id)sender {
    (void)sender;
    if(![self requireStoppedDisk])return;
    NSURL *dest=[sessionDir() URLByAppendingPathComponent:@"data-backup.img"];
    NSURL *prev=[sessionDir() URLByAppendingPathComponent:@"data-backup.prev.img"];
    NSURL *next=[dest URLByAppendingPathExtension:NSUUID.UUID.UUIDString];
    if(![self copyDisk:sessionDisk() to:next replace:NO]){
        [self tell:@"Cadangan gagal" detail:@"Gagal membuat salinan baru. Periksa ruang kosong dan izin folder sesi."];
        return;
    }
    NSURL *rescue=nil;
    if(![self publishBackup:next to:dest previous:prev rescue:&rescue]){
        unlink(next.fileSystemRepresentation);
        NSString *detail=rescue ? [NSString stringWithFormat:@"Gagal membatalkan rotasi. Simpan salinan ini sebelum mencoba lagi: %@",rescue.path] :
            @"Periksa data-backup.img dan data-backup.prev.img sebelum mencoba lagi.";
        [self tell:@"Cadangan gagal" detail:detail];
        return;
    }
    [self tell:@"Cadangan siap" detail:dest.path];
}
- (BOOL)prepareReplacement:(NSURL *)source safety:(NSURL *)aside {
    unsigned long long size=fileSize(sessionDisk());
    if(!size || fileSize(source)!=size){
        [self tell:@"Disk tidak sesuai" detail:@"Disk sesi atau sumber tidak tersedia atau ukurannya berbeda."];
        return NO;
    }
    if(![self copyDisk:sessionDisk() to:aside replace:YES]){
        [self tell:@"Salinan pengaman gagal" detail:@"Operasi dibatalkan. Periksa ruang kosong dan izin folder sesi."];
        return NO;
    }
    return YES;
}
- (void)restoreData:(id)sender {
    (void)sender;
    if(![self requireStoppedDisk])return;
    NSAlert *alert=[NSAlert new];alert.messageText=@"Pulihkan cadangan?";
    alert.informativeText=@"Ganti disk sesi dengan data-backup.img? Salinan pengaman akan mengganti data-before-restore.img jika sudah ada.";
    [alert addButtonWithTitle:@"Pulihkan"];[alert addButtonWithTitle:@"Batal"];
    if([alert runModal]!=NSAlertFirstButtonReturn || ![self requireStoppedDisk])return;
    NSURL *backup=[sessionDir() URLByAppendingPathComponent:@"data-backup.img"];
    NSURL *aside=[sessionDir() URLByAppendingPathComponent:@"data-before-restore.img"];
    if(![self prepareReplacement:backup safety:aside])return;
    if([self copyDisk:backup to:sessionDisk() replace:YES])[self tell:@"Pemulihan selesai" detail:@"Buka ulang Agentfone Phone untuk memakai disk yang dipulihkan."];
    else [self tell:@"Pemulihan gagal" detail:@"Gagal memasang cadangan. Periksa data-before-restore.img sebelum mencoba lagi."];
}
- (void)resetData:(id)sender {
    (void)sender;
    if(![self requireStoppedDisk])return;
    NSAlert *alert=[NSAlert new];alert.messageText=@"Reset data Android?";
    alert.informativeText=@"Ganti disk sesi dengan seed? Salinan pengaman akan mengganti data-before-reset.img jika sudah ada.";
    [alert addButtonWithTitle:@"Reset"];[alert addButtonWithTitle:@"Batal"];
    if([alert runModal]!=NSAlertFirstButtonReturn || ![self requireStoppedDisk])return;
    NSURL *seed=[asset(@"preview5") URLByAppendingPathComponent:@"seed.img"];
    NSURL *aside=[sessionDir() URLByAppendingPathComponent:@"data-before-reset.img"];
    if(![self prepareReplacement:seed safety:aside])return;
    if([self copyDisk:seed to:sessionDisk() replace:YES])[self tell:@"Reset selesai" detail:@"Buka ulang Agentfone Phone."];
    else [self tell:@"Reset gagal" detail:@"Gagal memasang seed. Periksa data-before-reset.img sebelum mencoba lagi."];
}
- (void)expandData:(id)sender {
    (void)sender;
    [self tell:@"Perluas disk" detail:@"Disk sesi saat ini 2 GiB. Perluasan ke 4 GiB membutuhkan boot ulang dan belum diaktifkan otomatis agar data lama tidak rusak. Cadangkan dulu, lalu minta perluasan pada salinan."];
}
- (void)captureShot:(id)sender {
    (void)sender;
    NSView *view=self.display;
    NSBitmapImageRep *rep=[view bitmapImageRepForCachingDisplayInRect:view.bounds];
    [view cacheDisplayInRect:view.bounds toBitmapImageRep:rep];
    NSData *png=[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
    NSURL *out=[sessionDir() URLByAppendingPathComponent:@"screenshot.png"];
    [png writeToURL:out atomically:YES];
    [self tell:@"Tangkapan layar" detail:out.path];
}
- (void)showDiagnostics:(id)sender {
    (void)sender;
    NSString *ready=androidReady?@"Android melaporkan boot selesai.":@"Belum ada tanda boot selesai di log serial.";
    NSString *tail=serialTail.length?serialTail:@"(log serial masih kosong)";
    if(tail.length>1200)tail=[tail substringFromIndex:tail.length-1200];
    NSMutableString *safe=[NSMutableString string];
    for(NSString *line in [tail componentsSeparatedByString:@"\n"]){
        if([line rangeOfString:@"avc:"].location!=NSNotFound || [line rangeOfString:@"boot"].location!=NSNotFound
           || [line rangeOfString:@"ANR"].location!=NSNotFound || [line rangeOfString:@"Fatal"].location!=NSNotFound
           || [line rangeOfString:@"vold"].location!=NSNotFound)
            [safe appendFormat:@"%@\n",line];
    }
    [self tell:@"Diagnostik host" detail:[NSString stringWithFormat:@"%@\nLog: %@\nHost: %@\nGuest x86_64 VZ: %@\n\nCuplikan tersaring:\n%@",
        ready, [sessionDir() URLByAppendingPathComponent:@"serial.log"].path, hostArch(),
        intelGuestSupported()?@"didukung":@"ditolak di Apple Silicon", safe.length?safe:@"(tidak ada baris boot/avc/vold/ANR)"]];
}
- (void)showFeatures:(id)sender {
    (void)sender;
    [self tell:@"Fitur perangkat" detail:@"Tersedia: layar sentuh virtual, keyboard, USB APK baca-saja, GPS tiruan lewat APK pengguna.\nTidak tersedia: kamera, Bluetooth, mikrofon sampai izin Mac diberikan, biometrik, jaringan bawaan, ADB.\nAudio keluaran dicoba lewat virtio-sound dan masih perlu uji di Mac."];
}
- (void)flutterHelp:(id)sender {
    (void)sender;
    [self tell:@"Flutter dan debugger" detail:@"Hot reload membutuhkan ADB. Build ini tidak membuka port debug. Setelah jalur ADB localhost tersedia, jalankan flutter run dari Mac dan sambungkan ulang setelah Android dimulai ulang. Jangan membuka ADB ke jaringan umum."];
}
- (BOOL)windowShouldClose:(NSWindow *)sender {
    (void)sender;
    if(self.closeApproved)return YES;
    if(self.busy){
        [self tell:@"Transfer masih berjalan" detail:@"Batalkan atau selesaikan USB sebelum menutup. Data sesi tidak dihapus."];
        return NO;
    }
    [self requestGuestStop:YES];
    return NO;
}
- (void)requestGuestStop:(BOOL)thenQuit {
    if(shuttingDown)return;
    shuttingDown=YES;
    self.display.window.title=@"Agentfone  ·  Mematikan Android…";
    void (^finish)(void)=^{
        shuttingDown=NO;self.closeApproved=YES;setKeepAwake(NO);
        if(thenQuit)[NSApp terminate:nil];
    };
    if(!vm || vm.state==VZVirtualMachineStateStopped){finish();return;}
    NSError *error=nil;
    if(vm.canRequestStop && [vm requestStopWithError:&error]){
        // Poll instead of a single 20 s timer. refreshPower used to rewrite the title while the guest was still stopping.
        __block NSInteger waits=0;
        [NSTimer scheduledTimerWithTimeInterval:1 repeats:YES block:^(NSTimer *timer){
            waits++;
            if(vm.state==VZVirtualMachineStateStopped){[timer invalidate];finish();return;}
            if(waits<60)return;
            [timer invalidate];
            NSAlert *alert=[NSAlert new];alert.messageText=@"Android belum selesai mati";
            alert.informativeText=@"Menunggu lebih lama melindungi data. Paksa berhenti hanya jika tamu tidak merespons.";
            [alert addButtonWithTitle:@"Tunggu"];[alert addButtonWithTitle:@"Paksa berhenti"];[alert addButtonWithTitle:@"Batal"];
            NSModalResponse r=[alert runModal];
            if(r==NSAlertSecondButtonReturn && vm.canStop){
                [vm stopWithCompletionHandler:^(NSError *e){(void)e;finish();}];
            }else if(r==NSAlertThirdButtonReturn){shuttingDown=NO;self.display.window.title=@"Agentfone  ·  Phone";}
            else {
                dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 20*NSEC_PER_SEC), dispatch_get_main_queue(), ^{
                    if(vm.state==VZVirtualMachineStateStopped)finish();
                    else {shuttingDown=NO;[self tell:@"Masih berjalan" detail:@"Android belum berhenti. Jendela tetap terbuka."];}
                });
            }
        }];
        return;
    }
    NSAlert *alert=[NSAlert new];alert.messageText=@"Tidak bisa meminta Android mati";
    alert.informativeText=error.localizedDescription?:@"Tamu tidak menerima permintaan berhenti.";
    [alert addButtonWithTitle:@"Paksa berhenti"];[alert addButtonWithTitle:@"Batal"];
    if([alert runModal]==NSAlertFirstButtonReturn && vm.canStop)
        [vm stopWithCompletionHandler:^(NSError *e){(void)e;finish();}];
    else shuttingDown=NO;
}
- (void)install:(VZVirtualMachineView *)display {
    self.activeProfile=selectedProfile();
    self.display=display;[self installInputMonitor];
    NSWindow *window=display.window;
    window.delegate=self;
    [window registerForDraggedTypes:@[NSPasteboardTypeFileURL]];
    self.resume=[NSButton buttonWithTitle:@"▶   Lanjutkan Android   ⌘P" target:self action:@selector(togglePause:)];
    self.resume.bezelStyle=NSBezelStyleRounded;self.resume.tag=725;self.resume.hidden=YES;
    self.resume.bezelColor=NSColor.systemTealColor;[display.superview addSubview:self.resume];
    Rail *bar=[Rail new];bar.wantsLayer=YES;
    bar.layer.backgroundColor=[NSColor colorWithSRGBRed:.085 green:.105 blue:.13 alpha:1].CGColor;
    self.rail=bar;bar.hidden=[prefs() boolForKey:@"Compact"];
    [display.superview addSubview:bar];[self layoutPhone];
    NSTitlebarAccessoryViewController *accessory=[NSTitlebarAccessoryViewController new];
    NSButton *toggle=icon(@"sidebar.right",@"Buka atau tutup navigasi  ⌘B",self,@selector(toggleRail:));
    toggle.frame=NSMakeRect(0,0,40,25);accessory.view=toggle;accessory.layoutAttribute=NSLayoutAttributeRight;
    [window addTitlebarAccessoryViewController:accessory];
    NSArray *labels=@[@"Kembali · Esc, klik kanan, atau ⌘[",@"Beranda  ⌘1",@"Aplikasi terbaru  ⌘2",@"Bangunkan layar · Shift",@"Jeda Android  ⌘P",@"Setelan Android, notifikasi dan tombol lain"];
    NSArray *symbols=@[@"chevron.backward",@"house",@"square.on.square",@"sun.max",@"pause.fill",@"ellipsis.circle"];
    const int tags[]={53,721,722,49,723,724};
    SEL actions[]={@selector(send:),@selector(home:),@selector(recent:),@selector(wakeScreen:),@selector(togglePause:),@selector(tools:)};
    for(NSUInteger i=0;i<labels.count;i++){
        Tool *b=icon(symbols[i],labels[i],self,actions[i]);b.tag=tags[i];
        if(i==0)b.identifier=@"\033";
        if(i==1)b.contentTintColor=NSColor.systemMintColor;
        if(i==3)b.identifier=@"";
        if(i==4)self.power=b;
        b.frame=NSMakeRect(10,NSHeight(bar.bounds)-48-i*40-(i>=3?18:0),36,35);
        b.autoresizingMask=NSViewMinYMargin;[bar addSubview:b];
    }
    display.capturesSystemKeys=[prefs() boolForKey:@"CaptureKeys"];
    Tool *gps=icon(@"location",@"Uji GPS  ⌘L",self,@selector(location:));
    gps.tag=717;gps.frame=NSMakeRect(10,104,36,36);[bar addSubview:gps];
    NSBox *section=[NSBox new];section.boxType=NSBoxSeparator;section.frame=NSMakeRect(14,155,28,1);[bar addSubview:section];
    self.package=icon(@"shippingbox",@"Kirim APK",self,@selector(chooseAPK:));
    self.package.tag=711;self.package.frame=NSMakeRect(10,59,36,36);[bar addSubview:self.package];[self refreshUSB];
    [NSNotificationCenter.defaultCenter addObserverForName:NSApplicationWillTerminateNotification object:nil queue:nil usingBlock:^(NSNotification *n){(void)n;removeMedia(self.imageURL);setKeepAwake(NO);}];
    Tool *gear=icon(@"gearshape",@"Pengaturan  ⌘,",self,@selector(settings:));
    gear.frame=NSMakeRect(10,14,36,36);gear.contentTintColor=NSColor.systemMintColor;[bar addSubview:gear];
    NSBox *line=[NSBox new];line.boxType=NSBoxSeparator;line.frame=NSMakeRect(14,NSHeight(bar.bounds)-136,28,1);
    line.autoresizingMask=NSViewMinYMargin;[bar addSubview:line];
    for(NSString *name in @[NSWindowDidBecomeKeyNotification,NSWindowDidResizeNotification]){
        [NSNotificationCenter.defaultCenter addObserverForName:name object:window queue:nil usingBlock:^(NSNotification *n){
            [self layoutPhone];if([n.name isEqual:NSWindowDidBecomeKeyNotification])[window makeFirstResponder:display];
        }];
    }
    for(NSString *name in @[NSWindowDidMiniaturizeNotification,NSWindowDidDeminiaturizeNotification,NSWindowDidChangeOcclusionStateNotification]){
        [NSNotificationCenter.defaultCenter addObserverForName:name object:window queue:nil usingBlock:^(NSNotification *n){(void)n;[self syncPower];}];
    }
    [self applyTestingPower];
    __weak Navigation *weakNav=self;
    self.readyTimer=[NSTimer scheduledTimerWithTimeInterval:2 repeats:YES block:^(NSTimer *timer){
        (void)timer; [weakNav refreshPower];
    }];
}
@end

@interface PhoneApp : NSObject <NSApplicationDelegate>
@property(nonatomic,weak) Navigation *nav;
@end
@implementation PhoneApp
- (NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication *)sender {
    (void)sender;
    if(!self.nav || self.nav.closeApproved || !vm)return NSTerminateNow;
    if(self.nav.busy){
        [self.nav tell:@"Transfer masih berjalan" detail:@"Batalkan atau selesaikan USB sebelum menutup. Data sesi tidak dihapus."];
        return NSTerminateCancel;
    }
    [self.nav requestGuestStop:YES];
    return NSTerminateCancel;
}
@end

static NSString *mediaRoot(void) {
    const char *override=getenv("AGENTFONE_VM_IMAGE");
    if(override && override[0]){
        NSString *path=[NSString stringWithUTF8String:override];
        BOOL dir=NO;
        if([[NSFileManager defaultManager] fileExistsAtPath:path isDirectory:&dir] && !dir)
            path=[path stringByDeletingLastPathComponent];
        return path;
    }
    return [NSHomeDirectory() stringByAppendingPathComponent:@"Library/Application Support/Gawai/native/lineage24"];
}
static NSURL *asset(NSString *name) {
    return [NSURL fileURLWithPath:[mediaRoot() stringByAppendingPathComponent:name]];
}
static void syncSharedApps(void) {
    const char *apps=getenv("AGENTFONE_APPS");
    if(!apps || !apps[0])return;
    NSString *dir=[NSString stringWithUTF8String:apps];
    NSString *adb=@"/usr/bin/adb";
    if(![[NSFileManager defaultManager] isExecutableFileAtPath:adb])adb=@"/opt/homebrew/bin/adb";
    if(![[NSFileManager defaultManager] isExecutableFileAtPath:adb])return;
    for(int attempt=0; attempt<60; attempt++){
        NSTask *connect=[NSTask new];
        connect.executableURL=[NSURL fileURLWithPath:adb];
        connect.arguments=@[@"connect",@"127.0.0.1:5555"];
        connect.standardOutput=[NSPipe pipe];
        connect.standardError=[NSPipe pipe];
        if([connect launchAndReturnError:nil])[connect waitUntilExit];
        NSTask *state=[NSTask new];
        state.executableURL=[NSURL fileURLWithPath:adb];
        state.arguments=@[@"-s",@"127.0.0.1:5555",@"get-state"];
        NSPipe *pipe=[NSPipe pipe];
        state.standardOutput=pipe;
        state.standardError=[NSPipe pipe];
        if([state launchAndReturnError:nil]){
            [state waitUntilExit];
            NSString *text=[[NSString alloc] initWithData:[pipe.fileHandleForReading readDataToEndOfFile] encoding:NSUTF8StringEncoding]?:@"";
            if([text containsString:@"device"])break;
        }
        [NSThread sleepForTimeInterval:2];
        if(attempt==59)return;
    }
    NSArray *names=[[NSFileManager defaultManager] contentsOfDirectoryAtPath:dir error:nil]?:@[];
    for(NSString *name in names){
        if(![name.lowercaseString hasSuffix:@".apk"])continue;
        NSTask *install=[NSTask new];
        install.executableURL=[NSURL fileURLWithPath:adb];
        install.arguments=@[@"-s",@"127.0.0.1:5555",@"install",@"-r",[dir stringByAppendingPathComponent:name]];
        install.standardOutput=[NSPipe pipe];
        install.standardError=[NSPipe pipe];
        if([install launchAndReturnError:nil])[install waitUntilExit];
    }
}
static BOOL validMedia(void){
    NSURL *folder=asset(@"preview5");
    NSURL *rd=[folder URLByAppendingPathComponent:@"phone-init-v1.img"];
    NSURL *media=[folder URLByAppendingPathComponent:@"phone-vz-v3.iso"];
    NSURL *gfx=[folder URLByAppendingPathComponent:@"driver.img"]; if(!matches(gfx,@"fa0c5aa6d9d1eeb4a53a4e8b6eb256cc4415e095658d2b6a97a7ff6c4c962985"))return NO;
    if(!matches(asset(@"kernel"),@"4a34545b753ed120acbcbedf3004aa8939512856cc3c1f1f0cf52de01f1aea1b") || !matches(rd,@"8371955fa2e7e780d94348a85fb173c73d3d7cbab079b835997312f3348eb98d") || !verifyPhoneISO(media)) return NO;
    return YES;
}
static int bootPhone(BOOL check,GWProfile profile){
    if(!check && !intelGuestSupported())return 71;
    if(profile.width!=widths[widthIndex(profile.width)] ||
       profile.memoryMiB!=memories[memoryIndex(profile.memoryMiB)] ||
       profile.cores<2 || profile.cores>3 || (NSUInteger)profile.cores>VZVirtualMachineConfiguration.maximumAllowedCPUCount)return 64;
    umask(0077);
    NSURL *folder=asset(@"preview5");
    NSURL *seed=[folder URLByAppendingPathComponent:@"seed.img"];
    NSURL *dataURL=seed;
    if(!check){
        int lock=open([folder URLByAppendingPathComponent:@"preview.lock"].fileSystemRepresentation,O_CREAT|O_RDWR|O_NOFOLLOW,0600);
        if(lock<0 || flock(lock,LOCK_EX|LOCK_NB))return 6;
        NSURL *phone=[folder URLByAppendingPathComponent:@"phone-v1"];
        struct stat st;
        if(mkdir(phone.fileSystemRepresentation,0700) && errno!=EEXIST)return 7;
        if(lstat(phone.fileSystemRepresentation,&st)||!S_ISDIR(st.st_mode)||st.st_uid!=geteuid()||(st.st_mode&077))return 7;
        NSURL *backup=[phone URLByAppendingPathComponent:@"alpha-backup.img"];
        NSURL *session=[phone URLByAppendingPathComponent:@"data.img"];
        if(lstat(session.fileSystemRepresentation,&st)){
            if(errno!=ENOENT)return 7;
            if(lstat(backup.fileSystemRepresentation,&st)==0){
                if(!S_ISREG(st.st_mode)||st.st_size!=2147483648LL||st.st_uid!=geteuid())return 7;
                seed=backup;
            }else if(errno!=ENOENT)return 7;
            if(clonefile(seed.fileSystemRepresentation,session.fileSystemRepresentation,CLONE_NOFOLLOW))return 8;
            if(chmod(session.fileSystemRepresentation,0600))return 8;
        }else if(!S_ISREG(st.st_mode)||st.st_nlink!=1||st.st_uid!=geteuid()||st.st_size!=2147483648LL||(st.st_mode&077))return 8;
        dataURL=session;
        if(volumeFreeBytes(phone)<512*1024*1024)return 9;
    }
    NSURL *rd=[folder URLByAppendingPathComponent:@"phone-init-v1.img"];
    NSURL *media=[folder URLByAppendingPathComponent:@"phone-vz-v3.iso"];

    VZVirtualMachineConfiguration *c=[VZVirtualMachineConfiguration new];
    VZLinuxBootLoader *boot=[[VZLinuxBootLoader alloc] initWithKernelURL:asset(@"kernel")];
    boot.initialRamdiskURL=rd;
    boot.commandLine=@"console=hvc0 fbcon=map:1 loglevel=7 binder.devices=binder,hwbinder,vndbinder binder.impl=rust log_buf_len=4M loop.max_part=7 loop.max_loop=5 printk.devkmsg=on rw androidboot.addon_fstab_suffix=basic androidboot.console=tty0 androidboot.hardware=generic androidboot.init_fatal_pause=true firmware_class.path=/mnt/vendor/firmware/ rdinit=/system/bin/generic_init sysctl.kernel.firmware_config.force_sysfs_fallback=1 sysctl.kernel.modprobe=/vendor/bin/modprobe_kernel androidboot.android_dir=android-Generic_x86_64 androidboot.live=1 androidboot.android_iso_uuid=2026-11-22-09-57-28-00 androidboot.mount_system=imgs androidboot.mount_userdata=std_parts androidboot.hw_egl=2 androidboot.gles_version=196609 androidboot.mount_firmware=img androidboot.graphics=swiftshader androidboot.selinux=enforcing androidboot.vendor.apex.com.android.hardware.graphics.allocator=com.android.hardware.graphics.allocator.minigbm_upstream.apex androidboot.vendor.apex.com.android.hardware.graphics.composer=com.android.hardware.graphics.composer.drm_hwcomposer_upstream.apex androidboot.vendor.apex.com.android.hardware.usb.gadget=com.android.hardware.usb.gadget.none.apex androidboot.vendor.apex.org.lineageos.device.graphics.vulkan=org.lineageos.device.graphics.vulkan.swiftshader.apex ";
    // The virtual panel has no physical EDID. Keep a 360 dp-wide Android phone.
    NSInteger density=profile.width*160/360;
    boot.commandLine=[boot.commandLine stringByAppendingFormat:@"androidboot.lcd_density=%ld ",(long)density];
    c.bootLoader=boot;c.CPUCount=2;
    if(profile.cores==3)c.CPUCount=3;
    c.memorySize=(uint64_t)profile.memoryMiB<<20;
    c.networkDevices=@[];c.directorySharingDevices=@[];
    if(networkWanted()){
        VZVirtioNetworkDeviceConfiguration *nic=[[VZVirtioNetworkDeviceConfiguration alloc] init];
        nic.attachment=[[VZNATNetworkDeviceAttachment alloc] init];
        c.networkDevices=@[nic];
    }
    if(@available(macOS 15.0,*))c.usbControllers=@[[[VZXHCIControllerConfiguration alloc]init]];
    c.entropyDevices=@[[[VZVirtioEntropyDeviceConfiguration alloc] init]];
    c.memoryBalloonDevices=@[[[VZVirtioTraditionalMemoryBalloonDeviceConfiguration alloc] init]];
    if(@available(macOS 12.0,*)){
        VZVirtioSoundDeviceConfiguration *sound=[[VZVirtioSoundDeviceConfiguration alloc] init];
        VZVirtioSoundDeviceOutputStreamConfiguration *output=[[VZVirtioSoundDeviceOutputStreamConfiguration alloc] init];
        output.sink=[[VZHostAudioOutputStreamSink alloc] init];
        sound.streams=@[output];
        c.audioDevices=@[sound];
    }
    VZVirtioConsoleDeviceSerialPortConfiguration *port=[[VZVirtioConsoleDeviceSerialPortConfiguration alloc] init];
    if(!check)startSerialCapture();
    NSFileHandle *serialWrite=(!check && serialPipe)?serialPipe.fileHandleForWriting:NSFileHandle.fileHandleWithStandardOutput;
    port.attachment=[[VZFileHandleSerialPortAttachment alloc] initWithFileHandleForReading:nil fileHandleForWriting:serialWrite];
    c.serialPorts=@[port];
    NSError *err=nil;
    VZDiskImageStorageDeviceAttachment *disk=[[VZDiskImageStorageDeviceAttachment alloc] initWithURL:media readOnly:YES error:&err];
    if(!disk.readOnly){NSLog(@"%@",err);return 1;}
    NSURL *gfx=[folder URLByAppendingPathComponent:@"driver.img"];
    VZDiskImageStorageDeviceAttachment *data=[[VZDiskImageStorageDeviceAttachment alloc] initWithURL:dataURL readOnly:check error:&err]; if(!data)return 8; VZDiskImageStorageDeviceAttachment *driver=[[VZDiskImageStorageDeviceAttachment alloc] initWithURL:gfx readOnly:YES error:&err];if(!driver.readOnly)return 10; c.storageDevices=@[[[VZVirtioBlockDeviceConfiguration alloc] initWithAttachment:disk],[[VZVirtioBlockDeviceConfiguration alloc] initWithAttachment:driver],[[VZVirtioBlockDeviceConfiguration alloc] initWithAttachment:data]];
    VZVirtioGraphicsDeviceConfiguration *gpu=[[VZVirtioGraphicsDeviceConfiguration alloc]init];
    BOOL land=!check && [prefs() boolForKey:@"Landscape"];
    NSInteger pixW=land?profile.width*16/9:profile.width, pixH=land?profile.width:profile.width*16/9;
    VZVirtioGraphicsScanoutConfiguration *screen=profile.width==540 && !land?
        [[VZVirtioGraphicsScanoutConfiguration alloc]initWithWidthInPixels:540 heightInPixels:960]:
        profile.width==360 && !land?[[VZVirtioGraphicsScanoutConfiguration alloc]initWithWidthInPixels:360 heightInPixels:640]:
        land?[[VZVirtioGraphicsScanoutConfiguration alloc]initWithWidthInPixels:pixW heightInPixels:pixH]:
        [[VZVirtioGraphicsScanoutConfiguration alloc]initWithWidthInPixels:432 heightInPixels:768];
    if(screen.widthInPixels!=pixW || screen.heightInPixels!=pixH ||
       c.CPUCount!=(NSUInteger)profile.cores || c.memorySize!=((uint64_t)profile.memoryMiB<<20))return 66;
    gpu.scanouts=@[screen];
    c.graphicsDevices=@[gpu]; c.keyboards=@[[[VZUSBKeyboardConfiguration alloc]init]]; c.pointingDevices=@[[[VZUSBScreenCoordinatePointingDeviceConfiguration alloc] init]];
    NSUInteger wantNic=networkWanted()?1:0;
    if(c.networkDevices.count!=wantNic||c.directorySharingDevices.count||c.storageDevices.count!=3||![c validateWithError:&err]){NSLog(@"%@",err);return 2;}
    fprintf(stderr,"validated: ISO ro, %lu NIC, 0 shares, phone-v1\n",(unsigned long)c.networkDevices.count);
    fprintf(stderr,"profile %lux%lu, CPU=%lu, memory=%llu MiB\n",(unsigned long)screen.widthInPixels,(unsigned long)screen.heightInPixels,(unsigned long)c.CPUCount,(unsigned long long)c.memorySize>>20);
    if(check)return 0;
    vm=[[VZVirtualMachine alloc]initWithConfiguration:c];
    [NSApplication sharedApplication]; [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
    static NSWindow *window;
    BOOL compact=[prefs() boolForKey:@"Compact"];
    CGFloat h=MIN(640,floor((NSScreen.mainScreen.visibleFrame.size.height-56)/16)*16);
    NSRect r=land?NSMakeRect(0,0,h+ (compact?0:56), h*9/16):NSMakeRect(0,0,h*9/16+(compact?0:56),h);
    window=[[NSWindow alloc]initWithContentRect:r styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskMiniaturizable|NSWindowStyleMaskResizable backing:NSBackingStoreBuffered defer:NO];
    window.title=@"Agentfone  ·  Phone";
    window.backgroundColor=[NSColor colorWithSRGBRed:.075 green:.09 blue:.12 alpha:1];
    window.appearance=[NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
    VZVirtualMachineView *view=[[PhoneDisplay alloc]initWithFrame:NSMakeRect(0,0,land?h:h*9/16,land?h*9/16:h)];
    view.virtualMachine=vm;[window.contentView addSubview:view];
    window.acceptsMouseMovedEvents=YES;
    if(@available(macOS 14.0,*))view.automaticallyReconfiguresDisplay=NO;
    static Navigation *nav;nav=[Navigation new];[nav install:view];
    static PhoneApp *app;app=[PhoneApp new];app.nav=nav;NSApp.delegate=app;

    window.releasedWhenClosed=NO;
    [window center];[window makeKeyAndOrderFront:nil];[window makeFirstResponder:view];
    NSMenu *bar=[NSMenu new];NSMenuItem *item=[NSMenuItem new];[bar addItem:item];
    NSMenu *menu=[NSMenu new];[menu addItemWithTitle:@"Keluar dari Agentfone" action:@selector(terminate:) keyEquivalent:@"q"];
    [menu insertItemWithTitle:@"Tampilkan / sembunyikan navigasi" action:@selector(toggleRail:) keyEquivalent:@"b" atIndex:0].target=nav;
    [menu insertItemWithTitle:@"Pengaturan…" action:@selector(settings:) keyEquivalent:@"," atIndex:0].target=nav;
    [menu insertItemWithTitle:@"Kirim APK…" action:@selector(chooseAPK:) keyEquivalent:@"o" atIndex:2].target=nav;
    NSMenuItem *gps=[menu insertItemWithTitle:@"Kirim Agentfone GPS Test" action:@selector(chooseAPK:) keyEquivalent:@"" atIndex:3];gps.target=nav;gps.tag=712;
    NSMenuItem *monitor=[menu insertItemWithTitle:@"Kirim Agentfone GPS Monitor" action:@selector(chooseAPK:) keyEquivalent:@"" atIndex:4];monitor.target=nav;monitor.tag=714;
    [menu insertItemWithTitle:@"Uji GPS…" action:@selector(location:) keyEquivalent:@"l" atIndex:2].target=nav;
    [menu insertItemWithTitle:@"Kembali di Android" action:@selector(back:) keyEquivalent:@"[" atIndex:2].target=nav;
    NSMenuItem *both=[menu insertItemWithTitle:@"Kirim kedua APK GPS" action:@selector(chooseAPK:) keyEquivalent:@"" atIndex:5];both.target=nav;both.tag=718;
    [menu insertItemWithTitle:@"Tempel teks ke Android" action:@selector(pasteToGuest:) keyEquivalent:@"v" atIndex:6].target=nav;
    [menu insertItemWithTitle:@"Kirim satu berkas…" action:@selector(sendFile:) keyEquivalent:@"" atIndex:7].target=nav;
    [menu insertItemWithTitle:@"Cadangkan data…" action:@selector(backupData:) keyEquivalent:@"" atIndex:8].target=nav;
    [menu insertItemWithTitle:@"Pulihkan cadangan…" action:@selector(restoreData:) keyEquivalent:@"" atIndex:9].target=nav;
    [menu insertItemWithTitle:@"Reset data…" action:@selector(resetData:) keyEquivalent:@"" atIndex:10].target=nav;
    [menu insertItemWithTitle:@"Tangkapan layar" action:@selector(captureShot:) keyEquivalent:@"s" atIndex:11].target=nav;
    [menu insertItemWithTitle:@"Logcat…" action:@selector(showLogcat:) keyEquivalent:@"" atIndex:12].target=nav;
    [menu insertItemWithTitle:@"Diagnostik…" action:@selector(showDiagnostics:) keyEquivalent:@"d" atIndex:12].target=nav;
    [menu insertItemWithTitle:@"Fitur perangkat…" action:@selector(showFeatures:) keyEquivalent:@"" atIndex:13].target=nav;
    [menu insertItemWithTitle:@"Flutter / debugger…" action:@selector(flutterHelp:) keyEquivalent:@"" atIndex:14].target=nav;
    [menu insertItem:NSMenuItem.separatorItem atIndex:15];
    item.submenu=menu;
    NSMenuItem *phone=[NSMenuItem new];[bar addItem:phone];
    NSMenu *controls=[[NSMenu alloc]initWithTitle:@"Android"];
    [controls addItemWithTitle:@"Beranda" action:@selector(home:) keyEquivalent:@"1"].target=nav;
    [controls addItemWithTitle:@"Aplikasi terbaru" action:@selector(recent:) keyEquivalent:@"2"].target=nav;
    [controls addItemWithTitle:@"Jeda / lanjutkan" action:@selector(togglePause:) keyEquivalent:@"p"].target=nav;
    [controls addItem:NSMenuItem.separatorItem];
    [controls addItemWithTitle:@"Kontrol lainnya" action:nil keyEquivalent:@""].submenu=nav.toolsMenu;
    phone.submenu=controls; NSApp.mainMenu=bar;
    [NSNotificationCenter.defaultCenter addObserverForName:NSWindowWillCloseNotification object:window queue:nil usingBlock:^(NSNotification *n){ (void)n; if(nav.closeApproved)[NSApp terminate:nil]; }];
    [vm startWithCompletionHandler:^(NSError *e){if(e){NSLog(@"%@",e);exit(3);}[nav syncPower];fprintf(stderr,"started window=%ld\n",(long)window.windowNumber);dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY,0),^{syncSharedApps();});}];
    return 0;
}

int main(int argc,char **argv){@autoreleasepool {
    if(argc==2 && !strcmp(argv[1],"--check-host")){
        printf("host=%s vz_intel_guest=%s selinux=enforcing network=off\n",
            hostArch().UTF8String, intelGuestSupported()?"yes":"no");
        return intelGuestSupported()?0:71;
    }
    if(argc==2 && !strcmp(argv[1],"--check-usb")){
        if(@available(macOS 15.0,*)){
            if(!validGPS(gpsAPK()) || !validMonitor(monitorAPK()) || !validDrive(driveAPK()))return 67;
            for(int i=0;i<4;i++){
                NSURL *source=i==3?driveAPK():i==1?monitorAPK():gpsAPK();
                NSURL *image=makeMedia(source,i==2);if(!image)return 68;
                NSError *error=nil;
                VZUSBMassStorageDevice *disk=usbDisk(image,&error);
                removeMedia(image);
                if(!disk || error || [NSFileManager.defaultManager fileExistsAtPath:image.path])return 69;
                printf("%s: digest, FAT writer, read-only VZ USB object, cleanup OK (no guest)\n",i==2?"GPS pair":source.lastPathComponent.UTF8String);
            }
            return 0;
        }
        return 70;
    }
    if(argc==2 && !strcmp(argv[1],"--check"))return validMedia()?bootPhone(YES,selectedProfile()):65;
    if(argc==2 && !strcmp(argv[1],"--check-profiles")){
        if(!validMedia())return 65;
        unsigned int count=0;
        for(NSInteger i=0;i<widthCount;i++)for(NSInteger j=0;j<memoryCount;j++)for(NSInteger k=2;k<=3;k++){@autoreleasepool{
            if((NSUInteger)k>VZVirtualMachineConfiguration.maximumAllowedCPUCount)continue;
            int status=bootPhone(YES,(GWProfile){widths[i],memories[j],k});
            if(status)return status;
            count++;
        }}
        printf("Validated %u VZ profiles with read-only seed; no guest started.\n",count);
        return count?0:64;
    }
    if(argc>1)return 64;
    if(!intelGuestSupported()){
        [NSApplication sharedApplication];
        NSAlert *a=[NSAlert new];a.messageText=@"Agentfone Phone di Apple Silicon";
        a.informativeText=@"Image Android x86_64 ini tidak bisa dijalankan dengan Virtualization.framework di Mac Apple Silicon. Aplikasi terbuka untuk pemeriksaan host. Boot tamu ARM menjadi jalur terpisah.";
        [a runModal];return 71;
    }
    [NSApplication sharedApplication];[NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
    NSWindow *splash=[[NSWindow alloc]initWithContentRect:NSMakeRect(0,0,324,96) styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable backing:NSBackingStoreBuffered defer:NO];
    splash.releasedWhenClosed=NO;splash.title=@"Agentfone Phone";
    NSProgressIndicator *busy=[[NSProgressIndicator alloc]initWithFrame:NSMakeRect(22,35,26,26)];
    busy.style=NSProgressIndicatorStyleSpinning;busy.indeterminate=YES;[busy startAnimation:nil];
    NSTextField *message=[NSTextField labelWithString:@"Memeriksa berkas Android…"];
    message.frame=NSMakeRect(65,38,245,20);[splash.contentView addSubview:busy];[splash.contentView addSubview:message];
    [splash center];[splash makeKeyAndOrderFront:nil];
    [NSNotificationCenter.defaultCenter addObserverForName:NSWindowWillCloseNotification object:splash queue:nil usingBlock:^(NSNotification *n){ (void)n;[NSApp terminate:nil]; }];
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0),^{@autoreleasepool{
        BOOL valid=validMedia();
        dispatch_async(dispatch_get_main_queue(),^{
            [busy stopAnimation:nil];[splash orderOut:nil];
            int rc=valid?bootPhone(NO,selectedProfile()):65;
            if(rc){NSAlert *a=[NSAlert new];a.messageText=@"Agentfone tidak dapat dimulai";
                a.informativeText=rc==6?@"Periksa apakah sesi lain masih aktif.":rc==65?@"Pemeriksaan integritas Android gagal.":rc==9?@"Ruang Mac kurang dari 512 MiB.":rc==71?@"Apple Silicon tidak bisa mem-boot tamu x86_64 dengan Virtualization.framework.":[NSString stringWithFormat:@"Periksa disk dan konfigurasi mesin (kode %d).",rc];[a runModal];[NSApp terminate:nil];}
        });
    }});
    [NSApp run];return 0;
}}
