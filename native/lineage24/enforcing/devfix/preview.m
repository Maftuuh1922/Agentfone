#include <sys/clonefile.h>
#include <sys/file.h>
#include <sys/stat.h>
#import <Cocoa/Cocoa.h>
#import <Virtualization/Virtualization.h>
#include <unistd.h>
#include <fcntl.h>
#include <CommonCrypto/CommonDigest.h>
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
static BOOL validGPS(NSURL *url){return url && matches(url,@"8c367bf60f175c1426f402424228df3f9fcc87519e364a0210fe1fd445c0eed7");}
static NSURL *driveAPK(void){return [NSBundle.mainBundle URLForResource:@"Gawai-GPS-Drive" withExtension:@"apk"];}
static BOOL validDrive(NSURL *url){return url && matches(url,@"afade7a42a27e8108361901aad643630982c804d36a7c8f8708e54870f55e28d");}
static NSURL *monitorAPK(void){
    return [NSBundle.mainBundle URLForResource:@"Gawai-GPS-Monitor" withExtension:@"apk"];
}
static BOOL validMonitor(NSURL *url){return url && matches(url,@"f1199d72fb877ffc96eb3db6d6c88ad9ad6281b63228eef5f7815499c8245b22");}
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


@interface Aim : NSView
@end
@implementation Aim
- (NSInteger)tag {return 701;}
- (NSView *)hitTest:(NSPoint)p {(void)p;return nil;}
- (BOOL)isFlipped {return YES;}
- (void)drawRect:(NSRect)r {
    (void)r;
    NSBezierPath *p=[NSBezierPath bezierPath];
    [p moveToPoint:NSMakePoint(2,2)];
    NSPoint edges[]={{3,19},{7,15},{11,23},{15,21},{11,13},{18,13}};
    for(unsigned i=0;i<6;i++)[p lineToPoint:edges[i]];
    [p closePath]; p.lineJoinStyle=NSLineJoinStyleRound;
    p.lineWidth=3;[NSColor.whiteColor setStroke];[p stroke];
    [NSColor.systemMintColor setFill];[p fill];
    p.lineWidth=1.5;[NSColor.blackColor setStroke];[p stroke];
}
@end

