use crate::detect::{detect, display_backend, media_root, Host};
use std::path::{Path, PathBuf};

pub const SELINUX: &str = "androidboot.selinux=enforcing";

#[derive(Clone, Debug)]
pub struct Launch {
    pub display: bool,
    pub adb: bool,
    pub memory_mib: u32,
    pub cpus: u32,
    pub iso_boot: bool,
    pub internet: bool,
}

impl Default for Launch {
    fn default() -> Self {
        Self {
            display: false,
            adb: false,
            memory_mib: 2560,
            cpus: 2,
            iso_boot: false,
            internet: false,
        }
    }
}

pub fn adb_port() -> u16 {
    std::env::var("GW_ADB_PORT")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|port| *port > 0)
        .unwrap_or(5555)
}

fn push_nics(args: &mut Vec<String>, launch: &Launch) {
    if launch.adb {
        args.extend([
            "-netdev".into(),
            adb_netdev(),
            "-device".into(),
            "virtio-net-pci,netdev=gwadb".into(),
        ]);
    }
    if launch.internet {
        // Guest internet uses user NAT. ADB stays on the restricted localhost forward.
        args.extend([
            "-netdev".into(),
            "user,id=gwanet".into(),
            "-device".into(),
            "virtio-net-pci,netdev=gwanet".into(),
        ]);
    }
    if !launch.adb && !launch.internet {
        args.extend(["-nic".into(), "none".into()]);
    }
}

fn adb_netdev() -> String {
    format!(
        "user,id=gwadb,restrict=on,hostfwd=tcp:127.0.0.1:{}-:5555",
        adb_port()
    )
}

pub fn guest_dir(root: &Path, guest_arch: &str) -> PathBuf {
    let nested = root.join("preview5").join(guest_arch);
    if nested.is_dir() {
        nested
    } else {
        root.join("preview5")
    }
}

pub fn arm64_dir(root: &Path) -> PathBuf {
    root.join("arm64")
}

fn aavmf_code() -> Option<PathBuf> {
    const CANDIDATES: &[&str] = &[
        "/usr/share/AAVMF/AAVMF_CODE.no-secboot.fd",
        "/usr/share/AAVMF/AAVMF_CODE.fd",
        "/usr/share/qemu-efi-aarch64/QEMU_EFI.fd",
        "/usr/share/edk2/aarch64/QEMU_EFI.fd",
        "/opt/homebrew/share/qemu/edk2-aarch64-code.fd",
        "/usr/local/share/qemu/edk2-aarch64-code.fd",
        "/usr/share/qemu/edk2-aarch64-code.fd",
    ];
    CANDIDATES.iter().map(PathBuf::from).find(|p| p.is_file())
}

pub fn virtio_x86_dir(root: &Path) -> PathBuf {
    root.join("x86_64")
}

fn ovmf_code() -> Option<PathBuf> {
    const CANDIDATES: &[&str] = &[
        "/usr/share/OVMF/OVMF_CODE_4M.fd",
        "/usr/share/OVMF/OVMF_CODE.fd",
        "/usr/share/edk2/x64/OVMF_CODE.fd",
        "/usr/share/qemu/OVMF_CODE.fd",
    ];
    CANDIDATES.iter().map(PathBuf::from).find(|p| p.is_file())
}

