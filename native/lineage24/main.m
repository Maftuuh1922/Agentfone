#import <Cocoa/Cocoa.h>
#import <Virtualization/Virtualization.h>
#include <unistd.h>
#include <fcntl.h>
#include "touch.h"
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
static VZVirtualMachine *vm;
static NSWindow *window;
static NSURL *asset(NSString *name) {
    NSString *root=[NSHomeDirectory() stringByAppendingPathComponent:@"Library/Application Support/Gawai/native/lineage24"];
    return [NSURL fileURLWithPath:[root stringByAppendingPathComponent:name]];
}
int main(int argc,char **argv){ @autoreleasepool {
    BOOL lab=[NSBundle.mainBundle.bundleIdentifier isEqualToString:@"local.gawai.lab24"];
    BOOL labCheck=argc==2 && !strcmp(argv[1],"--lab-check");
    if(!(lab && argc==1) && !labCheck && (argc!=2 || (strcmp(argv[1],"--check") && strcmp(argv[1],"--live"))))return 64;
    BOOL check=labCheck || (argc==2 && !strcmp(argv[1],"--check"));
    if(!lab || check) alarm(check?60:420);
    if(!matches(asset(@"kernel"),@"4a34545b753ed120acbcbedf3004aa8939512856cc3c1f1f0cf52de01f1aea1b") || !matches(asset(@"ramdisk-all-combined.img"),@"eac1867fab1e7b30e4dc2a917be668141005e92ca511a47e7ff87ced62e41476") || !matches(asset(@"live.iso"),@"7480ef70a3f424082538abe5fc9ef5fd63d9a0e5659c7788e5bf7750f6adb75d")) return 65;
    VZVirtualMachineConfiguration *c=[VZVirtualMachineConfiguration new];
    VZLinuxBootLoader *boot=[[VZLinuxBootLoader alloc] initWithKernelURL:asset(@"kernel")];
    boot.initialRamdiskURL=asset(@"ramdisk-all-combined.img");
    boot.commandLine=@"console=tty0 console=hvc0 loglevel=7 binder.devices=binder,hwbinder,vndbinder binder.impl=rust log_buf_len=4M loop.max_part=7 printk.devkmsg=on rw androidboot.addon_fstab_suffix=basic androidboot.console=tty0 androidboot.hardware=generic androidboot.init_fatal_pause=true firmware_class.path=/mnt/vendor/firmware/ rdinit=/system/bin/generic_init sysctl.kernel.firmware_config.force_sysfs_fallback=1 sysctl.kernel.modprobe=/vendor/bin/modprobe_kernel androidboot.android_dir=android-Generic_x86_64 androidboot.live=1 androidboot.android_iso_uuid=2026-11-22-09-57-28-00 androidboot.mount_system=imgs androidboot.mount_userdata=tmpfs androidboot.mount_firmware=img androidboot.graphics=swiftshader";
    BOOL isolated=lab || labCheck || [NSProcessInfo.processInfo.environment[@"GW_ISOLATED_ISO_TEST"] isEqualToString:@"1"];
    if(isolated){
        // The ISO already launches console_hvc0. A second reader splits input bytes.
        commands=[NSPipe pipe];
        fcntl(commands.fileHandleForWriting.fileDescriptor,F_SETFL,O_NONBLOCK);
        signal(SIGPIPE,SIG_IGN);
        fprintf(stderr,"2304 MiB; touch bridge\n");
        boot.commandLine=[boot.commandLine stringByAppendingString:@" androidboot.selinux=permissive"];
        fprintf(stderr,"TEST ONLY: community ISO permissive, offline disposable guest\n");
    }
    c.bootLoader=boot;c.CPUCount=2;c.memorySize=(isolated?2304ULL:3072ULL)<<20;
    c.networkDevices=@[];c.directorySharingDevices=@[];
    c.entropyDevices=@[[[VZVirtioEntropyDeviceConfiguration alloc] init]];
    VZVirtioConsoleDeviceSerialPortConfiguration *port=[[VZVirtioConsoleDeviceSerialPortConfiguration alloc] init];
    port.attachment=[[VZFileHandleSerialPortAttachment alloc] initWithFileHandleForReading:commands.fileHandleForReading fileHandleForWriting:NSFileHandle.fileHandleWithStandardOutput];
    c.serialPorts=@[port];
    NSError *err=nil;
    VZDiskImageStorageDeviceAttachment *disk=[[VZDiskImageStorageDeviceAttachment alloc] initWithURL:asset(@"live.iso") readOnly:YES error:&err];
    if(!disk.readOnly){NSLog(@"%@",err);return 1;}
    c.storageDevices=@[[[VZVirtioBlockDeviceConfiguration alloc] initWithAttachment:disk]];
    VZVirtioGraphicsDeviceConfiguration *gpu=[[VZVirtioGraphicsDeviceConfiguration alloc]init];
    gpu.scanouts=@[[[VZVirtioGraphicsScanoutConfiguration alloc]initWithWidthInPixels:(isolated?GWWidth:1024) heightInPixels:(isolated?GWHeight:768)]];
    c.graphicsDevices=@[gpu]; c.keyboards=@[[[VZUSBKeyboardConfiguration alloc]init]];
    c.pointingDevices=isolated?@[]:@[[[VZUSBScreenCoordinatePointingDeviceConfiguration alloc]init]];
    if(c.networkDevices.count||c.directorySharingDevices.count||c.storageDevices.count!=1||![c validateWithError:&err]){NSLog(@"%@",err);return 2;}
    fprintf(stderr,"validated: ISO ro, 0 NIC, 0 shares, tmpfs\n");if(check)return 0;
    [NSApplication sharedApplication]; [NSApp setActivationPolicy:lab?NSApplicationActivationPolicyRegular:NSApplicationActivationPolicyAccessory];
    vm=[[VZVirtualMachine alloc]initWithConfiguration:c];
    NSRect r=NSMakeRect(0,0,768,576);
    window=[[NSWindow alloc]initWithContentRect:r styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable backing:NSBackingStoreBuffered defer:NO];
    window.title=@"Gawai Native • LineageOS 24 • Uji offline";window.releasedWhenClosed=NO;
    VZVirtualMachineView *view=[[VZVirtualMachineView alloc]initWithFrame:r];view.virtualMachine=vm;window.contentView=view;
    if(isolated)installTouch(view);
    if(lab){
        window.title=@"Gawai 24 Lab • Offline • Sementara • SELinux permissive";
        window.styleMask|=NSWindowStyleMaskResizable|NSWindowStyleMaskMiniaturizable;
        window.contentAspectRatio=NSMakeSize(4,3);
        window.contentMinSize=NSMakeSize(400,300);
        [NSNotificationCenter.defaultCenter addObserverForName:NSWindowDidMiniaturizeNotification object:window queue:nil usingBlock:^(NSNotification *n){
            (void)n;
            if(vm.canPause)[vm pauseWithCompletionHandler:^(NSError *error){
                if(error)NSLog(@"Pause: %@",error);
                else if(!window.miniaturized && vm.canResume)[vm resumeWithCompletionHandler:^(NSError *e){if(e)NSLog(@"Resume: %@",e);}];
            }];
        }];
        [NSNotificationCenter.defaultCenter addObserverForName:NSWindowDidDeminiaturizeNotification object:window queue:nil usingBlock:^(NSNotification *n){
            (void)n;
            if(vm.canResume)[vm resumeWithCompletionHandler:^(NSError *error){if(error)NSLog(@"Resume: %@",error);}];
            [window makeFirstResponder:view];
        }];
        NSMenu *menu=[NSMenu new];NSMenuItem *root=[NSMenuItem new];[menu addItem:root];
        root.submenu=[[NSMenu alloc]initWithTitle:@"Gawai 24 Lab"];
        [root.submenu addItemWithTitle:@"Tutup dan hapus sesi sementara" action:@selector(terminate:) keyEquivalent:@"q"];
        NSApp.mainMenu=menu;
    }
    [window center];[window makeKeyAndOrderFront:nil];[window makeFirstResponder:view];
    [NSNotificationCenter.defaultCenter addObserverForName:NSWindowWillCloseNotification object:window queue:nil usingBlock:^(NSNotification *n){(void)n;exit(0);}];
    [vm startWithCompletionHandler:^(NSError *e){if(e){NSLog(@"%@",e);exit(3);}fprintf(stderr,"started window=%ld\n",(long)window.windowNumber);}];
    if(!lab)dispatch_after(dispatch_time(DISPATCH_TIME_NOW,360LL*NSEC_PER_SEC),dispatch_get_main_queue(),^{if(vm.canStop)[vm stopWithCompletionHandler:^(NSError *e){exit(e?4:0);}];else exit(5);});
    [NSApp run];return 0;
}}
