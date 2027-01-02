mod detect;
mod qemu;

use detect::{detect, media_root, qemu_version, recommended_guest, vz_can_boot};
use qemu::{plan, Launch};
use std::env;
use std::path::{Path, PathBuf};
use std::process::{self, Command};

fn usage() -> ! {
    eprintln!(
        "gawai detect [--guest x86_64|aarch64]
gawai doctor [--guest x86_64|aarch64]
gawai qemu-args [--guest ARCH] [--display] [--adb]
gawai print-args [--guest ARCH] [--display] [--adb]
gawai run [--guest ARCH] [--display] [--adb]
gawai write-usb SRC.apk DEST.img [MONITOR.apk]
gawai install APK
gawai sync-apps
gawai logcat
gawai mcp
gawai smoke"
    );
    process::exit(64);
}

fn guest_flag(args: &[String]) -> String {
    args.windows(2)
        .find(|w| w[0] == "--guest")
        .map(|w| w[1].clone())
        .unwrap_or_else(|| recommended_guest(&detect::host_arch()).to_string())
}

fn launch_from(args: &[String]) -> Launch {
    Launch {
        display: args.iter().any(|a| a == "--display"),
        adb: args.iter().any(|a| a == "--adb"),
        memory_mib: env::var("GW_MEMORY_MIB")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(2560),
        cpus: env::var("GW_CPUS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(2),
        iso_boot: env::var("GW_ISO_BOOT").ok().as_deref() == Some("1"),
        internet: args.iter().any(|a| a == "--internet")
            || env::var("AGENTFONE_NETWORK").ok().as_deref() == Some("on"),
    }
}

fn adb_serial() -> String {
    format!("127.0.0.1:{}", qemu::adb_port())
}

fn adb_command() -> Command {
    let mut cmd = Command::new("adb");
    cmd.args(["-s", &adb_serial()]);
    cmd
}

fn sync_shared_apps() -> Result<(), String> {
    let dir = env::var_os("AGENTFONE_APPS")
        .map(PathBuf::from)
        .ok_or_else(|| "AGENTFONE_APPS is not set".to_string())?;
    let script = sync_script();
    let status = Command::new("python3")
        .arg(&script)
        .env("AGENTFONE_APPS", &dir)
        .status()
        .map_err(|err| err.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("shared APK sync failed".into())
    }
}

fn sync_script() -> PathBuf {
    if let Ok(path) = env::var("AGENTFONE_SYNC") {
        return PathBuf::from(path);
    }
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let local = cwd.join("scripts/sync_vm_apps.py");
    if local.is_file() {
        return local;
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let beside = dir.join("sync_vm_apps.py");
            if beside.is_file() {
                return beside;
            }
        }
    }
    PathBuf::from("scripts/sync_vm_apps.py")
}

fn adb_install(apk: &Path) -> Result<(), String> {
    if apk.extension().and_then(|ext| ext.to_str()) != Some("apk") || !apk.is_file() {
        return Err("install needs an existing .apk file".into());
    }
    let connect = Command::new("adb")
        .args(["connect", &adb_serial()])
        .status()
        .map_err(|err| err.to_string())?;
    if !connect.success() {
        return Err("adb connect to localhost failed".into());
    }
    let status = adb_command()
        .args(["install", "-r"])
        .arg(apk)
        .status()
        .map_err(|err| err.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("adb install failed".into())
    }
}

