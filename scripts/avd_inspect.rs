//! Inspeksi statis, tanpa menjalankan emulator. Dari ~/gawai:
//! d=$(mktemp -d)
//! ~/.cargo/bin/rustc --edition=2021 --test scripts/avd_inspect.rs -o "$d/test" && "$d/test"
//! ~/.cargo/bin/rustc --edition=2021 scripts/avd_inspect.rs -o "$d/inspect"
//! "$d/inspect" Android_Ultra_Ringan Android_Ringan

fn protocol(h: &[u8]) -> Option<u16> {
    if h.get(0x1fe..0x200)? != [0x55, 0xaa] || h.get(0x202..0x206)? != b"HdrS" {
        return None;
    }
    let v = u16::from_le_bytes(h.get(0x206..0x208)?.try_into().ok()?);
    (v >= 0x200).then_some(v)
}

use std::fs;
use std::path::Path;
use std::{env, fmt::Write, io::Read, path::PathBuf};

fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .rev()
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == key)
        .map(|(_, v)| v.trim())
        .filter(|v| !v.is_empty())
}

// The boolean covers static prerequisites only, never successful guest boot.
fn inspect(name: &str, root: &Path, sdk: &Path) -> Result<(String, bool), &'static str> {
    if name.is_empty()
        || name.starts_with('.')
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
    {
        return Err("nama AVD tidak valid");
    }
    let dir = match fs::read_to_string(root.join(format!("{name}.ini"))) {
        Ok(index) => PathBuf::from(value(&index, "path").ok_or("path AVD tidak ada")?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => root.join(format!("{name}.avd")),
        Err(_) => return Err("indeks AVD tidak terbaca"),
    };
    let config =
        fs::read_to_string(dir.join("config.ini")).map_err(|_| "config.ini tidak terbaca")?;
    let get = |key| value(&config, key);
    if get("AvdId").is_some_and(|id| id != name) {
        return Err("AvdId berbeda");
    }
    let images = sdk.join(get("image.sysdir.1").ok_or("image.sysdir.1 tidak ada")?);
    let abi = match get("abi.type") {
        Some(a @ ("x86_64" | "x86" | "arm64-v8a")) => a,
        _ => "?",
    };
    let num = |key| get(key).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let (w, h, dpi, hz) = (
        num("hw.lcd.width"),
        num("hw.lcd.height"),
        num("hw.lcd.density"),
        num("hw.lcd.vsync"),
    );
    let mut out = format!("{name} ABI={abi} {w}x{h} {dpi} dpi {hz} Hz\n");
    let snaps = dir.join("snapshots");
    let count = match fs::read_dir(&snaps) {
        Ok(entries) => entries
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .count()
            .to_string(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "0".into(),
        Err(_) => "?".into(),
    };
    writeln!(
        out,
        "snapshot={count} default_boot/snapshot.pb={}",
        snaps.join("default_boot/snapshot.pb").is_file()
    )
    .unwrap();
    let mut ok = abi == "x86_64" && w > 0 && h > 0 && dpi > 0;
    if !ok {
        out.push_str("Periksa ABI x86_64 dan parameter layar.\n");
    }
    for file in ["kernel-ranchu", "system.img", "vendor.img", "ramdisk.img"] {
        let path = images.join(file);
        let Some(mut f) = fs::File::open(&path)
            .ok()
            .filter(|f| f.metadata().is_ok_and(|m| m.is_file() && m.len() > 0))
        else {
            writeln!(out, "Hilang/kosong/tidak terbaca: {path:?}").unwrap();
            ok = false;
            continue;
        };
        writeln!(out, "OK {path:?}").unwrap();
        if file == "kernel-ranchu" {
            let mut header = [0; 0x208];
            match f
                .read_exact(&mut header)
                .ok()
                .and_then(|_| protocol(&header))
            {
                Some(v) => writeln!(
                    out,
                    "Linux x86 boot protocol {}.{:02} (0x{v:04x})",
                    v >> 8,
                    v & 255
                )
                .unwrap(),
                None => {
                    ok = false;
                    out.push_str("Header boot Linux x86 tidak valid\n");
                }
            }
        }
    }
    writeln!(out,"Prasyarat statis={ok}; boot native belum teruji: HVF/vCPU, pemuat kernel + initrd, boot_params/cmdline, virtio-blok, grafis dan input. Snapshot QEMU tidak diasumsikan kompatibel.").unwrap();
    Ok((out, ok))
}

fn main() {
    let home = PathBuf::from(env::var_os("HOME").expect("HOME"));
    let root = env::var_os("ANDROID_AVD_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".android/avd"));
    let sdk = env::var_os("ANDROID_HOME")
        .or_else(|| env::var_os("ANDROID_SDK_ROOT"))
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join("Library/Android/sdk"));
    let mut names: Vec<_> = env::args().skip(1).collect();
    if names.is_empty() {
        names = vec!["Android_Ultra_Ringan".into(), "Android_Ringan".into()];
    }
    let mut success = true;
    for name in names {
        match inspect(&name, &root, &sdk) {
            Ok((report, ok)) => {
                print!("{report}");
                success &= ok;
            }
            Err(e) => {
                eprintln!("AVD: {e}");
                success = false;
            }
        }
    }
    if !success {
        std::process::exit(1);
    }
}
#[test]
fn missing_images_and_private_fields() {
    let root = std::env::temp_dir().join(format!("avd-test-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let dir = root.join("Demo.avd");
    fs::create_dir_all(dir.join("snapshots/default_boot")).unwrap();
    fs::write(dir.join("config.ini"),"AvdId = Demo\nimage.sysdir.1 = images/\nhw.lcd.width=540\nhw.lcd.height=960\nhw.lcd.density=240\nabi.type=x86_64\ntoken=SECRET").unwrap();
    let (report, ok) = inspect("Demo", &root, &root).unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(!ok);
    for field in [
        "Demo",
        "images/vendor.img",
        "ramdisk.img",
        "system.img",
        "kernel-ranchu",
        "540x960",
        "240 dpi",
        "snapshot=1",
        "native",
    ] {
        assert!(report.contains(field), "{field}");
    }
    assert!(!report.contains("SECRET"));
}
#[test]
fn rejects_traversal() {
    assert!(inspect("../x", Path::new("."), Path::new(".")).is_err());
}

#[test]
fn linux_x86_header() {
    let mut h = [0; 0x208];
    h[0x1fe..0x200].copy_from_slice(&[0x55, 0xaa]);
    h[0x202..].copy_from_slice(b"HdrS\x0f\x02");
    assert_eq!(protocol(&h), Some(0x20f));
    assert_eq!(protocol(&h[..519]), None);
    for i in [0x1fe, 0x202, 0x207] {
        h[i] ^= 0xff;
        if i == 0x207 {
            h[i] = 1;
        }
        assert_eq!(protocol(&h), None);
        h[i] ^= 0xff;
    }
}