fn build_arm64_args(accel: &str, media: &Path, launch: &Launch) -> Result<Vec<String>, String> {
    let dir = arm64_dir(media);
    let vda = dir.join("vda.img");
    let vdb = dir.join("vdb.img");
    let vars = dir.join("efi_vars.fd");
    if !vda.is_file() || !vdb.is_file() || !vars.is_file() {
        return Err(
            "ARM64 media is missing. Run python3 native/lineage24/prepare_arm64.py --download"
                .into(),
        );
    }
    let code = aavmf_code().ok_or_else(|| {
        "AArch64 UEFI firmware was not found. Install qemu-efi-aarch64 or AAVMF.".to_string()
    })?;
    let cpu = if accel == "tcg" {
        "max,pauth-impdef=on"
    } else {
        "host"
    };
    let mut args = vec![
        "-machine".into(),
        "virt".into(),
        "-accel".into(),
        if accel == "tcg" {
            "tcg,thread=multi".into()
        } else {
            accel.to_string()
        },
        "-cpu".into(),
        cpu.into(),
        "-smp".into(),
        launch.cpus.to_string(),
        "-m".into(),
        launch.memory_mib.to_string(),
        "-no-reboot".into(),
        "-drive".into(),
        format!(
            "if=pflash,format=raw,unit=0,readonly=on,file={}",
            code.display()
        ),
        "-drive".into(),
        format!("if=pflash,format=raw,unit=1,file={}", vars.display()),
        "-device".into(),
        "virtio-blk-pci,drive=gwvda".into(),
        "-drive".into(),
        format!("file={},format=raw,if=none,id=gwvda", vda.display()),
        "-device".into(),
        "virtio-blk-pci,drive=gwvdb".into(),
        "-drive".into(),
        format!("file={},format=raw,if=none,id=gwvdb", vdb.display()),
        "-device".into(),
        "virtio-rng-pci".into(),
        "-device".into(),
        "qemu-xhci,id=usb".into(),
        "-device".into(),
        "usb-kbd,bus=usb.0".into(),
        "-device".into(),
        "virtio-gpu-pci".into(),
    ];
    if launch.display {
        args.extend(["-display".into(), "gtk".into()]);
    } else {
        args.extend([
            "-display".into(),
            "none".into(),
            "-serial".into(),
            "stdio".into(),
            "-monitor".into(),
            "none".into(),
        ]);
    }
    push_nics(&mut args, launch);
    if args.iter().any(|a| a.contains("permissive")) {
        return Err("refusing a kernel command line that loosens SELinux".into());
    }
    Ok(args)
}

fn build_virtio_x86_args(
    accel: &str,
    media: &Path,
    launch: &Launch,
) -> Result<Vec<String>, String> {
    let dir = virtio_x86_dir(media);
    let vda = dir.join("vda.img");
    let vdb = dir.join("vdb.img");
    let vars = dir.join("efi_vars.fd");
    if !vda.is_file() || !vdb.is_file() || !vars.is_file() {
        return Err(
            "virtio x86_64 media is missing. Run python3 native/lineage24/prepare_virtio_x86.py --download"
                .into(),
        );
    }
    let code = ovmf_code()
        .ok_or_else(|| "x86_64 UEFI firmware was not found. Install ovmf.".to_string())?;
    let mut args = vec![
        "-machine".into(),
        "q35".into(),
        "-accel".into(),
        if accel == "tcg" {
            "tcg,thread=multi".into()
        } else {
            accel.to_string()
        },
        "-cpu".into(),
        if accel == "tcg" {
            "max".into()
        } else {
            "host".into()
        },
        "-smp".into(),
        launch.cpus.to_string(),
        "-m".into(),
        launch.memory_mib.to_string(),
        "-no-reboot".into(),
        "-vga".into(),
        "none".into(),
        "-drive".into(),
        format!(
            "if=pflash,format=raw,unit=0,readonly=on,file={}",
            qemu_file_arg(&code)
        ),
        "-drive".into(),
        format!("if=pflash,format=raw,unit=1,file={}", qemu_file_arg(&vars)),
        "-device".into(),
        "virtio-blk-pci,drive=gwvda".into(),
        "-drive".into(),
        format!("file={},format=raw,if=none,id=gwvda", qemu_file_arg(&vda)),
        "-device".into(),
        "virtio-blk-pci,drive=gwvdb".into(),
        "-drive".into(),
        format!("file={},format=raw,if=none,id=gwvdb", qemu_file_arg(&vdb)),
        "-device".into(),
        "virtio-rng-pci".into(),
        "-device".into(),
        "qemu-xhci,id=usb".into(),
        "-device".into(),
        "usb-kbd,bus=usb.0".into(),
        "-device".into(),
        "virtio-gpu-pci".into(),
    ];
    if launch.display {
        args.extend(["-display".into(), "gtk".into()]);
    } else {
        args.extend([
            "-display".into(),
            "none".into(),
            "-serial".into(),
            "stdio".into(),
            "-monitor".into(),
            "none".into(),
        ]);
    }
    push_nics(&mut args, launch);
    if args.iter().any(|a| a.contains("permissive")) {
        return Err("refusing a kernel command line that loosens SELinux".into());
    }
    Ok(args)
}

