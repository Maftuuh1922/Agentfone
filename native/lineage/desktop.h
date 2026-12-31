static NSPipe *commands;
static BOOL stopping;
static void guest(NSString *cmd) {
    if(vm.state!=VZVirtualMachineStateRunning) return;
    @try { [commands.fileHandleForWriting writeData:[[NSString stringWithFormat:@"\n%@\n",cmd] dataUsingEncoding:NSUTF8StringEncoding]]; } @catch(NSException *e) { NSLog(@"Guest console closed"); }
}
@interface Controls : NSObject <NSApplicationDelegate,VZVirtualMachineDelegate>
@end
@implementation Controls
-(void)home:(id)sender { guest(@"am start -a android.intent.action.MAIN -c android.intent.category.HOME -p com.cyanogenmod.trebuchet"); }
-(void)settings:(id)sender { guest(@"am start -a android.settings.SETTINGS"); }
-(void)back:(id)sender { guest(@"input keyevent KEYCODE_BACK"); }
-(void)wake:(id)sender { guest(@"input keyevent KEYCODE_WAKEUP"); }
-(void)guestDidStopVirtualMachine:(VZVirtualMachine*)machine { exit(0); }
-(void)virtualMachine:(VZVirtualMachine*)machine didStopWithError:(NSError*)error { NSLog(@"%@",error);exit(3); }
-(NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication *)app {
    if(vm.state==VZVirtualMachineStateStopped) return NSTerminateNow;
    if(!stopping){
        stopping=YES;window.title=@"Gawai Native — Menyimpan data…";
        guest(@"sync; reboot -p");
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW,15*NSEC_PER_SEC),dispatch_get_main_queue(),^{
            if(vm.canStop) [vm stopWithCompletionHandler:^(NSError *e){exit(e?4:0);}];
            else [app replyToApplicationShouldTerminate:YES];
        });
    }
    return NSTerminateLater;
}
@end
static Controls *controls;
static void desktopMenu(void){
    controls=[Controls new]; vm.delegate=controls; NSApp.delegate=controls;
    NSMenu *bar=[NSMenu new]; NSMenuItem *root=[NSMenuItem new]; [bar addItem:root];
    NSMenu *menu=[[NSMenu alloc] initWithTitle:@"Gawai Native"];root.submenu=menu;
    for(NSArray *row in @[@[@"Home · Trebuchet",@"home:",@"1"],@[@"Settings",@"settings:",@","],@[@"Kembali",@"back:",@"["],@[@"Bangunkan layar",@"wake:",@"2"]]){
        [menu addItemWithTitle:row[0] action:NSSelectorFromString(row[1]) keyEquivalent:row[2]].target=controls;
    }
    [menu addItem:NSMenuItem.separatorItem]; [menu addItemWithTitle:@"Keluar Gawai Native" action:@selector(terminate:) keyEquivalent:@"q"];
    NSApp.mainMenu=bar;
}
