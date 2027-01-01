#include <sys/clonefile.h>
#include <errno.h>
#include <fcntl.h>
#include <unistd.h>
static int cloneFailure;
static int testClone(const char *from,const char *to,int flags){
    if(cloneFailure){
        if(cloneFailure==ENOSPC){
            int partial=open(to,O_WRONLY|O_CREAT|O_EXCL,0600);
            if(partial>=0)close(partial);
        }
        errno=cloneFailure;return -1;
    }
    return clonefile(from,to,flags);
}
#include <sys/stat.h>
static int syncFailure, modeFailure;
static inline int testSync(int fd){return syncFailure ? -1 : fsync(fd);}
static int testMode(const char *path,mode_t mode){return modeFailure ? -1 : chmod(path,mode);}
#define chmod testMode
#define fsync testSync
#define clonefile testClone
#import <Cocoa/Cocoa.h>
// Never use the installed media tree or present a real confirmation in this unit test.
static NSString *fixtureHome;
static int confirmations;
@interface DiskAlert : NSAlert
@end
@implementation DiskAlert
- (NSModalResponse)runModal { confirmations++; return NSAlertFirstButtonReturn; }
@end
static NSURL *failPublish, *failRollback, *rescue;
static int testRename(const char *from,const char *to){
    if(failPublish && !strcmp(to,failPublish.fileSystemRepresentation)){
        failPublish=nil;
        errno=EIO;return -1;
    }
    if(!failPublish && failRollback && !strcmp(to,failRollback.fileSystemRepresentation)){
        rescue=[NSURL fileURLWithPath:@(from)];
        failRollback=nil;
        errno=EIO;return -1;
    }
    return rename(from,to);
}
#define rename testRename
#define NSAlert DiskAlert
#define NSHomeDirectory() fixtureHome
#define main gw_main
#import "preview.m"
#undef main
#undef rename
#undef NSAlert
#undef NSHomeDirectory
#undef clonefile
#undef fsync
#undef chmod
// AppKit event sink and synchronous state machine for host-only regression tests.
@interface TraceDisplay : PhoneDisplay
@property(nonatomic,strong) NSMutableArray *trace;
@end
@implementation TraceDisplay
- (void)flagsChanged:(NSEvent *)event {
    if(event.modifierFlags & NSEventModifierFlagCommand)[self.trace addObject:@"meta+"];
    else if(event.modifierFlags & NSEventModifierFlagOption)[self.trace addObject:@"alt+"];
    else if(event.keyCode==58)[self.trace addObject:@"alt-"];
    else [self.trace addObject:@"meta-"];
}
- (void)keyDown:(NSEvent *)event {[self.trace addObject:@(event.keyCode)];}
- (void)keyUp:(NSEvent *)event {[self.trace addObject:@(-(int)event.keyCode)];}
@end
@interface PowerProbe : NSObject
@property(nonatomic) BOOL sleeping;
@end
@implementation PowerProbe
- (BOOL)canPause{return !self.sleeping;}
- (BOOL)canResume{return self.sleeping;}
- (VZVirtualMachineState)state{return self.sleeping?VZVirtualMachineStatePaused:VZVirtualMachineStateRunning;}
- (void)pauseWithCompletionHandler:(void(^)(NSError *))block{self.sleeping=YES;block(nil);}
- (void)resumeWithCompletionHandler:(void(^)(NSError *))block{self.sleeping=NO;block(nil);}
@end
@interface DiskProbe : Navigation
@property(nonatomic) BOOL failSafety;
@property(nonatomic,copy) NSString *message, *detail;
@end
@implementation DiskProbe
- (void)tell:(NSString *)title detail:(NSString *)detail {self.detail=detail;self.message=title;}
- (BOOL)copyDisk:(NSURL *)source to:(NSURL *)dest replace:(BOOL)replace {
    if(self.failSafety && [dest.lastPathComponent hasPrefix:@"data-before-"])return NO;
    return [super copyDisk:source to:dest replace:replace];
}
@end
@interface DiskState : NSObject
@property(nonatomic) VZVirtualMachineState state;
@end
@implementation DiskState
@end
static void diskTests(void){
    NSFileManager *fm=NSFileManager.defaultManager;
    NSURL *dir=[NSURL fileURLWithPath:[NSTemporaryDirectory() stringByAppendingPathComponent:NSUUID.UUID.UUIDString]];
    NSCAssert([fm createDirectoryAtURL:dir withIntermediateDirectories:NO attributes:nil error:nil],@"scratch directory");
    NSURL *source=[dir URLByAppendingPathComponent:@"source.img"];
    NSURL *dest=[dir URLByAppendingPathComponent:@"old.img"];
    NSData *old=[@"old bytes" dataUsingEncoding:NSUTF8StringEncoding];
    NSData *fresh=[@"new bytes" dataUsingEncoding:NSUTF8StringEncoding];
    NSCAssert([old writeToURL:dest atomically:NO] && [fresh writeToURL:source atomically:NO],@"fixtures");
    Navigation *nav=[Navigation new];
    cloneFailure=ENOSPC;
    NSCAssert(![nav copyDisk:source to:dest replace:YES],@"clone failure reported success");
    NSCAssert([[NSData dataWithContentsOfURL:dest] isEqual:old],@"clone failure discarded the old destination");
    cloneFailure=ENOTSUP;
    syncFailure=YES;
    NSCAssert(![nav copyDisk:source to:dest replace:YES],@"ignored fsync failure");
    syncFailure=NO;
    modeFailure=YES;
    NSCAssert(![nav copyDisk:source to:dest replace:YES],@"ignored chmod failure");
    modeFailure=NO;
    NSCAssert(![nav copyDisk:source to:dest replace:NO],@"overwrote exclusive destination");
    NSCAssert([[NSData dataWithContentsOfURL:dest] isEqual:old],@"old bytes changed");
    NSCAssert([nav copyDisk:source to:dest replace:YES],@"unsupported clone needs fallback");
    struct stat st;
    NSCAssert(!stat(dest.fileSystemRepresentation,&st) && (st.st_mode&0777)==0600 &&
              [[NSData dataWithContentsOfURL:dest] isEqual:fresh],@"wrong fallback bytes or mode");
    NSCAssert([fm contentsOfDirectoryAtPath:dir.path error:nil].count==2,@"temporary files leaked");
    cloneFailure=0;
    fixtureHome=dir.path;
    NSCAssert([sessionDir().path hasPrefix:[dir.path stringByAppendingString:@"/"]],@"not isolated");
    NSCAssert([fm createDirectoryAtURL:sessionDir() withIntermediateDirectories:YES attributes:nil error:nil],@"lab");
    NSURL *backup=[sessionDir() URLByAppendingPathComponent:@"data-backup.img"];
    NSURL *seed=[asset(@"preview5") URLByAppendingPathComponent:@"seed.img"];
    NSCAssert([seed.URLByResolvingSymlinksInPath.path hasPrefix:
              [dir.URLByResolvingSymlinksInPath.path stringByAppendingString:@"/"]],@"seed outside fixture");
    NSCAssert([fresh writeToURL:sessionDisk() atomically:NO] && [old writeToURL:backup atomically:NO] &&
              [old writeToURL:seed atomically:NO],@"lab files");
    DiskProbe *probe=[DiskProbe new];DiskState *state=[DiskState new];vm=(id)state;
    for(NSNumber *value in @[@(VZVirtualMachineStatePaused),@(VZVirtualMachineStateRunning),@(VZVirtualMachineStateStarting)]){
        state.state=value.integerValue;
        [probe backupData:nil];[probe restoreData:nil];[probe resetData:nil];
        NSCAssert(!confirmations && [[NSData dataWithContentsOfURL:backup] isEqual:old] &&
                  [[NSData dataWithContentsOfURL:sessionDisk()] isEqual:fresh],@"non-stopped access");
    }
    state.state=VZVirtualMachineStateStopped;
    probe.failSafety=YES;
    [probe restoreData:nil];
    NSCAssert([[NSData dataWithContentsOfURL:sessionDisk()] isEqual:fresh] &&
              [probe.message isEqual:@"Salinan pengaman gagal"],@"restore ignored failed safety copy");
    probe.message=nil;
    [probe resetData:nil];
    NSCAssert([[NSData dataWithContentsOfURL:sessionDisk()] isEqual:fresh] &&
              [probe.message isEqual:@"Salinan pengaman gagal"],@"reset ignored failed safety copy");
    probe.failSafety=NO;
    [probe restoreData:nil];
    NSCAssert([[NSData dataWithContentsOfURL:sessionDisk()] isEqual:old] &&
              [[NSData dataWithContentsOfURL:[sessionDir() URLByAppendingPathComponent:@"data-before-restore.img"]] isEqual:fresh],@"restore");
    NSCAssert([fresh writeToURL:sessionDisk() atomically:NO],@"reset fixture");
    [probe resetData:nil];
    NSCAssert([[NSData dataWithContentsOfURL:sessionDisk()] isEqual:old] &&
              [[NSData dataWithContentsOfURL:[sessionDir() URLByAppendingPathComponent:@"data-before-reset.img"]] isEqual:fresh],@"reset");
    NSURL *prev=[sessionDir() URLByAppendingPathComponent:@"data-backup.prev.img"];
    NSData *prior=[@"prior generation" dataUsingEncoding:NSUTF8StringEncoding];
    NSCAssert([prior writeToURL:prev atomically:NO] && [fresh writeToURL:sessionDisk() atomically:NO],@"rotation fixture");
    cloneFailure=ENOSPC;
    [probe backupData:nil];
    NSCAssert([[NSData dataWithContentsOfURL:backup] isEqual:old] &&
              [[NSData dataWithContentsOfURL:prev] isEqual:prior],@"early rotation");
    cloneFailure=0;
    failPublish=backup;
    [probe backupData:nil];
    NSCAssert(!failPublish && [probe.message isEqual:@"Cadangan gagal"] &&
              [[NSData dataWithContentsOfURL:backup] isEqual:old] &&
              [[NSData dataWithContentsOfURL:prev] isEqual:prior],@"late publish lost a generation");
    failPublish=backup;failRollback=prev;
    [probe backupData:nil];
    NSCAssert(rescue && [probe.detail containsString:rescue.path] &&
              [[NSData dataWithContentsOfURL:rescue] isEqual:prior] &&
              [[NSData dataWithContentsOfURL:backup] isEqual:old],@"missing rollback rescue");
    NSCAssert(!rename(rescue.fileSystemRepresentation,prev.fileSystemRepresentation),@"restore fixture");
    [probe backupData:nil];
    NSCAssert([[NSData dataWithContentsOfURL:backup] isEqual:fresh] &&
              [[NSData dataWithContentsOfURL:prev] isEqual:old],@"missing previous backup");
    NSCAssert([prior writeToURL:backup atomically:NO] && [prior writeToURL:seed atomically:NO],@"wrong size fixture");
    [probe restoreData:nil];[probe resetData:nil];
    NSCAssert([[NSData dataWithContentsOfURL:sessionDisk()] isEqual:fresh],@"replaced session with wrong size");
    vm=nil; // Keep the isolated path for the remaining settings tests.
    NSCAssert([fm removeItemAtURL:dir error:nil],@"scratch cleanup");
    puts("Disk replacement checks OK");
}
int main(void){@autoreleasepool{
    [NSApplication sharedApplication];
    diskTests();
    for(NSString *key in @[@"PauseCovered",@"DisplayWidth",@"MemoryMiB",@"Detail",@"ExtraRAM",@"HidePointer",@"ExtraCore",@"CPUCount",@"EcoProfile",@"Landscape",@"KeepAwake",@"TestingMode",@"KeepRunning"])
        [prefs() removeObjectForKey:key];
    NSWindow *w=[[NSWindow alloc]initWithContentRect:NSMakeRect(0,0,360,640) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
    TraceDisplay *v=[[TraceDisplay alloc]initWithFrame:w.contentView.bounds];
    [w.contentView addSubview:v];Navigation *n=[Navigation new];[n install:v];
    NSCAssert(![v.superview viewWithTag:701],@"guest must not have a second host cursor");
    NSCAssert([n respondsToSelector:NSSelectorFromString(@"back:")],@"missing Back action");
    if(![n respondsToSelector:NSSelectorFromString(@"wakeScreen:")] || ![n respondsToSelector:@selector(windowShouldClose:)]){fprintf(stderr,"wake still types or close is abrupt\n");return 31;}
    if(![n respondsToSelector:NSSelectorFromString(@"pasteToGuest:")] || ![n respondsToSelector:NSSelectorFromString(@"showDiagnostics:")]){fprintf(stderr,"missing paste or diagnostics\n");return 32;}
    SEL toggle=NSSelectorFromString(@"toggleRail:");
    NSCAssert([n respondsToSelector:toggle],@"no collapsible navigation");
    void (*act)(id,SEL,id)=(void *)[n methodForSelector:toggle];
    NSView *rail=[w.contentView viewWithTag:702];BOOL initial=rail.hidden;
    CGFloat span=v.frame.size.width;
    act(n,toggle,nil);NSCAssert(rail && initial!=rail.hidden,@"rail unchanged");
    act(n,toggle,nil);NSCAssert(initial==rail.hidden && fabs(span-v.frame.size.width)<1,@"size drift");
    NSCAssert(w.titlebarAccessoryViewControllers.count>0,@"no reopen button");
    SEL panel=NSSelectorFromString(@"settings:");
    NSCAssert([n respondsToSelector:panel],@"missing advanced settings");
    act=(void *)[n methodForSelector:panel];act(n,panel,nil);
    NSPanel *prefsPanel=[n valueForKey:@"panel"];
    NSCAssert([prefsPanel.contentView viewWithTag:703] && [prefsPanel.contentView viewWithTag:704],@"missing CPU or resolution");
    NSSegmentedControl *cpu=[prefsPanel.contentView viewWithTag:703];
    NSInteger limit=MIN(4,(NSInteger)VZVirtualMachineConfiguration.maximumAllowedCPUCount);
    NSCAssert(cpu.segmentCount==3 && selectedProfile().cores==limit,@"missing default CPU profile");
    for(NSInteger cores=2;cores<=limit;cores++){
        cpu.selectedSegment=cores-2;[cpu sendAction:cpu.action to:cpu.target];
        NSCAssert(selectedProfile().cores==cores,@"CPU selection mismatch");
    }
    NSSegmentedControl *resolution=[prefsPanel.contentView viewWithTag:704];
    NSSegmentedControl *ram=[prefsPanel.contentView viewWithTag:710];
    if(resolution.segmentCount!=3 || ram.segmentCount!=5){fprintf(stderr,"missing low resolution or memory segment\n");return 14;}
    NSCAssert([[resolution labelForSegment:0] containsString:@"360"],@"wrong low profile");
    NSCAssert(resolution.selectedSegment==0 && ram.selectedSegment==3,@"legacy defaults changed");
    NSTextField *summary=[prefsPanel.contentView viewWithTag:716];
    NSCAssert([summary.stringValue containsString:@"360"] && [summary.stringValue containsString:@"2560"],@"no session summary");
    resolution.selectedSegment=1;[resolution sendAction:resolution.action to:resolution.target];
    NSCAssert(selectedProfile().width==432,@"old display option lost");
    resolution.selectedSegment=0;[resolution sendAction:resolution.action to:resolution.target];
    NSCAssert([summary.stringValue containsString:@"360"] && [summary.stringValue containsString:@"2560"],@"display changed RAM");
    NSArray *labels=@[@"1 GiB",@"1,5 GiB",@"2 GiB",@"2,5 GiB",@"3 GiB"];
    for(NSInteger i=4;i>=0;i--){
        NSInteger mib=1024+512*i;
        NSCAssert([[ram labelForSegment:i] isEqualToString:labels[i]],@"wrong RAM label");
        ram.selectedSegment=i;[ram sendAction:ram.action to:ram.target];
        NSCAssert(selectedProfile().memoryMiB==mib && selectedProfile().width==360 && ram.selectedSegment==i,@"RAM selection mismatch");
        NSCAssert([summary.stringValue containsString:@(mib).stringValue],@"RAM change not shown");
    }
    [prefsPanel close];n.panel=nil;act(n,panel,nil);prefsPanel=n.panel;
    ram=[prefsPanel.contentView viewWithTag:710];resolution=[prefsPanel.contentView viewWithTag:704];
    NSCAssert(resolution.selectedSegment==0 && ram.selectedSegment==0 && selectedProfile().memoryMiB==1024,@"light selection lost");
    NSButton *reset=[prefsPanel.contentView viewWithTag:715];[reset performClick:nil];
    NSCAssert(reset && resolution.selectedSegment==0 && ram.selectedSegment==3,@"reset did not restore default");
    NSCAssert(selectedProfile().cores==limit,@"CPU reset failed");
    [prefs() setBool:NO forKey:@"ExtraCore"];
    NSCAssert(selectedProfile().cores==2,@"legacy 2 CPU preference");
    [prefs() setBool:YES forKey:@"ExtraCore"];
    NSCAssert(selectedProfile().cores==MIN(3,limit),@"legacy 3 CPU preference");
    [prefs() setBool:NO forKey:@"Detail"];
    NSCAssert(selectedProfile().width==432,@"explicit legacy standard display lost");
    [prefs() setBool:YES forKey:@"ExtraRAM"];[prefs() setBool:YES forKey:@"Detail"];
    NSCAssert(selectedProfile().memoryMiB==3072 && selectedProfile().width==540,@"legacy profile mismatch");
    [prefs() setInteger:-1 forKey:@"MemoryMiB"];[prefs() setInteger:555 forKey:@"DisplayWidth"];
    NSCAssert(selectedProfile().memoryMiB==2560 && selectedProfile().width==432,@"bad persistence fallback");
    [reset performClick:nil];
    NSCAssert(![prefsPanel.contentView viewWithTag:705],@"obsolete cursor setting");
    NSButton *covered=[prefsPanel.contentView viewWithTag:713];
    if(!covered || covered.state!=NSControlStateValueOff){fprintf(stderr,"missing opt-in for covered window pause\n");return 11;}
    [covered performClick:nil];
    NSCAssert([prefs() boolForKey:@"PauseCovered"],@"option not persisted");
    if(![n respondsToSelector:NSSelectorFromString(@"coveredTimer")]){fprintf(stderr,"missing power timer\n");return 12;}
    [n syncPower];
    NSTimer *timer=[n valueForKey:@"coveredTimer"];
    NSCAssert(timer.valid && timer.fireDate.timeIntervalSinceNow>13,@"no grace period");
    [n syncPower];NSCAssert(timer==[n valueForKey:@"coveredTimer"],@"restarted timer");
    n.busy=YES;[n syncPower];NSCAssert(!timer.valid,@"USB transfer must cancel pending pause");
    n.busy=NO;[n syncPower];timer=[n valueForKey:@"coveredTimer"];
    [timer fire];NSCAssert([[n valueForKey:@"coveredReady"] boolValue],@"no pause request");
    [covered performClick:nil];
    NSCAssert(![[n valueForKey:@"coveredReady"] boolValue],@"pause stuck after opt-out");
    NSButton *keepAwake=[prefsPanel.contentView viewWithTag:730];
    NSButton *testing=[prefsPanel.contentView viewWithTag:731];
    if(!keepAwake || !testing){fprintf(stderr,"missing keep-awake or testing mode\n");return 33;}
    NSCAssert(keepAwake.state==NSControlStateValueOff && testing.state==NSControlStateValueOff,@"testing defaults changed");
    for(NSView *first in prefsPanel.contentView.subviews){
        NSCAssert(NSContainsRect(prefsPanel.contentView.bounds, first.frame),@"clipped control: %@",first);
        for(NSView *other in prefsPanel.contentView.subviews)if(first!=other)
            NSCAssert(!NSIntersectsRect(first.frame,other.frame),@"overlap %@ %@",first,other);
    }
    [prefsPanel close];
    NSButton *apk=[rail viewWithTag:711];
    if(!apk || ![n respondsToSelector:apk.action]){fprintf(stderr,"no APK media selector in rail\n");return 9;}
    NSCAssert(apk.image!=nil && !NSIntersectsRect(apk.frame,[[rail viewWithTag:53] frame]),@"APK button geometry");
    NSButton *location=[rail viewWithTag:717];
    NSCAssert(location.image && [n respondsToSelector:location.action],@"missing GPS");
    NSMenu *gps=[n valueForKey:@"locationMenu"];
    if([gps itemWithTag:726].target!=n){fprintf(stderr,"GPS Drive not available from native menu\n");return 28;}
    NSCAssert([gps itemAtIndex:0].tag==718,@"GPS pair not discoverable");
    for(NSNumber *tag in @[@718,@712,@714]){
        NSMenuItem *i=[gps itemWithTag:tag.integerValue];
        NSCAssert(i.target==n && i.action==@selector(chooseAPK:),@"invalid GPS action");
    }
    [w setContentSize:NSMakeSize(299,432)];[n layoutPhone];
    for(NSView *a in rail.subviews){
        NSCAssert(NSContainsRect(rail.bounds,a.frame),@"clipped rail: %@",a);
        for(NSView *b in rail.subviews)if(a!=b)NSCAssert(!NSIntersectsRect(a.frame,b.frame),@"rail overlap");
    }
    NSButton *home=[rail viewWithTag:721], *recent=[rail viewWithTag:722], *pause=[rail viewWithTag:723];
    if(!home.image || !recent.image || !pause.image || ![rail viewWithTag:724]){fprintf(stderr,"missing Android navigation or VM controls\n");return 22;}
    PowerProbe *power=[PowerProbe new];vm=(id)power;v.trace=[NSMutableArray array];[n syncPower];
    [home performClick:nil];[recent performClick:nil];
    NSArray *chords=@[@"meta+",@55,@4,@(-4),@(-55),@"meta-",@"alt+",@58,@48,@(-48),@(-58),@"alt-"];
    NSCAssert([v.trace isEqual:chords],@"modifier leak or wrong guest keys %@",v.trace);
    NSButton *wake=[rail viewWithTag:49];
    [wake performClick:nil];
    NSCAssert(![v.trace containsObject:@49],@"wake must not inject Space");
    v.trace=[chords mutableCopy];
    NSMenu *more=[n valueForKey:@"toolsMenu"];
    for(NSNumber *key in @[@48,@36,@49,@123,@124,@125,@126])NSCAssert([more itemWithTag:key.integerValue],@"lost alternate key");
    n.busy=YES;[pause performClick:nil];NSCAssert(!power.sleeping,@"paused while USB busy");
    n.busy=NO;[n syncPower];[pause performClick:nil];[n syncPower];
    NSButton *resume=[w.contentView viewWithTag:725];
    NSCAssert(power.sleeping && resume && !resume.hidden && !apk.enabled,@"no persistent manual pause");
    [home performClick:nil];NSCAssert([v.trace isEqual:chords],@"input while paused");
    [n toggleRail:nil];[n layoutPhone];
    NSCAssert(NSContainsRect(v.frame,resume.frame),@"resume outside screen");
    [resume performClick:nil];NSCAssert(!power.sleeping && resume.hidden && apk.enabled,@"cannot resume from compact");
    [n toggleRail:nil];vm=nil;
    puts("Android chords / USB pause guard / compact resume OK");
    puts("single host cursor & navigation OK");return 0;
}}