pub fn kernel_cmdline(guest_arch: &str, adb: bool) -> String {
    let android_dir = if guest_arch == "aarch64" {
        "android-Generic_arm64"
    } else {
        "android-Generic_x86_64"
    };
    if guest_arch == "aarch64" {
        let mut line = String::from(
            "console=ttyAMA0 androidboot.console=hvc0 androidboot.hardware=virtio \
             androidboot.selinux=enforcing androidboot.verifiedbootstate=orange \
             binder.impl=rust log_buf_len=4M loop.max_part=7 printk.devkmsg=on rw \
             firmware_class.path=/vendor/firmware/",
        );
        if adb {
            line.push_str(&format!(" androidboot.adb.tcp.port={}", adb_port()));
        }
        return line;
    }
    // Match the live ISO GRUB line, but keep SELinux enforcing. The ISO
    // default is permissive; Gawai never boots that entry.
    let mut line = format!(
        "androidboot.init_fatal_reboot_target=recovery \
         binder.devices=binder,hwbinder,vndbinder binder.impl=rust \
         log_buf_len=4M loop.max_part=7 loop.max_loop=64 printk.devkmsg=on rw \
         androidboot.addon_fstab_suffix=basic androidboot.console=ttyS0 \
         androidboot.hardware=generic androidboot.hypervisor.version=1 \
         androidboot.hypervisor.vm.supported=1 \
         androidboot.hypervisor.protected_vm.supported=0 \
         androidboot.init_fatal_pause=true androidboot.selinux=enforcing \
         androidboot.verifiedbootstate=orange audit=0 console=ttyS0 \
         firmware_class.path=/mnt/vendor/firmware/ mitigations=off \
         rdinit=/system/bin/generic_init \
         sysctl.kernel.firmware_config.force_sysfs_fallback=1 \
         sysctl.kernel.modprobe=/vendor/bin/modprobe_kernel \
         androidboot.android_dir={android_dir} androidboot.live=1 \
         androidboot.android_iso_uuid=2026-11-22-09-57-28-00 \
         androidboot.mount_system=imgs androidboot.mount_userdata=tmpfs \
         androidboot.mount_firmware=img androidboot.graphics=swiftshader \
         androidboot.lcd_density=160 8250.nr_uarts=1 \
         androidboot.vendor.apex.com.android.hardware.graphics.allocator=com.android.hardware.graphics.allocator.minigbm_upstream.apex \
         androidboot.vendor.apex.com.android.hardware.graphics.composer=com.android.hardware.graphics.composer.drm_hwcomposer_upstream.apex \
         androidboot.vendor.apex.com.android.hardware.usb.gadget=com.android.hardware.usb.gadget.none.apex \
         androidboot.vendor.apex.org.lineageos.device.graphics.vulkan=org.lineageos.device.graphics.vulkan.swiftshader.apex"
    );
    if adb {
        line.push_str(&format!(" androidboot.adb.tcp.port={}", adb_port()));
    }
    line
}

