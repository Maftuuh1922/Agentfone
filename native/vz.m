#import <Foundation/Foundation.h>
#import <Virtualization/Virtualization.h>
static VZVirtualMachine *vm;
#ifdef GW_DISPLAY
#include "display.h"
#endif
#ifdef GW_LIVE
#include "live_host.h"
#endif
int main(void) { @autoreleasepool {
    NSURL *root = [NSURL fileURLWithPath:[NSHomeDirectory() stringByAppendingPathComponent:@"Library/Android/sdk/system-images/android-30/google_apis/x86_64"]];
    VZVirtualMachineConfiguration *c = [[VZVirtualMachineConfiguration alloc] init];
    VZLinuxBootLoader *b = [[VZLinuxBootLoader alloc] initWithKernelURL:[root URLByAppendingPathComponent:@"kernel-ranchu"]];
    b.initialRamdiskURL = [root URLByAppendingPathComponent:@"ramdisk.img"];
    b.commandLine = @"console=hvc0 loglevel=7 printk.devkmsg=on androidboot.hardware=ranchu androidboot.console=hvc0 androidboot.hardware.egl=swiftshader androidboot.hardware.gralloc=default androidboot.boot_devices=pci0000:00/0000:00:07.0,pci0000:00/0000:00:09.0 panic=-1";
    NSString *params = [NSString stringWithContentsOfURL:[root URLByAppendingPathComponent:@"VerifiedBootParams.textproto"] encoding:NSUTF8StringEncoding error:nil];
    if (!params) return 1;
    for (NSString *line in [params componentsSeparatedByString:@"\n"]) {
        if ([line hasPrefix:@"param: \"androidboot.vbmeta."] && [line hasSuffix:@"\""]) {
            b.commandLine = [b.commandLine stringByAppendingFormat:@" %@",[line substringWithRange:NSMakeRange(8,line.length-9)]];
        }
    }
    NSString *natImage=NSProcessInfo.processInfo.environment[@"GW_NAT_IMAGE"];
    // Let userdebug init use its standard /dev/console (kernel console=hvc0).
    // No debug properties, alternate init or guest policy changes.
    BOOL diagnostics=!natImage && [NSProcessInfo.processInfo.environment[@"GW_FULL_LOG"] isEqualToString:@"1"];
    if(diagnostics){
        b.commandLine=[b.commandLine stringByReplacingOccurrencesOfString:@" androidboot.console=hvc0 " withString:@" "];
        NSString *transport=NSProcessInfo.processInfo.environment[@"GW_FULL_TRANSPORT"];
        if([transport isEqualToString:@"virtio-gpu-pipe"] || [transport isEqualToString:@"virtio-gpu"]){
            b.commandLine=[b.commandLine stringByAppendingFormat:@" androidboot.hardware.gltransport=%@",transport];
        }
    }
    if(natImage){
        b.initialRamdiskURL=[NSURL fileURLWithPath:natImage];
        b.commandLine=@"console=hvc0 loglevel=7 rdinit=/natprobe panic=-1";
    }
    c.bootLoader=b; c.CPUCount=2; c.memorySize=1024ull*1024*1024;
    VZVirtioConsoleDeviceSerialPortConfiguration *port=[[VZVirtioConsoleDeviceSerialPortConfiguration alloc] init];
    port.attachment=[[VZFileHandleSerialPortAttachment alloc] initWithFileHandleForReading:diagnostics ? NSFileHandle.fileHandleWithStandardInput : nil fileHandleForWriting:NSFileHandle.fileHandleWithStandardOutput];
    c.serialPorts=@[port];
    if(natImage && NSProcessInfo.processInfo.environment[@"GW_PIPE_TEST"]){
        b.commandLine=@"console=hvc0 loglevel=7 printk.devkmsg=on rdinit=/pipeprobe panic=-1";
        c.bootLoader=b;
        VZVirtioConsoleDeviceSerialPortConfiguration *channel=[[VZVirtioConsoleDeviceSerialPortConfiguration alloc] init];
        NSFileHandle *socket=NSFileHandle.fileHandleWithStandardInput;
        channel.attachment=[[VZFileHandleSerialPortAttachment alloc] initWithFileHandleForReading:socket fileHandleForWriting:socket];
        c.serialPorts=@[port,channel];
#ifdef GW_LIVE
        c.serialPorts=@[port,channel,livePort()];
#endif
    }
    c.entropyDevices=@[[[VZVirtioEntropyDeviceConfiguration alloc] init]];
    NSError *err=nil;
    NSMutableArray *disks=[NSMutableArray array];
    for (NSString *name in @[@"encryptionkey.img",@"system.img",@"data.img",@"vendor.img"]) {
        NSString *key = @{@"encryptionkey.img":@"GW_META",@"data.img":@"GW_DATA"}[name];
        NSURL *url = key ? [NSURL fileURLWithPath:NSProcessInfo.processInfo.environment[key]] : [root URLByAppendingPathComponent:name];
        id disk=[[VZDiskImageStorageDeviceAttachment alloc] initWithURL:url readOnly:key==nil error:&err];
        if(!disk){ NSLog(@"%@",err); return 1; }
        [disks addObject:[[VZVirtioBlockDeviceConfiguration alloc] initWithAttachment:disk]];
    }
    c.storageDevices=natImage ? @[] : disks;
    NSString *stage=NSProcessInfo.processInfo.environment[@"GW_PIPE_STAGE"];
    if(natImage && stage && NSProcessInfo.processInfo.environment[@"GW_PIPE_TEST"]){
        id disk=[[VZDiskImageStorageDeviceAttachment alloc] initWithURL:[NSURL fileURLWithPath:stage] readOnly:NO error:&err];
        if(!disk){NSLog(@"%@",err);return 1;}
        c.storageDevices=@[[[VZVirtioBlockDeviceConfiguration alloc] initWithAttachment:disk]];
    }
    VZVirtioNetworkDeviceConfiguration *nic=[[VZVirtioNetworkDeviceConfiguration alloc] init];
    nic.MACAddress=[VZMACAddress randomLocallyAdministeredAddress];
    fprintf(stderr,"GW-NIC=%s\n",nic.MACAddress.string.UTF8String);
    nic.attachment=[[VZNATNetworkDeviceAttachment alloc] init];c.networkDevices=@[nic];
    VZVirtioGraphicsDeviceConfiguration *gpu = [[VZVirtioGraphicsDeviceConfiguration alloc] init];
    gpu.scanouts = @[[[VZVirtioGraphicsScanoutConfiguration alloc] initWithWidthInPixels:540 heightInPixels:960]];
    c.graphicsDevices = @[gpu];
    c.keyboards = @[[[VZUSBKeyboardConfiguration alloc] init]];
    c.pointingDevices = @[[[VZUSBScreenCoordinatePointingDeviceConfiguration alloc] init]];
    if (![c validateWithError:&err]) {NSLog(@"%@",err);return 1;}
    vm=[[VZVirtualMachine alloc] initWithConfiguration:c];
    [vm startWithCompletionHandler:^(NSError *e){if(e){NSLog(@"%@",e);exit(1);} NSLog(@"VZ started");}];
#ifdef GW_DISPLAY
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW,35*NSEC_PER_SEC),dispatch_get_main_queue(),^{ [screenWindow close]; });
    showGuest();
#elif !defined(GW_LIVE)
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW,(natImage ? (NSProcessInfo.processInfo.environment[@"GW_PIPE_TEST"] ? 9 : 16) : (diagnostics ? 46 : 35))*NSEC_PER_SEC),dispatch_get_main_queue(),^{ NSLog(@"state %ld",(long)vm.state); exit(0); });
#else
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW,12*NSEC_PER_SEC),dispatch_get_main_queue(),^{ liveFail("timeout"); });
    if(liveWindow)[NSApp run];
#endif
    dispatch_main();
} }