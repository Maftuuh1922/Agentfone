#import <AppKit/AppKit.h>
static NSWindow *screenWindow;
static void showGuest(void) {
    [NSApplication sharedApplication];
    [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
    NSRect rect=NSMakeRect(0,0,360,640);
    screenWindow=[[NSWindow alloc] initWithContentRect:rect styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskResizable backing:NSBackingStoreBuffered defer:NO];
    screenWindow.releasedWhenClosed=NO;
    screenWindow.title=@"Gawai Native • Android 11 • Uji boot";
    screenWindow.contentAspectRatio=rect.size;
    VZVirtualMachineView *view=[[VZVirtualMachineView alloc] initWithFrame:rect];
    view.virtualMachine=vm;
    view.capturesSystemKeys=NO;
    screenWindow.contentView=view;
    [screenWindow center];
    [screenWindow makeKeyAndOrderFront:nil];
    [screenWindow makeFirstResponder:view];
    [NSNotificationCenter.defaultCenter addObserverForName:NSWindowWillCloseNotification object:screenWindow queue:nil usingBlock:^(NSNotification *note) {
        view.virtualMachine=nil;
        fprintf(stderr,"GW-DISPLAY closed\n");
        exit(0);
    }];
    if (view.virtualMachine!=vm || !screenWindow.visible) exit(2);
    fprintf(stderr,"GW-DISPLAY attached\n");
    [NSApp run];
}