pub fn build_args(
    guest_arch: &str,
    accel: &str,
    media: &Path,
    launch: &Launch,
) -> Result<Vec<String>, String> {
    if guest_arch != "x86_64" && guest_arch != "aarch64" {
        return Err("guest arch must be x86_64 or aarch64".into());
    }
    if guest_arch == "aarch64" && arm64_dir(media).join("vda.img").is_file() {
        return build_arm64_args(accel, media, launch);
    }
    if guest_arch == "x86_64" && virtio_x86_dir(media).join("vda.img").is_file() {
        return build_virtio_x86_args(accel, media, launch);
    }
    let dir = guest_dir(media, guest_arch);
    let kernel = first_existing(&[
        dir.join("kernel"),
        media.join("kernel"),
        dir.join("bzImage"),
    ]);
    let initrd = first_existing(&[
        media.join("enforcing-ramdisk.img"),
        dir.join("enforcing-ramdisk.img"),
        dir.join("phone-init-v1.img"),
        dir.join("ramdisk.img"),
        media.join("ramdisk-all-combined.img"),
        dir.join("ramdisk-all-combined.img"),
    ]);
    let iso = first_existing(&[
        dir.join("phone-vz-v2.iso"),
        dir.join("live.iso"),
        media.join("live.iso"),
    ]);
    let data = first_existing(&[
        dir.join("phone-v1").join("data.img"),
        dir.join("data.img"),
        media.join("data.img"),
    ]);

    let mut args = vec![
        "-machine".into(),
        if guest_arch == "aarch64" {
            "virt".into()
        } else {
            "q35".into()
        },
        "-accel".into(),
        if accel == "tcg" {
            "tcg,thread=multi".into()
        } else {
            accel.to_string()
        },
        "-cpu".into(),
        if accel == "tcg" {
            "max".into()
        } else {
            "host".into()
        },
        "-smp".into(),
        launch.cpus.to_string(),
        "-m".into(),
        launch.memory_mib.to_string(),
        "-no-reboot".into(),
        "-device".into(),
        "virtio-rng-pci".into(),
    ];
    if launch.display {
        args.extend([
            "-device".into(),
            "virtio-gpu-pci".into(),
            "-display".into(),
            display_backend().into(),
        ]);
    } else {
        args.extend(["-nographic".into(), "-monitor".into(), "none".into()]);
    }
    push_nics(&mut args, launch);
    if launch.iso_boot {
        if let Some(iso) = iso.clone() {
            args.extend([
                "-cdrom".into(),
                qemu_file_arg(&iso),
                "-boot".into(),
                "order=d,menu=off".into(),
            ]);
        }
    }
    if let Some(kernel) = kernel {
        if !launch.iso_boot {
            args.extend(["-kernel".into(), qemu_file_arg(&kernel)]);
            args.extend(["-append".into(), kernel_cmdline(guest_arch, launch.adb)]);
            if let Some(initrd) = initrd {
                args.extend(["-initrd".into(), qemu_file_arg(&initrd)]);
            }
            if let Some(iso) = iso {
                args.extend([
                    "-drive".into(),
                    format!(
                        "file={},format=raw,if=none,id=gviso,readonly=on",
                        qemu_file_arg(&iso)
                    ),
                    "-device".into(),
                    "virtio-blk-pci,drive=gviso".into(),
                ]);
            }
        }
    }
    if let Some(data) = data {
        args.extend([
            "-drive".into(),
            format!("file={},format=raw,if=virtio", qemu_file_arg(&data)),
        ]);
    }
    if args.iter().any(|a| a.contains("permissive")) {
        return Err("refusing a kernel command line that loosens SELinux".into());
    }
    if !launch.iso_boot
        && args.iter().any(|a| a == "-kernel")
        && !args.iter().any(|a| a.contains(SELINUX))
    {
        return Err("refusing a kernel command line without SELinux enforcing".into());
    }
    Ok(args)
}

fn first_existing(paths: &[PathBuf]) -> Option<PathBuf> {
    paths.iter().find(|p| p.is_file()).cloned()
}

pub fn qemu_file_arg(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").replace(',', ",,")
}

