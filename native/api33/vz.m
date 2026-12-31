#import <Foundation/Foundation.h>
#import <Virtualization/Virtualization.h>
static VZVirtualMachine *vm;
int main(void) { @autoreleasepool {
    NSURL *root = [NSURL fileURLWithPath:[NSHomeDirectory() stringByAppendingPathComponent:@"Library/Android/sdk/system-images/android-33/google_apis_playstore/x86_64"]];
    VZVirtualMachineConfiguration *c = [[VZVirtualMachineConfiguration alloc] init];
    VZLinuxBootLoader *b = [[VZLinuxBootLoader alloc] initWithKernelURL:[root URLByAppendingPathComponent:@"kernel-ranchu"]];
    b.initialRamdiskURL = [root URLByAppendingPathComponent:@"ramdisk.img"];
    b.commandLine = @"console=hvc0 loglevel=7 printk.devkmsg=on androidboot.hardware=ranchu androidboot.hardwareegl=emulation androidboot.logcat=*:I androidboot.boot_devices=pci0000:00/0000:00:07.0 panic=-1";
    if ([NSProcessInfo.processInfo.environment[@"GW33_PIPE"] isEqualToString:@"1"]) {
        b.commandLine=[b.commandLine stringByAppendingString:@" androidboot.hardware.gltransport=virtio-gpu-pipe"];
    }
    fprintf(stderr,"Requested: %s\n",b.commandLine.UTF8String);
    NSString *params = [NSString stringWithContentsOfURL:[root URLByAppendingPathComponent:@"VerifiedBootParams.textproto"] encoding:NSUTF8StringEncoding error:nil];
    if (!params) return 1;
    for (NSString *line in [params componentsSeparatedByString:@"\n"]) {
        if ([line hasPrefix:@"param: \"androidboot.vbmeta."] && [line hasSuffix:@"\""]) {
            b.commandLine = [b.commandLine stringByAppendingFormat:@" %@",[line substringWithRange:NSMakeRange(8,line.length-9)]];
        }
    }
    c.bootLoader=b; c.CPUCount=2; c.memorySize=1024ull*1024*1024;
    VZVirtioConsoleDeviceSerialPortConfiguration *port=[[VZVirtioConsoleDeviceSerialPortConfiguration alloc] init];
    port.attachment=[[VZFileHandleSerialPortAttachment alloc] initWithFileHandleForReading:nil fileHandleForWriting:NSFileHandle.fileHandleWithStandardOutput];
    c.serialPorts=@[port];
    c.entropyDevices=@[[[VZVirtioEntropyDeviceConfiguration alloc] init]];
    NSError *err=nil;
    NSMutableArray *disks=[NSMutableArray array];
    for (NSString *name in @[@"encryptionkey.img",@"system.img",@"data.img"]) {
        NSString *key = @{@"encryptionkey.img":@"GW_META",@"data.img":@"GW_DATA"}[name];
        NSURL *url = key ? [NSURL fileURLWithPath:NSProcessInfo.processInfo.environment[key]] : [root URLByAppendingPathComponent:name];
        id disk=[[VZDiskImageStorageDeviceAttachment alloc] initWithURL:url readOnly:key==nil error:&err];
        if(!disk){ NSLog(@"%@",err); return 1; }
        [disks addObject:[[VZVirtioBlockDeviceConfiguration alloc] initWithAttachment:disk]];
    }
    c.storageDevices=disks;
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
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW,90LL*NSEC_PER_SEC),dispatch_get_main_queue(),^{ NSLog(@"state %ld",(long)vm.state); exit(0); });
    dispatch_main();
} }