use std::{io, process::Command};
fn no_3d(log: &str) -> bool {
    log.contains("virgl 3d acceleration not supported by host")
        && log
            .lines()
            .any(|line| line.trim_end().ends_with("number of cap sets: 0"))
}
fn status(log: &str) -> i32 {
    if no_3d(log) {
        println!(
            "GPU guest: tanpa VirGL, 0 capset. Renderer host belum terhubung lewat VirtIO 3D."
        );
    }
    let mut missing = false;
    for (label, marker) in [
        ("GPU VirtIO", "[drm] Initialized virtio_gpu"),
        ("Keyboard", "Virtual USB Keyboard as"),
        ("Digitizer", "Virtual USB Digitizer as"),
        ("Android init tahap 2", "init: init second stage started!"),
        ("Permintaan start adbd", "starting service 'adbd'"),
    ] {
        let found = log.contains(marker);
        println!(
            "{label}: {}",
            if found {
                "terdeteksi"
            } else {
                "belum terdeteksi"
            }
        );
        missing |= !found;
    }
    for disk in [
        "metadata",
        "system",
        "system_ext",
        "product",
        "vendor",
        "data",
    ] {
        let ok = log.contains(&format!("target=/{disk},type=ext4)=0: Success"));
        println!(
            "/{disk}: {}",
            if ok {
                "terpasang"
            } else {
                "belum terkonfirmasi"
            }
        );
        missing |= !ok;
    }
    let crashes = log
        .lines()
        .filter(|l| l.contains("Service 'vendor.hwcomposer-") && l.contains("received signal"))
        .count();
    println!("hwcomposer berhenti karena sinyal: {crashes}. Uji terbatas, bukan bukti launcher atau ADB siap.");
    if crashes > 0 {
        3
    } else if missing {
        2
    } else {
        0
    }
}
fn check() -> io::Result<i32> {
    let exe = std::env::current_exe()?;
    let script = exe.with_file_name("gawai-vz");
    let mut c = if script.is_file() {
        let mut cmd = Command::new("/bin/sh");
        cmd.arg(exe.parent().unwrap().join("../Resources/vz.sh"))
            .arg(script);
        cmd
    } else {
        let mut cmd = Command::new("/bin/sh");
        cmd.arg(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("native/vz.sh"));
        cmd
    };
    println!("Gawai native: Android 11, disk uji sementara, 2 vCPU, 1 GiB, tanpa QEMU");
    let out = c.output()?;
    if !out.status.success() {
        eprintln!("{}", String::from_utf8_lossy(&out.stderr));
        return Ok(1);
    }
    Ok(status(&String::from_utf8_lossy(&out.stdout)))
}
pub fn run() -> i32 {
    check().unwrap_or_else(|e| {
        eprintln!("Gagal: {e}");
        1
    })
}
#[test]
fn partial_is_not_success() {
    assert_eq!(status("init: init second stage started!"), 2);
    assert!(no_3d(
        "[drm] virgl 3d acceleration not supported by host\n[drm] number of cap sets: 0"
    ));
    assert!(!no_3d("[drm] number of cap sets: 0"));
    assert_eq!(
        status("init: Service 'vendor.hwcomposer-2-3' (pid 610) received signal 6"),
        3
    );
}
