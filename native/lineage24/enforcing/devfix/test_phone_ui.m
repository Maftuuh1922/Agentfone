#define main gw_main
#import "preview.m"
#undef main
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
int main(void){@autoreleasepool{
    [NSApplication sharedApplication];
    for(NSString *key in @[@"PauseCovered",@"DisplayWidth",@"MemoryMiB",@"Detail",@"ExtraRAM",@"HidePointer",@"ExtraCore",@"EcoProfile",@"Landscape",@"KeepAwake",@"TestingMode",@"KeepRunning"])
        [prefs() removeObjectForKey:key];
    NSWindow *w=[[NSWindow alloc]initWithContentRect:NSMakeRect(0,0,360,640) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
    TraceDisplay *v=[[TraceDisplay alloc]initWithFrame:w.contentView.bounds];
    [w.contentView addSubview:v];Navigation *n=[Navigation new];[n install:v];
    NSView *cursor=[v.superview viewWithTag:701];
    NSCAssert(cursor && ![cursor hitTest:NSMakePoint(1,1)],@"cursor must not capture guest clicks");
    SEL update=NSSelectorFromString(@"pointAt:");
    NSCAssert([n respondsToSelector:update],@"missing pointer tracking");
    void (*move)(id,SEL,NSPoint)=(void *)[n methodForSelector:update];
    move(n,update,NSMakePoint(80,120));NSCAssert(!cursor.hidden,@"pointer absent");
    move(n,update,NSMakePoint(-1,120));NSCAssert(cursor.hidden,@"pointer outside");
    if(![n respondsToSelector:NSSelectorFromString(@"refreshPointer")] || ![n respondsToSelector:NSSelectorFromString(@"back:")]){fprintf(stderr,"no focus restore or Back action\n");return 19;}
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
    NSSegmentedControl *resolution=[prefsPanel.contentView viewWithTag:704];
    NSSegmentedControl *ram=[prefsPanel.contentView viewWithTag:710];
    if(resolution.segmentCount!=3 || ram.segmentCount!=3){fprintf(stderr,"missing low resolution or memory segment\n");return 14;}
    NSCAssert([[resolution labelForSegment:0] containsString:@"360"] && [[ram labelForSegment:0] isEqualToString:@"2 GiB"],@"wrong low profile");
    NSCAssert(resolution.selectedSegment==1 && ram.selectedSegment==1,@"legacy defaults changed");
    NSTextField *summary=[prefsPanel.contentView viewWithTag:716];
    NSCAssert([summary.stringValue containsString:@"432"] && [summary.stringValue containsString:@"2560"],@"no session summary");
    resolution.selectedSegment=0;[resolution sendAction:resolution.action to:resolution.target];
    NSCAssert([summary.stringValue containsString:@"360"] && [summary.stringValue containsString:@"2560"],@"display changed RAM");
    ram.selectedSegment=0;[ram sendAction:ram.action to:ram.target];
    NSCAssert([summary.stringValue containsString:@"360"] && [summary.stringValue containsString:@"2048"],@"RAM change not shown");
    [prefsPanel close];n.panel=nil;act(n,panel,nil);prefsPanel=n.panel;
    ram=[prefsPanel.contentView viewWithTag:710];resolution=[prefsPanel.contentView viewWithTag:704];
    NSCAssert(resolution.selectedSegment==0 && ram.selectedSegment==0,@"light selection lost");
    NSButton *reset=[prefsPanel.contentView viewWithTag:715];[reset performClick:nil];
    NSCAssert(reset && resolution.selectedSegment==1 && ram.selectedSegment==1,@"reset did not restore default");
    [prefs() setBool:YES forKey:@"ExtraRAM"];[prefs() setBool:YES forKey:@"Detail"];
    NSCAssert(selectedProfile().memoryMiB==3072 && selectedProfile().width==540,@"legacy profile mismatch");
    [prefs() setInteger:-1 forKey:@"MemoryMiB"];[prefs() setInteger:555 forKey:@"DisplayWidth"];
    NSCAssert(selectedProfile().memoryMiB==2560 && selectedProfile().width==432,@"bad persistence fallback");
    [reset performClick:nil];
    NSButton *hide=[prefsPanel.contentView viewWithTag:705];NSCAssert(hide,@"missing cursor option");
    [hide performClick:nil];move(n,update,NSMakePoint(80,120));NSCAssert(cursor.hidden,@"pointer setting ignored");
    [hide performClick:nil];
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
    puts("cursor hit testing & visibility OK");return 0;
}}