pub fn plan(guest_arch: &str, launch: &Launch) -> Result<(Host, Vec<String>), String> {
    let host = detect(guest_arch);
    if let Some(warning) = &host.warning {
        eprintln!("warning: {warning}");
    }
    if host.qemu.is_none() {
        return Err(format!(
            "QEMU for {guest_arch} was not found. Install qemu-system and retry."
        ));
    }
    let args = build_args(guest_arch, &host.accel, &media_root(), launch)?;
    Ok((host, args))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn cmdline_keeps_selinux_enforcing() {
        let line = kernel_cmdline("x86_64", false);
        assert!(line.contains("androidboot.selinux=enforcing"));
        assert!(!line.contains("permissive"));
        let arm = kernel_cmdline("aarch64", false);
        assert!(arm.contains("androidboot.hardware=virtio"));
        assert!(arm.contains("androidboot.selinux=enforcing"));
        assert!(!arm.contains("permissive"));
    }

    #[test]
    fn isolated_defaults_have_no_nic() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("gawai-qemu-{stamp}"));
        fs::create_dir_all(root.join("preview5")).unwrap();
        let args = build_args("x86_64", "tcg", &root, &Launch::default()).unwrap();
        assert!(args.windows(2).any(|w| w[0] == "-nic" && w[1] == "none"));
        assert!(!args.iter().any(|a| a.contains("hostfwd")));
        let online = Launch {
            internet: true,
            ..Launch::default()
        };
        let args = build_args("x86_64", "tcg", &root, &online).unwrap();
        assert!(args.iter().any(|a| a == "user,id=gwanet"));
        assert!(!args.iter().any(|a| a.contains("0.0.0.0")));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn smoke_adb_is_localhost_only() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("gawai-adb-{stamp}"));
        fs::create_dir_all(&root).unwrap();
        let launch = Launch {
            adb: true,
            iso_boot: true,
            ..Launch::default()
        };
        let args = build_args("x86_64", "tcg", &root, &launch).unwrap();
        assert!(args.iter().any(|a| {
            a.contains("restrict=on") && a.contains("hostfwd=tcp:127.0.0.1:5555-:5555")
        }));
        assert!(!args.iter().any(|a| a.contains("0.0.0.0")));
        assert!(!args.iter().any(|a| a.contains("insecure_adb")));
        let line = kernel_cmdline("x86_64", true);
        assert!(line.contains("androidboot.adb.tcp.port=5555"));
        assert!(!line.contains("insecure_adb"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn qemu_paths_escape_windows_separators_and_commas() {
        let path = Path::new(r"C:\Users\gawai,cache\live.iso");
        assert_eq!(qemu_file_arg(path), "C:/Users/gawai,,cache/live.iso");
    }

    #[test]
    fn aarch64_virtio_stays_offline_by_default() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("gawai-arm64-{stamp}"));
        let dir = root.join("arm64");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("vda.img"), b"vda").unwrap();
        fs::write(dir.join("vdb.img"), b"vdb").unwrap();
        fs::write(dir.join("efi_vars.fd"), b"vars").unwrap();
        match build_args("aarch64", "tcg", &root, &Launch::default()) {
            Ok(args) => {
                assert!(args
                    .windows(2)
                    .any(|w| w[0] == "-machine" && w[1] == "virt"));
                assert!(args
                    .windows(2)
                    .any(|w| w[0] == "-accel" && w[1] == "tcg,thread=multi"));
                assert!(args.windows(2).any(|w| w[0] == "-nic" && w[1] == "none"));
                assert!(!args.iter().any(|a| a.contains("hostfwd")));
                assert!(!args.iter().any(|a| a.contains("permissive")));
            }
            Err(err) => {
                // Firmware may be absent on a minimal unit-test host.
                assert!(err.contains("UEFI firmware"), "{err}");
            }
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn virtio_x86_stays_offline_by_default() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("gawai-x86-{stamp}"));
        let dir = root.join("x86_64");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("vda.img"), b"vda").unwrap();
        fs::write(dir.join("vdb.img"), b"vdb").unwrap();
        fs::write(dir.join("efi_vars.fd"), b"vars").unwrap();
        match build_args("x86_64", "tcg", &root, &Launch::default()) {
            Ok(args) => {
                assert!(args.windows(2).any(|w| w[0] == "-machine" && w[1] == "q35"));
                assert!(args.iter().any(|a| a == "virtio-gpu-pci"));
                assert!(args.windows(2).any(|w| w[0] == "-nic" && w[1] == "none"));
                assert!(!args.iter().any(|a| a.contains("hostfwd")));
                assert!(!args.iter().any(|a| a.contains("permissive")));
            }
            Err(err) => {
                assert!(err.contains("UEFI firmware"), "{err}");
            }
        }
        let _ = fs::remove_dir_all(root);
    }
}
