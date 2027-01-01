use std::env;
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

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
    if let Ok(image) = env::var("AGENTFONE_VM_IMAGE") {
        if !image.is_empty() {
            let path = PathBuf::from(image);
            if path.is_file() {
                if let Some(parent) = path.parent() {
                    return parent.to_path_buf();
                }
            }
            return path;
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
    for dir in extra_qemu_dirs() {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn extra_qemu_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.to_path_buf());
            dirs.push(parent.join("qemu"));
        }
    }
    if env::consts::OS == "windows" {
        for key in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Some(base) = env::var_os(key) {
                let base = PathBuf::from(base);
                dirs.push(base.join("qemu"));
                dirs.push(base.join("QEMU"));
                dirs.push(base.join("Programs").join("qemu"));
            }
        }
        if let Some(choco) = env::var_os("ChocolateyInstall") {
            dirs.push(PathBuf::from(choco).join("lib").join("qemu").join("tools"));
        }
    }
    dirs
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
    let output = Command::new(qemu).args(["-accel", "help"]).output().ok();
    let Some(out) = output else {
        return false;
    };
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push('\n');
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    text.lines().any(|line| {
        let token = line.split_whitespace().next().unwrap_or("");
        token == name
    })
}

pub fn accel_starts(qemu: &Path, guest_arch: &str, accel: &str) -> bool {
    let machine = if guest_arch == "aarch64" {
        "virt"
    } else {
        "q35"
    };
    let cpu = if accel == "tcg" { "max" } else { "host" };
    let accel_arg = if accel == "tcg" {
        "tcg,thread=multi"
    } else {
        accel
    };
    let mut child = match Command::new(qemu)
        .args([
            "-machine",
            machine,
            "-accel",
            accel_arg,
            "-cpu",
            cpu,
            "-nodefaults",
            "-display",
            "none",
            "-nic",
            "none",
            "-S",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return false,
    };
    let deadline = Instant::now() + Duration::from_millis(700);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return false,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return true;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

fn forced_accel() -> Option<String> {
    let value = env::var("GW_ACCEL").ok()?;
    match value.as_str() {
        "tcg" | "kvm" | "hvf" | "whpx" => Some(value),
        _ => None,
    }
}

pub fn detect(guest_arch: &str) -> Host {
    let os = host_os();
    let arch = host_arch();
    let qemu = qemu_binary(guest_arch);
    let vz = os == "macos";
    let mut warning = None;
    if let Some(forced) = forced_accel() {
        if forced == "tcg" {
            warning = Some("GW_ACCEL=tcg forces QEMU TCG software emulation.".into());
        }
        return Host {
            os,
            arch,
            accel: forced,
            qemu,
            vz,
            warning,
        };
    }
    let accel = if os == "linux" && kvm_available() && arch == guest_arch {
        "kvm".into()
    } else if os == "macos"
        && arch == guest_arch
        && qemu.as_ref().is_some_and(|bin| accel_listed(bin, "hvf"))
    {
        "hvf".into()
    } else if os == "windows"
        && qemu
            .as_ref()
            .is_some_and(|bin| accel_listed(bin, "whpx") && accel_starts(bin, guest_arch, "whpx"))
    {
        "whpx".into()
    } else {
        if os == "linux" && !kvm_available() {
            warning = Some(
                "KVM is unavailable (/dev/kvm missing or not writable). Falling back to QEMU TCG software emulation. Boot will be slow.".into(),
            );
        } else if os == "linux" && arch != guest_arch {
            warning = Some(
                "Host and guest architectures differ. Falling back to QEMU TCG software emulation."
                    .into(),
            );
        } else if os == "windows" {
            warning = Some(
                "WHPX is unavailable. Enable Windows Hypervisor Platform, then reboot. Falling back to QEMU TCG software emulation. Boot will be slow.".into(),
            );
        } else if os == "macos" {
            warning = Some(
                "Hardware acceleration for this guest is unavailable. Falling back to QEMU TCG."
                    .into(),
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

pub fn display_backend() -> &'static str {
    if env::consts::OS == "windows" {
        "sdl"
    } else {
        "gtk"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agentfone_image_directory_is_the_media_root() {
        let dir = std::env::temp_dir().join(format!("agentfone-media-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("x86_64")).unwrap();
        let previous = env::var_os("AGENTFONE_VM_IMAGE");
        let media = env::var_os("GW_MEDIA_ROOT");
        env::remove_var("GW_MEDIA_ROOT");
        env::set_var("AGENTFONE_VM_IMAGE", &dir);
        assert_eq!(media_root(), dir);
        match previous {
            Some(value) => env::set_var("AGENTFONE_VM_IMAGE", value),
            None => env::remove_var("AGENTFONE_VM_IMAGE"),
        }
        match media {
            Some(value) => env::set_var("GW_MEDIA_ROOT", value),
            None => env::remove_var("GW_MEDIA_ROOT"),
        }
        let _ = std::fs::remove_dir_all(dir);
    }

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
