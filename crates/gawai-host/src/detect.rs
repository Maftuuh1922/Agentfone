use std::env;
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host {
    pub os: String,
    pub arch: String,
    pub accel: String,
    pub qemu: Option<PathBuf>,
    pub vz: bool,
    pub warning: Option<String>,
}

pub fn host_os() -> String {
    env::consts::OS.to_string()
}

pub fn host_arch() -> String {
    env::consts::ARCH.to_string()
}

pub fn media_root() -> PathBuf {
    if let Ok(override_root) = env::var("GW_MEDIA_ROOT") {
        if !override_root.is_empty() {
            return PathBuf::from(override_root);
        }
    }
    match env::consts::OS {
        "macos" => home().join("Library/Application Support/Gawai/native/lineage24"),
        "windows" => env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(home)
            .join("Gawai/native/lineage24"),
        _ => env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(".local/share"))
            .join("gawai/native/lineage24"),
    }
}

fn home() -> PathBuf {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn qemu_binary(guest_arch: &str) -> Option<PathBuf> {
    let names: &[&str] = match guest_arch {
        "aarch64" => &["qemu-system-aarch64", "qemu-system-aarch64.exe"],
        _ => &["qemu-system-x86_64", "qemu-system-x86_64.exe"],
    };
    if let Ok(explicit) = env::var("GW_QEMU") {
        let path = PathBuf::from(explicit);
        if path.is_file() {
            return Some(path);
        }
    }
    for name in names {
        if let Some(found) = find_in_path(name) {
            return Some(found);
        }
    }
    None
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn kvm_available() -> bool {
    OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/kvm")
        .is_ok()
}

pub fn accel_listed(qemu: &Path, name: &str) -> bool {
    Command::new(qemu)
        .args(["-accel", "help"])
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|text| text.lines().any(|line| line.trim() == name))
        .unwrap_or(false)
}

pub fn detect(guest_arch: &str) -> Host {
    let os = host_os();
    let arch = host_arch();
    let qemu = qemu_binary(guest_arch);
    let vz = os == "macos";
    let mut warning = None;
    let accel = if os == "linux" && kvm_available() && arch == guest_arch {
        "kvm".into()
    } else if os == "macos"
        && arch == guest_arch
        && qemu.as_ref().is_some_and(|bin| accel_listed(bin, "hvf"))
    {
        "hvf".into()
    } else if os == "windows" && qemu.as_ref().is_some_and(|bin| accel_listed(bin, "whpx")) {
        "whpx".into()
    } else {
        if os == "linux" && !kvm_available() {
            warning = Some(
                "KVM is unavailable (/dev/kvm missing or not writable). Falling back to QEMU TCG software emulation. Boot will be slow.".into(),
            );
        } else if os == "linux" && arch != guest_arch {
            warning = Some(
                "Host and guest architectures differ. Falling back to QEMU TCG software emulation.".into(),
            );
        } else if os == "windows" {
            warning = Some(
                "WHPX is unavailable. Falling back to QEMU TCG software emulation. Boot will be slow.".into(),
            );
        } else if os == "macos" {
            warning = Some(
                "Hardware acceleration for this guest is unavailable. Falling back to QEMU TCG.".into(),
            );
        }
        "tcg".into()
    };
    Host {
        os,
        arch,
        accel,
        qemu,
        vz,
        warning,
    }
}

pub fn qemu_version(bin: &Path) -> Option<String> {
    let out = Command::new(bin).arg("--version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout)
        .ok()?
        .lines()
        .next()
        .map(str::to_string)
}

pub fn recommended_guest(host_arch: &str) -> &'static str {
    if host_arch == "aarch64" {
        "aarch64"
    } else {
        "x86_64"
    }
}

pub fn vz_can_boot(host_arch: &str, guest_arch: &str) -> bool {
    host_arch == guest_arch
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_without_kvm_selects_tcg() {
        if host_os() != "linux" {
            return;
        }
        let host = detect("x86_64");
        if !kvm_available() {
            assert_eq!(host.accel, "tcg");
            assert!(host.warning.as_deref().unwrap_or("").contains("TCG"));
        }
    }
}