@interface PhoneDisplay : VZVirtualMachineView
@end
@implementation PhoneDisplay
- (BOOL)acceptsFirstMouse:(NSEvent *)event { (void)event;return YES; }
- (void)mouseDown:(NSEvent *)event {
    [self.window makeFirstResponder:self];
    [super mouseDown:event];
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
static const NSInteger widths[]={360,432,540}, memories[]={2048,2560,3072};
static NSInteger indexOfValue(const NSInteger *choices, NSInteger value){
    for(NSInteger i=0;i<3;i++)if(choices[i]==value)return i;
    return 1;
}
static GWProfile selectedProfile(void){
    NSUserDefaults *p=prefs();
    NSInteger width=[p objectForKey:@"DisplayWidth"]?[p integerForKey:@"DisplayWidth"]:([p boolForKey:@"Detail"]?540:432);
    NSInteger memory=[p objectForKey:@"MemoryMiB"]?[p integerForKey:@"MemoryMiB"]:([p boolForKey:@"ExtraRAM"]?3072:2560);
    return (GWProfile){widths[indexOfValue(widths,width)],memories[indexOfValue(memories,memory)],
        ([p boolForKey:@"ExtraCore"] && VZVirtualMachineConfiguration.maximumAllowedCPUCount>=3)?3:2};
}
static NSString *describeProfile(GWProfile p){
    return [NSString stringWithFormat:@"%ld inti   ·   %ld × %ld   ·   %ld MiB",(long)p.cores,(long)p.width,(long)(p.width*16/9),(long)p.memoryMiB];
}

@interface Navigation : NSObject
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
@property(nonatomic,strong) Aim *aim;
@property(nonatomic,strong) Rail *rail;
@property(nonatomic,strong) NSPanel *panel;
@property(nonatomic) NSTimeInterval lastWheel;
@property(nonatomic) BOOL busy;
@property(nonatomic,strong) id device;
@property(nonatomic,strong) NSURL *imageURL;
@property(nonatomic,strong) Tool *package;
@property(nonatomic) BOOL gpsPair;
@end
@implementation Navigation
- (void)tell:(NSString *)title detail:(NSString *)text {
    NSAlert *alert=[NSAlert new];alert.messageText=title;alert.informativeText=text;
    [alert beginSheetModalForWindow:self.display.window completionHandler:nil];
}
- (void)refreshUSB {
    [self syncPower];
    [self refreshPower];
    NSString *hint=self.busy?@"Menyiapkan USB…":self.device?@"Lepas USB APK":@"Kirim APK melalui USB  ⌘O";
    self.package.toolTip=hint;[self.package setAccessibilityLabel:hint];
    self.package.contentTintColor=self.device?NSColor.systemMintColor:NSColor.labelColor;
    self.package.image=[NSImage imageWithSystemSymbolName:self.device?@"eject.fill":@"shippingbox" accessibilityDescription:hint];
}
- (void)finishUSB:(NSString *)failure {
    self.busy=NO;[self refreshUSB];
    if(failure)[self tell:@"USB APK belum siap" detail:failure];
    else if(self.device && self.gpsPair)[self tell:@"Dua APK siap di USB GAWAI" detail:@"Buka Files › ☰ › GAWAI di Android. Pilih GPSTEST.APK lalu MONITOR.APK jika kamu ingin memasangnya. Lepas USB (⏏) setelah selesai. Tidak ada izin yang diberikan otomatis."];
    else if(self.device)[self tell:@"USB terhubung ke mesin virtual" detail:@"Cek Files › GAWAI › INSTALL.APK di Android. Instalasi tetap perlu persetujuanmu. Setelah selesai, lepaskan USB dengan tombol ⏏."];
}
- (void)attachPackage:(NSURL *)source withMonitor:(BOOL)pair {
    if(self.busy || self.device || !source)return;
    self.gpsPair=pair;
    self.busy=YES;[self refreshUSB];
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
- (void)chooseAPK:(id)sender {
    if(self.busy || self.changing || self.manualPause)return;
    if(@available(macOS 15.0,*)){
        if(vm.state!=VZVirtualMachineStateRunning || !vm.usbControllers.count){[self tell:@"USB belum siap" detail:@"Tunggu sampai Android menyala."];return;}
        if(self.device){
            if(sender!=self.package){[self tell:@"USB masih terhubung" detail:@"Selesaikan instalasi, lalu lepaskan USB dari panel samping sebelum memilih APK lain."];return;}
            self.busy=YES;[self refreshUSB];
            [vm.usbControllers.firstObject detachDevice:self.device completionHandler:^(NSError *e){
                if(!e){self.device=nil;removeMedia(self.imageURL);self.imageURL=nil;}
                [self finishUSB:e.localizedDescription];
            }];return;
        }
        if([sender isKindOfClass:NSMenuItem.class] && ((NSMenuItem *)sender).tag==718){
            if(!validGPS(gpsAPK()) || !validMonitor(monitorAPK())){[self tell:@"Paket GPS tidak cocok" detail:@"Periksa kembali build Gawai."];return;}
            [self attachPackage:gpsAPK() withMonitor:YES];return;
        }
        if([sender isKindOfClass:NSMenuItem.class] && ((NSMenuItem *)sender).tag==712){
            if(!validGPS(gpsAPK())){[self tell:@"APK GPS tidak cocok" detail:@"Periksa kembali build Gawai."];return;}
            [self attachPackage:gpsAPK() withMonitor:NO];return;
        }
        if([sender isKindOfClass:NSMenuItem.class] && ((NSMenuItem *)sender).tag==714){
            if(!validMonitor(monitorAPK())){[self tell:@"APK Monitor tidak cocok" detail:@"Periksa kembali build Gawai."];return;}
            [self attachPackage:monitorAPK() withMonitor:NO];return;
        }
        if([sender isKindOfClass:NSMenuItem.class] && ((NSMenuItem *)sender).tag==726){
            if(!validDrive(driveAPK())){[self tell:@"APK GPS Drive tidak cocok" detail:@"Periksa kembali build Gawai."];return;}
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
- (void)pointAt:(NSPoint)point {
    NSPoint p=[self.display.superview convertPoint:point fromView:nil];
    BOOL show=!self.manualPause && !self.changing && NSPointInRect(p,self.display.frame) && ![NSUserDefaults.standardUserDefaults boolForKey:@"HidePointer"];
    self.aim.hidden=!show;
    if(show)[self.aim setFrameOrigin:NSMakePoint(round(p.x)-2,round(p.y)-23)];
}
- (void)refreshPointer {
    NSWindow *w=self.display.window;
    if(!w.keyWindow || w.miniaturized || w.attachedSheet){self.aim.hidden=YES;return;}
    [self pointAt:w.mouseLocationOutsideOfEventStream];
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
    [self tell:@"Simulasi GPS di Android" detail:@"Kirim APK, lalu buka Files › ☰ › GAWAI. Instal hanya jika kamu setuju. Lepas USB sebelum mengirim paket lain.\n\nTanpa layar terbagi: kirim GPS Drive (INSTALL.APK). Pilih Gawai GPS Drive di Opsi developer › Aplikasi lokasi tiruan. Aktifkan Lokasi. Tekan Mulai dan izinkan notifikasi jika setuju. Tekan Mulai lagi, buka Monitor, lalu Pantau GPS. Hentikan lewat notifikasi. Batas 120 detik.\n\nAlternatif: Test + Monitor (GPSTEST.APK dan MONITOR.APK) perlu layar terbagi. Pilih GPS Test sebagai pengirim, bukan Monitor.\n\nHanya di perangkat uji. Periksa status lokasi tiruan setelah pengujian."];
}
- (void)location:(id)sender {
    (void)sender;
    NSView *anchor=self.rail.hidden?self.display:[self.rail viewWithTag:717];
    NSPoint origin=self.rail.hidden?NSMakePoint(12,NSHeight(anchor.bounds)-12):NSMakePoint(0,NSHeight(anchor.bounds));
    [self.locationMenu popUpMenuPositioningItem:nil atLocation:origin inView:anchor];
    [self refreshPointer];
}
- (void)installPointer {
    NSWindow *w=self.display.window;
    self.aim=[[Aim alloc]initWithFrame:NSMakeRect(0,0,20,25)];
    self.aim.hidden=YES;self.aim.wantsLayer=YES;
    [self.display.superview addSubview:self.aim];
    NSEventMask mask=NSEventMaskMouseMoved|NSEventMaskLeftMouseDown|NSEventMaskLeftMouseDragged|NSEventMaskLeftMouseUp|NSEventMaskMouseExited|NSEventMaskMouseEntered|NSEventMaskRightMouseDown|NSEventMaskRightMouseUp|NSEventMaskRightMouseDragged|NSEventMaskScrollWheel;
    [NSEvent addLocalMonitorForEventsMatchingMask:mask handler:^NSEvent *(NSEvent *e){
        if(e.window==w && w.keyWindow)[self pointAt:e.locationInWindow];else self.aim.hidden=YES;
        if(e.window==w && w.keyWindow && !w.attachedSheet && e.type==NSEventTypeRightMouseDown){
            self.handlingBack=NSPointInRect([self.display convertPoint:e.locationInWindow fromView:nil],self.display.bounds);
            if(self.handlingBack){[self back:nil];return nil;}
        }
        if(self.handlingBack && e.window==w && (e.type==NSEventTypeRightMouseUp || e.type==NSEventTypeRightMouseDragged)){
            if(e.type==NSEventTypeRightMouseUp)self.handlingBack=NO;
            return nil;
        }
        if(e.window==w && w.keyWindow && e.type==NSEventTypeScrollWheel && ![prefs() boolForKey:@"WheelVolume"] && NSPointInRect([self.display convertPoint:e.locationInWindow fromView:nil],self.display.bounds)){
            if(e.momentumPhase==NSEventPhaseNone && fabs(e.scrollingDeltaY)>.1 && e.timestamp-self.lastWheel>.15){
                self.lastWheel=e.timestamp;
                NSButton *b=[NSButton new];b.tag=e.scrollingDeltaY>0?126:125;b.identifier=e.scrollingDeltaY>0?@"\uF700":@"\uF701";[self send:b];
            }
            return nil;
        }
        return e;
    }];
    [NSNotificationCenter.defaultCenter addObserverForName:NSWindowDidResignKeyNotification object:w queue:nil usingBlock:^(NSNotification *n){(void)n;self.handlingBack=NO;self.aim.hidden=YES;}];
}
// Key chords stay inside VZ. Do not post Command-Tab or Command-H to the Mac.
- (void)emit:(unsigned short)key text:(NSString *)chars meta:(BOOL)meta {
    VZVirtualMachineView *view=self.display;
    NSWindow *window=view.window;
    if(!window || window.attachedSheet || self.changing || self.manualPause || vm.state!=VZVirtualMachineStateRunning)return;
    [window makeFirstResponder:view];
    NSEventModifierFlags flags=meta?(NSEventModifierFlagCommand|0x08):0;
    NSEvent *(^event)(NSEventType,unsigned short,NSEventModifierFlags,NSString *)=
        ^NSEvent *(NSEventType type,unsigned short code,NSEventModifierFlags mask,NSString *value){
            return [NSEvent keyEventWithType:type location:NSZeroPoint modifierFlags:mask
                timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:window.windowNumber
                context:nil characters:value charactersIgnoringModifiers:value isARepeat:NO keyCode:code];
        };
    if(meta)[view flagsChanged:event(NSEventTypeFlagsChanged,55,flags,@"")];
    [view keyDown:event(NSEventTypeKeyDown,key,flags,chars)];
    [view keyUp:event(NSEventTypeKeyUp,key,flags,chars)];
    if(meta)[view flagsChanged:event(NSEventTypeFlagsChanged,55,0,@"")];
}
- (void)send:(NSButton *)button {[self emit:(unsigned short)button.tag text:button.identifier meta:NO];}
- (void)home:(id)sender {(void)sender;[self emit:4 text:@"h" meta:YES];}
- (void)recent:(id)sender {(void)sender;[self emit:48 text:@"\t" meta:YES];}
- (void)androidSettings:(id)sender {(void)sender;[self emit:34 text:@"i" meta:YES];}
- (void)notifications:(id)sender {(void)sender;[self emit:45 text:@"n" meta:YES];}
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
    self.display.window.title=paused?@"Gawai  ·  Dijeda":@"Gawai  ·  Phone";
    if(paused || self.changing)self.aim.hidden=YES;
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
    BOOL covered=!self.manualPause && !window.miniaturized && !(window.occlusionState & NSWindowOcclusionStateVisible)
        && [prefs() boolForKey:@"PauseCovered"] && !self.busy;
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
    BOOL pause=self.manualPause || self.coveredReady || (window.miniaturized && ![prefs() boolForKey:@"KeepRunning"]);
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
        if(!pause){[window makeFirstResponder:self.display];[self refreshPointer];}
        [self syncPower];
    };
    if(pause)[vm pauseWithCompletionHandler:done];else [vm resumeWithCompletionHandler:done];
}
- (void)refreshProfile {
    GWProfile next=selectedProfile();
    NSView *root=self.panel.contentView;
    NSSegmentedControl *cores=[root viewWithTag:703], *display=[root viewWithTag:704], *memory=[root viewWithTag:710];
    cores.selectedSegment=next.cores-2;
    display.selectedSegment=indexOfValue(widths,next.width);
    memory.selectedSegment=indexOfValue(memories,next.memoryMiB);
    NSTextField *summary=[root viewWithTag:716];
    summary.stringValue=[@"Saat dibuka lagi:  " stringByAppendingString:describeProfile(next)];
    summary.textColor=next.width==360 || next.memoryMiB==2048?NSColor.systemOrangeColor:NSColor.secondaryLabelColor;
}
- (void)restoreProfile:(id)sender {
    (void)sender;
    for(NSString *key in @[@"DisplayWidth",@"MemoryMiB",@"ExtraRAM",@"Detail",@"ExtraCore"])[prefs() removeObjectForKey:key];
    [self refreshProfile];
}
- (void)option:(NSControl *)control {
    if([control isKindOfClass:NSSegmentedControl.class]){
        NSInteger i=((NSSegmentedControl *)control).selectedSegment;
        if(i<0 || i>2)return;
        if(control.tag==703)[prefs() setBool:i==1 forKey:@"ExtraCore"];
        else if(control.tag==704)[prefs() setInteger:widths[i] forKey:@"DisplayWidth"];
        else if(control.tag==710)[prefs() setInteger:memories[i] forKey:@"MemoryMiB"];
        [self refreshProfile];
    }else{
        BOOL on=((NSButton *)control).state==NSControlStateValueOn;
        if(control.tag==705||control.tag==706)on=!on;
        [prefs() setBool:on forKey:control.identifier];
        [self refreshPointer];
        self.display.capturesSystemKeys=[prefs() boolForKey:@"CaptureKeys"];
        [self syncPower];
    }
}
- (void)settings:(id)sender {
    (void)sender;
    if(self.panel){[self.panel makeKeyAndOrderFront:nil];return;}
    NSPanel *p=[[NSPanel alloc]initWithContentRect:NSMakeRect(0,0,460,518) styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable backing:NSBackingStoreBuffered defer:NO];
    self.panel=p;p.releasedWhenClosed=NO;p.title=@"Pengaturan Gawai";p.hidesOnDeactivate=NO;
    p.appearance=[NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
    NSView *root=p.contentView;
    void (^text)(NSString *,CGFloat,CGFloat,CGFloat)=^(NSString *s,CGFloat x,CGFloat y,CGFloat size){
        NSTextField *l=[NSTextField labelWithString:s];
        l.font=[NSFont systemFontOfSize:size weight:size>=15?NSFontWeightSemibold:NSFontWeightRegular];
        l.textColor=size>=15?NSColor.systemMintColor:size<13?NSColor.secondaryLabelColor:NSColor.labelColor;
        [l sizeToFit];[l setFrameOrigin:NSMakePoint(x,y)];[root addSubview:l];
    };
    text(@"Performa",22,474,16);
    NSButton *reset=[NSButton buttonWithTitle:@"Pulihkan standar" target:self action:@selector(restoreProfile:)];
    reset.tag=715;reset.frame=NSMakeRect(294,469,145,31);[root addSubview:reset];
    text([@"Aktif:  " stringByAppendingString:describeProfile(self.activeProfile)],22,448,12);
    NSArray *keys=@[@"ExtraCore",@"DisplayWidth",@"MemoryMiB"];
    NSArray *titles=@[@"Prosesor",@"Layar",@"Memori"];
    NSArray *choices=@[@[@"2 inti",@"3 inti"],@[@"360 × 640",@"432 × 768",@"540 × 960"],@[@"2 GiB",@"2,5 GiB",@"3 GiB"]];
    for(NSInteger i=0;i<3;i++){
        CGFloat y=404-i*38;text(titles[i],22,y+6,13);
        NSSegmentedControl *s=[NSSegmentedControl segmentedControlWithLabels:choices[i] trackingMode:NSSegmentSwitchTrackingSelectOne target:self action:@selector(option:)];
        s.frame=NSMakeRect(112,y,326,29);s.identifier=keys[i];s.tag=i==2?710:703+i;
        if(i==0)[s setEnabled:(VZVirtualMachineConfiguration.maximumAllowedCPUCount>=3) forSegment:1];
        [s setAccessibilityLabel:titles[i]];[root addSubview:s];
    }
    NSTextField *summary=[NSTextField labelWithString:@""];
    summary.tag=716;summary.frame=NSMakeRect(22,299,413,20);summary.font=[NSFont systemFontOfSize:13];
    [root addSubview:summary];[self refreshProfile];
    text(@"Eksperimental: 360 × 640 dan 2 GiB. Aplikasi bisa lebih sering dimuat ulang.",22,276,11);
    NSBox *division=[NSBox new];division.boxType=NSBoxSeparator;division.frame=NSMakeRect(22,260,414,1);[root addSubview:division];
    text(@"Lanjutan",22,229,16);
    NSArray *names=@[@"Tampilkan kursor kontras di layar Android",@"Jeda mesin saat jendela diminimalkan",@"Kirim tombol sistem ke Android",@"Gunakan roda mouse untuk volume"];
    keys=@[@"HidePointer",@"KeepRunning",@"CaptureKeys",@"WheelVolume"];
    for(NSInteger i=0;i<4;i++){
        NSButton *b=[NSButton checkboxWithTitle:names[i] target:self action:@selector(option:)];
        b.tag=i+705;b.identifier=keys[i];b.state=([prefs() boolForKey:keys[i]]!=(i<2))?NSControlStateValueOn:NSControlStateValueOff;
        b.frame=NSMakeRect(22,194-i*28,365,24);[root addSubview:b];
    }
    NSButton *eco=[NSButton checkboxWithTitle:@"Jeda jika tertutup penuh selama 15 detik" target:self action:@selector(option:)];
    eco.identifier=@"PauseCovered";eco.tag=713;eco.frame=NSMakeRect(22,82,365,24);
    eco.state=[prefs() boolForKey:eco.identifier]?NSControlStateValueOn:NSControlStateValueOff;
    eco.toolTip=@"Jeda juga menghentikan tes Android. Mesin lanjut saat jendela terlihat kembali.";
    [root addSubview:eco];
    text(@"Layar tidur? Tekan ☀. Durasi: Settings › Display › Screen timeout.",22,56,12);
    text(@"⌘1 Beranda   ·   ⌘2 Terbaru   ·   ⌘P Jeda   ·   ⌘B Navigasi",22,38,12);
    text(@"LineageOS 24   ·   Softpipe (CPU)   ·   Offline",22,12,12);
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
    [self refreshPointer];
}
- (void)layoutPhone {
    NSView *root=self.display.superview;
    CGFloat gap=self.rail.hidden?0:56, w=NSWidth(root.bounds)-gap,h=NSHeight(root.bounds);
    CGFloat scale=MIN(w/9,h/16);
    self.display.frame=NSMakeRect((w-9*scale)/2,(h-16*scale)/2,9*scale,16*scale);
    self.resume.frame=NSMakeRect(round(NSMidX(self.display.frame))-101,round(NSMidY(self.display.frame))-21,202,42);
    self.rail.frame=NSMakeRect(w,0,56,h);[self refreshPointer];
    self.display.window.contentMinSize=NSMakeSize(243+gap,432);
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
- (void)install:(VZVirtualMachineView *)display {
    self.activeProfile=selectedProfile();
    self.display=display;[self installPointer];
    NSWindow *window=display.window;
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
    NSArray *labels=@[@"Kembali · Esc, klik kanan, atau ⌘[",@"Beranda  ⌘1",@"Aplikasi terbaru  ⌘2",@"Bangunkan layar · Spasi",@"Jeda Android  ⌘P",@"Setelan Android, notifikasi dan tombol lain"];
    NSArray *symbols=@[@"chevron.backward",@"house",@"square.on.square",@"sun.max",@"pause.fill",@"ellipsis.circle"];
    const int tags[]={53,721,722,49,723,724};
    SEL actions[]={@selector(send:),@selector(home:),@selector(recent:),@selector(send:),@selector(togglePause:),@selector(tools:)};
    for(NSUInteger i=0;i<labels.count;i++){
        Tool *b=icon(symbols[i],labels[i],self,actions[i]);b.tag=tags[i];
        if(i==0)b.identifier=@"\033";
        if(i==1)b.contentTintColor=NSColor.systemMintColor;
        if(i==3)b.identifier=@" ";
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
    [NSNotificationCenter.defaultCenter addObserverForName:NSApplicationWillTerminateNotification object:nil queue:nil usingBlock:^(NSNotification *n){(void)n;removeMedia(self.imageURL);}];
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
}
@end

static NSURL *asset(NSString *name) {
    NSString *root=[NSHomeDirectory() stringByAppendingPathComponent:@"Library/Application Support/Gawai/native/lineage24"];
    return [NSURL fileURLWithPath:[root stringByAppendingPathComponent:name]];
}
static BOOL validMedia(void){
    NSURL *folder=asset(@"preview5");
    NSURL *rd=[folder URLByAppendingPathComponent:@"phone-init-v1.img"];
    NSURL *media=[folder URLByAppendingPathComponent:@"phone-vz-v2.iso"];
    NSURL *gfx=[folder URLByAppendingPathComponent:@"driver.img"]; if(!matches(gfx,@"fa0c5aa6d9d1eeb4a53a4e8b6eb256cc4415e095658d2b6a97a7ff6c4c962985"))return NO;
    if(!matches(asset(@"kernel"),@"4a34545b753ed120acbcbedf3004aa8939512856cc3c1f1f0cf52de01f1aea1b") || !matches(rd,@"8371955fa2e7e780d94348a85fb173c73d3d7cbab079b835997312f3348eb98d") || !verifyPhoneISO(media)) return NO;
    return YES;
}
static int bootPhone(BOOL check,GWProfile profile){
    if(profile.width!=widths[indexOfValue(widths,profile.width)] ||
       profile.memoryMiB!=memories[indexOfValue(memories,profile.memoryMiB)] ||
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
    }
    NSURL *rd=[folder URLByAppendingPathComponent:@"phone-init-v1.img"];
    NSURL *media=[folder URLByAppendingPathComponent:@"phone-vz-v2.iso"];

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
    if(@available(macOS 15.0,*))c.usbControllers=@[[[VZXHCIControllerConfiguration alloc]init]];
    c.entropyDevices=@[[[VZVirtioEntropyDeviceConfiguration alloc] init]];
    VZVirtioConsoleDeviceSerialPortConfiguration *port=[[VZVirtioConsoleDeviceSerialPortConfiguration alloc] init];
    port.attachment=[[VZFileHandleSerialPortAttachment alloc] initWithFileHandleForReading:nil fileHandleForWriting:NSFileHandle.fileHandleWithStandardOutput];
    c.serialPorts=@[port];
    NSError *err=nil;
    VZDiskImageStorageDeviceAttachment *disk=[[VZDiskImageStorageDeviceAttachment alloc] initWithURL:media readOnly:YES error:&err];
    if(!disk.readOnly){NSLog(@"%@",err);return 1;}
    NSURL *gfx=[folder URLByAppendingPathComponent:@"driver.img"];
    VZDiskImageStorageDeviceAttachment *data=[[VZDiskImageStorageDeviceAttachment alloc] initWithURL:dataURL readOnly:check error:&err]; if(!data)return 8; VZDiskImageStorageDeviceAttachment *driver=[[VZDiskImageStorageDeviceAttachment alloc] initWithURL:gfx readOnly:YES error:&err];if(!driver.readOnly)return 10; c.storageDevices=@[[[VZVirtioBlockDeviceConfiguration alloc] initWithAttachment:disk],[[VZVirtioBlockDeviceConfiguration alloc] initWithAttachment:driver],[[VZVirtioBlockDeviceConfiguration alloc] initWithAttachment:data]];
    VZVirtioGraphicsDeviceConfiguration *gpu=[[VZVirtioGraphicsDeviceConfiguration alloc]init];
    VZVirtioGraphicsScanoutConfiguration *screen=profile.width==540?
        [[VZVirtioGraphicsScanoutConfiguration alloc]initWithWidthInPixels:540 heightInPixels:960]:
        profile.width==360?[[VZVirtioGraphicsScanoutConfiguration alloc]initWithWidthInPixels:360 heightInPixels:640]:
        [[VZVirtioGraphicsScanoutConfiguration alloc]initWithWidthInPixels:432 heightInPixels:768];
    if(screen.widthInPixels!=profile.width || screen.heightInPixels!=profile.width*16/9 ||
       c.CPUCount!=(NSUInteger)profile.cores || c.memorySize!=((uint64_t)profile.memoryMiB<<20))return 66;
    gpu.scanouts=@[screen];
    c.graphicsDevices=@[gpu]; c.keyboards=@[[[VZUSBKeyboardConfiguration alloc]init]]; c.pointingDevices=@[[[VZUSBScreenCoordinatePointingDeviceConfiguration alloc] init]];
    if(c.networkDevices.count||c.directorySharingDevices.count||c.storageDevices.count!=3||![c validateWithError:&err]){NSLog(@"%@",err);return 2;}
    fprintf(stderr,"validated: ISO ro, 0 NIC, 0 shares, phone-v1\n");
    fprintf(stderr,"profile %lux%lu, CPU=%lu, memory=%llu MiB\n",(unsigned long)screen.widthInPixels,(unsigned long)screen.heightInPixels,(unsigned long)c.CPUCount,(unsigned long long)c.memorySize>>20);
    if(check)return 0;
    vm=[[VZVirtualMachine alloc]initWithConfiguration:c];
    [NSApplication sharedApplication]; [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
    static NSWindow *window;
    CGFloat h=MIN(640,floor((NSScreen.mainScreen.visibleFrame.size.height-56)/16)*16);
    NSRect r=NSMakeRect(0,0,h*9/16+([prefs() boolForKey:@"Compact"]?0:56),h);
    window=[[NSWindow alloc]initWithContentRect:r styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskMiniaturizable|NSWindowStyleMaskResizable backing:NSBackingStoreBuffered defer:NO];
    window.title=@"Gawai  ·  Phone";
    window.backgroundColor=[NSColor colorWithSRGBRed:.075 green:.09 blue:.12 alpha:1];
    window.appearance=[NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
    VZVirtualMachineView *view=[[PhoneDisplay alloc]initWithFrame:NSMakeRect(0,0,h*9/16,h)];
    view.virtualMachine=vm;[window.contentView addSubview:view];
    window.acceptsMouseMovedEvents=YES;
    if(@available(macOS 14.0,*))view.automaticallyReconfiguresDisplay=NO;
    static Navigation *nav;nav=[Navigation new];[nav install:view];


    window.releasedWhenClosed=NO;
    [window center];[window makeKeyAndOrderFront:nil];[window makeFirstResponder:view];
    NSMenu *bar=[NSMenu new];NSMenuItem *item=[NSMenuItem new];[bar addItem:item];
    NSMenu *menu=[NSMenu new];[menu addItemWithTitle:@"Keluar dari Gawai" action:@selector(terminate:) keyEquivalent:@"q"];
    [menu insertItemWithTitle:@"Tampilkan / sembunyikan navigasi" action:@selector(toggleRail:) keyEquivalent:@"b" atIndex:0].target=nav;
    [menu insertItemWithTitle:@"Pengaturan…" action:@selector(settings:) keyEquivalent:@"," atIndex:0].target=nav;
    [menu insertItemWithTitle:@"Kirim APK…" action:@selector(chooseAPK:) keyEquivalent:@"o" atIndex:2].target=nav;
    NSMenuItem *gps=[menu insertItemWithTitle:@"Kirim Gawai GPS Test" action:@selector(chooseAPK:) keyEquivalent:@"" atIndex:3];gps.target=nav;gps.tag=712;
    NSMenuItem *monitor=[menu insertItemWithTitle:@"Kirim Gawai GPS Monitor" action:@selector(chooseAPK:) keyEquivalent:@"" atIndex:4];monitor.target=nav;monitor.tag=714;
    [menu insertItemWithTitle:@"Uji GPS…" action:@selector(location:) keyEquivalent:@"l" atIndex:2].target=nav;
    [menu insertItemWithTitle:@"Kembali di Android" action:@selector(back:) keyEquivalent:@"[" atIndex:2].target=nav;
    NSMenuItem *both=[menu insertItemWithTitle:@"Kirim kedua APK GPS" action:@selector(chooseAPK:) keyEquivalent:@"" atIndex:5];both.target=nav;both.tag=718;
    [menu insertItem:NSMenuItem.separatorItem atIndex:8];
    item.submenu=menu;
    NSMenuItem *phone=[NSMenuItem new];[bar addItem:phone];
    NSMenu *controls=[[NSMenu alloc]initWithTitle:@"Android"];
    [controls addItemWithTitle:@"Beranda" action:@selector(home:) keyEquivalent:@"1"].target=nav;
    [controls addItemWithTitle:@"Aplikasi terbaru" action:@selector(recent:) keyEquivalent:@"2"].target=nav;
    [controls addItemWithTitle:@"Jeda / lanjutkan" action:@selector(togglePause:) keyEquivalent:@"p"].target=nav;
    [controls addItem:NSMenuItem.separatorItem];
    [controls addItemWithTitle:@"Kontrol lainnya" action:nil keyEquivalent:@""].submenu=nav.toolsMenu;
    phone.submenu=controls; NSApp.mainMenu=bar;
    [NSNotificationCenter.defaultCenter addObserverForName:NSWindowWillCloseNotification object:window queue:nil usingBlock:^(NSNotification *n){ (void)n; [NSApp terminate:nil]; }];
    [vm startWithCompletionHandler:^(NSError *e){if(e){NSLog(@"%@",e);exit(3);}[nav syncPower];fprintf(stderr,"started window=%ld\n",(long)window.windowNumber);}];
    return 0;
}

int main(int argc,char **argv){@autoreleasepool {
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
        for(NSInteger i=0;i<3;i++)for(NSInteger j=0;j<3;j++)for(NSInteger k=2;k<=3;k++){@autoreleasepool{
            if((NSUInteger)k>VZVirtualMachineConfiguration.maximumAllowedCPUCount)continue;
            int status=bootPhone(YES,(GWProfile){widths[i],memories[j],k});
            if(status)return status;
            count++;
        }}
        printf("Validated %u VZ profiles with read-only seed; no guest started.\n",count);
        return count?0:64;
    }
    if(argc>1)return 64;
    [NSApplication sharedApplication];[NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
    NSWindow *splash=[[NSWindow alloc]initWithContentRect:NSMakeRect(0,0,324,96) styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable backing:NSBackingStoreBuffered defer:NO];
    splash.releasedWhenClosed=NO;splash.title=@"Gawai Phone";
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
            if(rc){NSAlert *a=[NSAlert new];a.messageText=@"Gawai tidak dapat dimulai";
                a.informativeText=rc==6?@"Periksa apakah sesi lain masih aktif.":rc==65?@"Pemeriksaan integritas Android gagal.":[NSString stringWithFormat:@"Periksa disk dan konfigurasi mesin (kode %d).",rc];[a runModal];[NSApp terminate:nil];}
        });
    }});
    [NSApp run];return 0;
}}
