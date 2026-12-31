#import <Cocoa/Cocoa.h>
#import <mach/mach.h>
extern char *gw_label(bool);
extern void gw_free(char *);
static NSString *text(bool clicked){char *p=gw_label(clicked);NSString *s=[NSString stringWithUTF8String:p];gw_free(p);return s;}
@interface Demo:NSObject
@end
@implementation Demo
-(void)tap:(NSButton *)b{b.title=text(true);}
@end
int main(int argc,char **argv){@autoreleasepool{
[NSApplication sharedApplication];[NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
static NSWindow *win;static Demo *demo;demo=[Demo new];
win=[[NSWindow alloc]initWithContentRect:NSMakeRect(0,0,380,240) styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable backing:NSBackingStoreBuffered defer:NO];win.title=@"Gawai Lite • DEX demo";
NSButton *btn=[NSButton buttonWithTitle:text(false) target:demo action:@selector(tap:)];btn.frame=NSMakeRect(50,96,280,48);[win.contentView addSubview:btn];[win center];[win makeKeyAndOrderFront:nil];
[NSNotificationCenter.defaultCenter addObserverForName:NSWindowWillCloseNotification object:win queue:nil usingBlock:^(NSNotification *n){[NSApp terminate:nil];}];
if(argc==2&&!strcmp(argv[1],"--test"))dispatch_after(dispatch_time(DISPATCH_TIME_NOW,NSEC_PER_SEC),dispatch_get_main_queue(),^{NSString *old=btn.title;[btn performClick:nil];[win display];task_vm_info_data_t t={0};mach_msg_type_number_t n=TASK_VM_INFO_COUNT;if(task_info(mach_task_self(),TASK_VM_INFO,(task_info_t)&t,&n)!=KERN_SUCCESS)exit(2);printf("%s -> %s | footprint %.2f MiB | RSS %.2f MiB\n",old.UTF8String,btn.title.UTF8String,t.phys_footprint/1048576.,t.resident_size/1048576.);exit([btn.title isEqualToString:@"Halo dari Android!"]&&[old isEqualToString:@"Ketuk untuk mulai"]?0:1);});[NSApp run];return 0;}}
