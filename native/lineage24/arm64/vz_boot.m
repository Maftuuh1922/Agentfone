// Minimal Apple Silicon Virtualization.framework EFI boot for the ARM64 guest.
// The Mac UI app remains owned separately. This helper only validates and, when
// asked, starts a headless VZ guest from the prepared raw disks.
#import <Foundation/Foundation.h>
#import <Virtualization/Virtualization.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static int networkWanted(void) {
    const char *flag = getenv("AGENTFONE_NETWORK");
    if (flag && strcmp(flag, "on") == 0) return 1;
    const char *home = getenv("HOME");
    if (!home) return 0;
    char path[1024];
    snprintf(path, sizeof path, "%s/.agentfone/network", home);
    FILE *file = fopen(path, "r");
    if (!file) return 0;
    char line[16] = {0};
    if (!fgets(line, sizeof line, file)) { fclose(file); return 0; }
    fclose(file);
    return strncmp(line, "on", 2) == 0;
}

static NSURL *mediaRoot(void) {
    const char *override = getenv("GW_MEDIA_ROOT");
    if (override && override[0]) {
        return [NSURL fileURLWithPath:@(override) isDirectory:YES];
    }
    NSString *home = NSHomeDirectory();
    return [NSURL fileURLWithPath:[home stringByAppendingPathComponent:
        @"Library/Application Support/Gawai/native/lineage24"] isDirectory:YES];
}

static NSURL *arm64File(NSString *name) {
    return [[mediaRoot() URLByAppendingPathComponent:@"arm64"] URLByAppendingPathComponent:name];
}

static BOOL fileExists(NSURL *url) {
    return [[NSFileManager defaultManager] isReadableFileAtPath:url.path];
}

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        BOOL check = NO;
        BOOL adb = NO;
        for (int i = 1; i < argc; i++) {
            if (strcmp(argv[i], "--check") == 0) check = YES;
            else if (strcmp(argv[i], "--adb") == 0) adb = YES;
        }
#if !defined(__arm64__)
        fprintf(stderr, "Apple Silicon Virtualization.framework ARM64 boot needs an arm64 Mac\n");
        return 2;
#endif
        if (@available(macOS 13.0, *)) {
            NSURL *vda = arm64File(@"vda.img");
            NSURL *vdb = arm64File(@"vdb.img");
            NSURL *varsURL = arm64File(@"efi_vars.fd");
            if (!fileExists(vda) || !fileExists(vdb) || !fileExists(varsURL)) {
                fprintf(stderr, "missing ARM64 media under %s/arm64\n", mediaRoot().path.UTF8String);
                return 1;
            }
            NSError *err = nil;
            VZVirtualMachineConfiguration *c = [VZVirtualMachineConfiguration new];
            VZEFIBootLoader *boot = [[VZEFIBootLoader alloc] init];
            // Prepared efi_vars.fd may be an AAVMF blob. Open it when it is a
            // VZ store; otherwise create a VZ store at the same path.
            VZEFIVariableStore *vars = [[VZEFIVariableStore alloc] initWithURL:varsURL];
            if (!vars) {
                vars = [[VZEFIVariableStore alloc]
                    initCreatingVariableStoreAtURL:varsURL
                    options:VZEFIVariableStoreInitializationOptionAllowOverwrite
                    error:&err];
            }
            if (!vars) {
                fprintf(stderr, "EFI variable store: %s\n", err.localizedDescription.UTF8String);
                return 1;
            }
            boot.variableStore = vars;
            c.bootLoader = boot;
            c.platform = [[VZGenericPlatformConfiguration alloc] init];
            c.CPUCount = 2;
            c.memorySize = 1536ULL << 20;
            const char *mem = getenv("GW_MEMORY_MIB");
            if (mem && atoi(mem) > 0) c.memorySize = (uint64_t)atoi(mem) << 20;
            c.networkDevices = @[];
            c.directorySharingDevices = @[];
            if (networkWanted()) {
                VZVirtioNetworkDeviceConfiguration *nic = [[VZVirtioNetworkDeviceConfiguration alloc] init];
                nic.attachment = [[VZNATNetworkDeviceAttachment alloc] init];
                c.networkDevices = @[nic];
            }
            c.entropyDevices = @[[[VZVirtioEntropyDeviceConfiguration alloc] init]];
            VZVirtioConsoleDeviceSerialPortConfiguration *port =
                [[VZVirtioConsoleDeviceSerialPortConfiguration alloc] init];
            port.attachment = [[VZFileHandleSerialPortAttachment alloc]
                initWithFileHandleForReading:nil
                fileHandleForWriting:NSFileHandle.fileHandleWithStandardOutput];
            c.serialPorts = @[port];
            VZDiskImageStorageDeviceAttachment *sys =
                [[VZDiskImageStorageDeviceAttachment alloc] initWithURL:vda readOnly:NO error:&err];
            VZDiskImageStorageDeviceAttachment *data =
                [[VZDiskImageStorageDeviceAttachment alloc] initWithURL:vdb readOnly:NO error:&err];
            if (!sys || !data) {
                fprintf(stderr, "disk attach failed: %s\n", err.localizedDescription.UTF8String);
                return 1;
            }
            c.storageDevices = @[
                [[VZVirtioBlockDeviceConfiguration alloc] initWithAttachment:sys],
                [[VZVirtioBlockDeviceConfiguration alloc] initWithAttachment:data],
            ];
            VZVirtioGraphicsDeviceConfiguration *gpu = [[VZVirtioGraphicsDeviceConfiguration alloc] init];
            gpu.scanouts = @[[[VZVirtioGraphicsScanoutConfiguration alloc]
                initWithWidthInPixels:1280 heightInPixels:800]];
            c.graphicsDevices = @[gpu];
            c.keyboards = @[[[VZUSBKeyboardConfiguration alloc] init]];
            c.pointingDevices = @[[[VZUSBScreenCoordinatePointingDeviceConfiguration alloc] init]];
            if (adb) {
                fprintf(stderr, "ADB forwarding is left to the QEMU smoke path; VZ stays offline\n");
            }
            NSUInteger wantNic = networkWanted() ? 1 : 0;
            if (c.networkDevices.count != wantNic || c.directorySharingDevices.count) {
                fprintf(stderr, "refusing a VZ guest with an unexpected network device or shared folders\n");
                return 1;
            }
            if (![c validateWithError:&err]) {
                fprintf(stderr, "VZ validate failed: %s\n", err.localizedDescription.UTF8String);
                return 1;
            }
            fprintf(stderr, "validated: ARM64 EFI, 0 NIC, 0 shares, enforcing media\n");
            if (check) return 0;
            VZVirtualMachine *vm = [[VZVirtualMachine alloc] initWithConfiguration:c];
            dispatch_semaphore_t done = dispatch_semaphore_create(0);
            [vm startWithCompletionHandler:^(NSError *startError) {
                if (startError) {
                    fprintf(stderr, "VZ start failed: %s\n", startError.localizedDescription.UTF8String);
                    exit(1);
                }
                fprintf(stderr, "VZ ARM64 guest started\n");
            }];
            dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER);
        } else {
            fprintf(stderr, "VZEFIBootLoader needs macOS 13 or later\n");
            return 2;
        }
    }
    return 0;
}