fn mcp_script() -> PathBuf {
    if let Ok(path) = env::var("AGENTFONE_MCP") {
        return PathBuf::from(path);
    }
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let local = cwd.join("scripts/vm_mcp.py");
    if local.is_file() {
        return local;
    }
    PathBuf::from("scripts/vm_mcp.py")
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        usage();
    }
    let guest = guest_flag(&args);
    match args[0].as_str() {
        "detect" => {
            let host = detect(&guest);
            println!("os={}", host.os);
            println!("arch={}", host.arch);
            println!("guest={guest}");
            println!("accel={}", host.accel);
            println!("vz={}", host.vz);
            println!(
                "qemu={}",
                host.qemu
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "missing".into())
            );
            println!("media={}", media_root().display());
            println!("vz_boot={}", host.vz && vz_can_boot(&host.arch, &guest));
            if let Some(warning) = host.warning {
                println!("warning={warning}");
            }
        }
        "doctor" => {
            let host = detect(&guest);
            let mut fail = false;
            println!("Agentfone host doctor");
            println!("host {} {}", host.os, host.arch);
            if host.os == "macos" && !vz_can_boot(&host.arch, "x86_64") && guest == "x86_64" {
                println!("note  Apple Silicon Virtualization.framework cannot boot the x86_64 Phone image");
                println!("note  use an aarch64 Android 17 guest, or QEMU TCG which will be slow");
            }
            if host.os == "macos" && host.arch == "aarch64" && guest == "aarch64" {
                println!("note  Apple Silicon can boot the ARM64 virt guest with Virtualization.framework EFI");
                println!(
                    "note  prepare media with python3 native/lineage24/prepare_arm64.py --download"
                );
            }
            match &host.qemu {
                Some(bin) => println!(
                    "ok  qemu {}",
                    qemu_version(bin).unwrap_or_else(|| bin.display().to_string())
                ),
                None => {
                    println!("missing  qemu-system for {guest}");
                    if !(host.os == "macos" && vz_can_boot(&host.arch, &guest)) {
                        fail = true;
                    }
                }
            }
            let media = media_root();
            if media.is_dir() {
                println!("ok  media root {}", media.display());
            } else {
                println!("missing  media root {}", media.display());
            }
            if host.os == "windows" {
                println!("accel  {}", host.accel);
                if host.accel != "whpx" {
                    println!("note  WHPX needs Windows Hypervisor Platform:");
                    println!(
                        "note  DISM /online /Enable-Feature /FeatureName:HypervisorPlatform /All"
                    );
                    println!("note  reboot after enabling the feature");
                }
            }
            if let Some(warning) = host.warning {
                println!("warning  {warning}");
            }
            if fail {
                process::exit(1);
            }
        }
        "qemu-args" | "print-args" => match plan(&guest, &launch_from(&args)) {
            Ok((host, qemu_args)) => {
                if args[0] == "print-args" {
                    println!("{}", host.qemu.unwrap().display());
                    for arg in qemu_args {
                        println!("{arg}");
                    }
                } else {
                    print!("{}", host.qemu.unwrap().display());
                    for arg in qemu_args {
                        print!(" {arg}");
                    }
                    println!();
                }
            }
            Err(err) => {
                eprintln!("{err}");
                process::exit(1);
            }
        },
        "run" => {
            let host = detect(&guest);
            if host.os == "macos"
                && vz_can_boot(&host.arch, &guest)
                && env::var("GW_FORCE_QEMU").ok().as_deref() != Some("1")
            {
                eprintln!("On this Mac the supported interactive path is Agentfone Phone.app (Virtualization.framework).");
                eprintln!("Set GW_FORCE_QEMU=1 to launch the shared QEMU backend instead.");
                process::exit(3);
            }
            let mut launch = launch_from(&args);
            if env::var_os("AGENTFONE_APPS").is_some() {
                launch.adb = true;
            }
            match plan(&guest, &launch) {
                Ok((host, qemu_args)) => {
                    let bin = host.qemu.expect("qemu");
                    let mut child = match Command::new(bin).args(qemu_args).spawn() {
                        Ok(child) => child,
                        Err(err) => {
                            eprintln!("failed to start QEMU: {err}");
                            process::exit(1);
                        }
                    };
                    if env::var_os("AGENTFONE_APPS").is_some() {
                        if let Err(err) = sync_shared_apps() {
                            eprintln!("app sync: {err}");
                        }
                    }
                    match child.wait() {
                        Ok(code) => process::exit(code.code().unwrap_or(1)),
                        Err(err) => {
                            eprintln!("QEMU wait failed: {err}");
                            process::exit(1);
                        }
                    }
                }
                Err(err) => {
                    eprintln!("{err}");
                    process::exit(1);
                }
            }
        }
        "write-usb" => {
            if args.len() < 3 {
                usage();
            }
            let monitor = args.get(3).map(Path::new);
            if let Err(err) =
                gawai_apk::write_usb(Path::new(&args[1]), Path::new(&args[2]), monitor)
            {
                eprintln!("{err}");
                process::exit(1);
            }
        }
        "sync-apps" => {
            if let Err(err) = sync_shared_apps() {
                eprintln!("{err}");
                process::exit(1);
            }
        }
        "install" => {
            let Some(apk) = args.get(1) else { usage() };
            match adb_install(Path::new(apk)) {
                Ok(()) => {}
                Err(err) => {
                    eprintln!("{err}");
                    process::exit(1);
                }
            }
        }
        "logcat" => {
            let status = adb_command().args(["logcat", "-v", "threadtime"]).status();
            match status {
                Ok(code) => process::exit(code.code().unwrap_or(1)),
                Err(err) => {
                    eprintln!("logcat failed: {err}");
                    process::exit(1);
                }
            }
        }
        "mcp" => {
            let script = mcp_script();
            let status = Command::new("python3").arg(&script).status();
            match status {
                Ok(code) => process::exit(code.code().unwrap_or(1)),
                Err(err) => {
                    eprintln!("mcp failed: {err}");
                    process::exit(1);
                }
            }
        }
        "smoke" => {
            let host = detect(&guest);
            if let Some(warning) = &host.warning {
                eprintln!("warning: {warning}");
            }
            let Some(bin) = host.qemu else {
                eprintln!("qemu missing");
                process::exit(1);
            };
            let mut child = Command::new(&bin)
                .args([
                    "-machine",
                    if guest == "aarch64" {
                        "virt,accel=tcg"
                    } else {
                        "q35,accel=tcg"
                    },
                    "-cpu",
                    "max",
                    "-nodefaults",
                    "-display",
                    "none",
                    "-nic",
                    "none",
                    "-serial",
                    "none",
                    "-monitor",
                    "none",
                    "-S",
                ])
                .stdin(process::Stdio::null())
                .stdout(process::Stdio::null())
                .stderr(process::Stdio::piped())
                .spawn();
            match child {
                Ok(ref mut proc) => {
                    std::thread::sleep(std::time::Duration::from_millis(400));
                    let _ = proc.kill();
                    let _ = proc.wait();
                    println!("qemu smoke started and stopped ({})", bin.display());
                }
                Err(err) => {
                    eprintln!("qemu smoke failed: {err}");
                    process::exit(1);
                }
            }
        }
        _ => usage(),
    }
}
