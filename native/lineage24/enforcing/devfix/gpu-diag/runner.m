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
static VZVirtualMachine *vm;
static NSURL *asset(NSString *name) {
    NSString *root=[NSHomeDirectory() stringByAppendingPathComponent:@"Library/Application Support/Gawai/native/lineage24"];
    return [NSURL fileURLWithPath:[root stringByAppendingPathComponent:name]];
}
int main(int argc,char **argv){ @autoreleasepool {

    if(argc!=2 || (strcmp(argv[1],"--check") && strcmp(argv[1],"--live-enforcing")))return 64;
    BOOL check=!strcmp(argv[1],"--check");
    alarm(check?90:60);
    NSURL *rd=[NSBundle.mainBundle.executableURL.URLByDeletingLastPathComponent URLByAppendingPathComponent:@"../gpu-out/gpu.img"];
    if(!matches(asset(@"kernel"),@"4a34545b753ed120acbcbedf3004aa8939512856cc3c1f1f0cf52de01f1aea1b") || !matches(rd,@"88ef4a78bf53bd3115745cb1a051f3b23eab2a6680ea42c9e0f455a366bae78d") || !matches(asset(@"live.iso"),@"7480ef70a3f424082538abe5fc9ef5fd63d9a0e5659c7788e5bf7750f6adb75d")) return 65;
    VZVirtualMachineConfiguration *c=[VZVirtualMachineConfiguration new];
    VZLinuxBootLoader *boot=[[VZLinuxBootLoader alloc] initWithKernelURL:asset(@"kernel")];
    boot.initialRamdiskURL=rd;
    boot.commandLine=@"console=tty0 console=hvc0 loglevel=7 binder.devices=binder,hwbinder,vndbinder binder.impl=rust log_buf_len=4M loop.max_part=7 loop.max_loop=5 printk.devkmsg=on rw androidboot.addon_fstab_suffix=basic androidboot.console=tty0 androidboot.hardware=generic androidboot.init_fatal_pause=true firmware_class.path=/mnt/vendor/firmware/ rdinit=/system/bin/generic_init sysctl.kernel.firmware_config.force_sysfs_fallback=1 sysctl.kernel.modprobe=/vendor/bin/modprobe_kernel androidboot.android_dir=android-Generic_x86_64 androidboot.live=1 androidboot.android_iso_uuid=2026-11-22-09-57-28-00 androidboot.mount_system=imgs androidboot.mount_userdata=tmpfs androidboot.mount_firmware=img androidboot.graphics=swiftshader androidboot.selinux=enforcing androidboot.vendor.apex.com.android.hardware.graphics.allocator=com.android.hardware.graphics.allocator.minigbm_upstream.apex androidboot.vendor.apex.com.android.hardware.graphics.composer=com.android.hardware.graphics.composer.drm_hwcomposer_upstream.apex androidboot.vendor.apex.com.android.hardware.usb.gadget=com.android.hardware.usb.gadget.none.apex androidboot.vendor.apex.org.lineageos.device.graphics.vulkan=org.lineageos.device.graphics.vulkan.swiftshader.apex trace_event=signal:signal_generate,signal:signal_deliver tp_printk print-fatal-signals=1 drm.debug=0x07";
    c.bootLoader=boot;c.CPUCount=2;c.memorySize=3072ULL<<20;
    c.networkDevices=@[];c.directorySharingDevices=@[];
    c.entropyDevices=@[[[VZVirtioEntropyDeviceConfiguration alloc] init]];
    VZVirtioConsoleDeviceSerialPortConfiguration *port=[[VZVirtioConsoleDeviceSerialPortConfiguration alloc] init];
    port.attachment=[[VZFileHandleSerialPortAttachment alloc] initWithFileHandleForReading:nil fileHandleForWriting:NSFileHandle.fileHandleWithStandardOutput];
    c.serialPorts=@[port];
    NSError *err=nil;
    VZDiskImageStorageDeviceAttachment *disk=[[VZDiskImageStorageDeviceAttachment alloc] initWithURL:asset(@"live.iso") readOnly:YES error:&err];
    if(!disk.readOnly){NSLog(@"%@",err);return 1;}
    c.storageDevices=@[[[VZVirtioBlockDeviceConfiguration alloc] initWithAttachment:disk]];
    VZVirtioGraphicsDeviceConfiguration *gpu=[[VZVirtioGraphicsDeviceConfiguration alloc]init];
    gpu.scanouts=@[[[VZVirtioGraphicsScanoutConfiguration alloc]initWithWidthInPixels:1024 heightInPixels:768]];
    c.graphicsDevices=@[gpu]; c.keyboards=@[]; c.pointingDevices=@[];
    if(c.networkDevices.count||c.directorySharingDevices.count||c.storageDevices.count!=1||![c validateWithError:&err]){NSLog(@"%@",err);return 2;}
    fprintf(stderr,"validated: ISO ro, 0 NIC, 0 shares, tmpfs\n");if(check)return 0;
    vm=[[VZVirtualMachine alloc]initWithConfiguration:c];
    [vm startWithCompletionHandler:^(NSError *e){if(e){NSLog(@"%@",e);exit(3);}fprintf(stderr,"started output-only\n");}];
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW,60LL*NSEC_PER_SEC),dispatch_get_main_queue(),^{if(vm.canStop)[vm stopWithCompletionHandler:^(NSError *e){exit(e?4:0);}];else exit(5);});
    dispatch_main();
}}
