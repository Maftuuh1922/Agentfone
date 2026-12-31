//! Gawai — Android ringan di Mac Anda.
//!
//! Host native Rust tanpa crate eksternal (AppKit lewat FFI) yang mengemudikan
//! Android Emulator resmi dari Android SDK dalam mode headless.

mod engine;
mod grpc;
mod gui;
mod json;
mod mcp;
mod native_check;

use engine::{adb_booted, console_alive, log_path, Sdk, CONSOLE_PORT};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn usage() -> String {
    format!(
        "Gawai {VERSION} — Android ringan di Mac Anda (host native Rust, tanpa crate eksternal)

Pemakaian:
  gawai [--avd NAMA]        Buka jendela Gawai
  gawai --mcp [--avd NAMA]  Jalankan server MCP (JSON-RPC lewat stdio)
  gawai --check             Tampilkan SDK, AVD, dan status emulator
  gawai --native-check      Diagnostik Android 11 tanpa QEMU (Mac Intel, 35 detik)
  gawai --version           Tampilkan versi
  gawai --help              Tampilkan bantuan ini

Keterangan:
  Tanpa --avd, dipakai AVD 'Android_Ultra_Ringan' (bisa diubah lewat env
  GAWAI_AVD). Bila emulator sudah berjalan di port konsol {CONSOLE_PORT},
  Gawai menempel padanya; bila belum, emulator resmi dijalankan
  headless lalu dimatikan rapi saat jendela ditutup / sesi MCP berakhir.

  server MCP menyediakan tool: status, screenshot, tap, swipe, long_press,
  text, key, rotate, launch_app, list_apps, ui_hierarchy, device_info,
  app_performance, wait_for_app, install_apk.

  Di dalam jendela: klik = ketuk, seret = geser, keyboard = ketik.
  ⌘R putar layar · ⌘S screenshot · ⌘[ kembali · ⌘⇧H home · Esc kembali"
    )
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    NativeCheck,
    Help,
    Version,
    Check(Option<String>),
    Gui(Option<String>),
    Mcp(Option<String>),
}

fn parse_args(args: &[String]) -> Result<Action, String> {
    if args.len() == 1 && args[0] == "--native-check" {
        return Ok(Action::NativeCheck);
    }
    let mut avd: Option<String> = None;
    let mut check = false;
    let mut mcp = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => return Ok(Action::Help),
            "--version" | "-V" => return Ok(Action::Version),
            "--check" => check = true,
            "--mcp" => mcp = true,
            "--avd" => {
                i += 1;
                let name = args
                    .get(i)
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| "--avd butuh nama AVD".to_string())?;
                avd = Some(name.clone());
            }
            other => return Err(format!("argumen tidak dikenal: {other}")),
        }
        i += 1;
    }
    if check && mcp {
        return Err("--check dan --mcp tidak bisa dipakai bersamaan".to_string());
    }
    Ok(if mcp {
        Action::Mcp(avd)
    } else if check {
        Action::Check(avd)
    } else {
        Action::Gui(avd)
    })
}

fn cmd_check(sdk: &Sdk) -> i32 {
    println!("SDK       : {}", sdk.root.display());
    println!(
        "adb       : {} ({})",
        sdk.adb.display(),
        if sdk.adb.is_file() {
            "ada"
        } else {
            "TIDAK ADA"
        }
    );
    println!(
        "emulator  : {} ({})",
        sdk.emulator.display(),
        if sdk.emulator.is_file() {
            "ada"
        } else {
            "TIDAK ADA"
        }
    );
    let mut ok = sdk.adb.is_file() && sdk.emulator.is_file();
    match sdk.list_avds() {
        Ok(avds) => {
            let ada = avds.iter().any(|a| a == &sdk.avd);
            println!(
                "AVD       : {} ({})",
                sdk.avd,
                if ada { "ada" } else { "TIDAK ADA" }
            );
            let lain: Vec<&str> = avds
                .iter()
                .filter(|a| *a != &sdk.avd)
                .map(String::as_str)
                .collect();
            println!(
                "AVD lain  : {}",
                if lain.is_empty() {
                    "(tidak ada)".to_string()
                } else {
                    lain.join(", ")
                }
            );
            ok = ok && ada;
        }
        Err(e) => {
            println!("AVD       : gagal membaca daftar ({e})");
            ok = false;
        }
    }
    let konsol = console_alive();
    println!(
        "Konsol    : {} (127.0.0.1:{CONSOLE_PORT})",
        if konsol { "hidup" } else { "mati" }
    );
    if konsol {
        if let Err(err) = engine::verify_avd(sdk) {
            eprintln!("{err}");
            return 1;
        }
        let boot = adb_booted(sdk);
        println!("Android   : {}", if boot { "siap" } else { "sedang boot" });
    }
    println!("Log       : {}", log_path().display());
    if ok {
        0
    } else {
        1
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let action = match parse_args(&args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("gawai: {e}\n\n{}", usage());
            std::process::exit(2);
        }
    };
    match action {
        Action::NativeCheck => std::process::exit(native_check::run()),
        Action::Help => {
            println!("{}", usage());
        }
        Action::Version => {
            println!("gawai {VERSION}");
        }
        Action::Check(avd) => {
            let sdk = match Sdk::detect(avd) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("gawai: {e}");
                    std::process::exit(1);
                }
            };
            std::process::exit(cmd_check(&sdk));
        }
        Action::Gui(avd) => {
            let sdk = match Sdk::detect(avd) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("gawai: {e}");
                    std::process::exit(1);
                }
            };
            if let Err(e) = gui::run(sdk) {
                eprintln!("gawai: {e}");
                std::process::exit(1);
            }
        }
        Action::Mcp(avd) => {
            if let Err(e) = mcp::run(avd) {
                eprintln!("gawai: {e}");
                std::process::exit(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn argumen_cli() {
        assert_eq!(parse_args(&v(&[])), Ok(Action::Gui(None)));
        assert!(parse_args(&v(&["--native-check"])).is_ok());
        assert!(parse_args(&v(&["--native-check", "--mcp"])).is_err());
        assert_eq!(
            parse_args(&v(&["--avd", "Android_Ringan"])),
            Ok(Action::Gui(Some("Android_Ringan".into())))
        );
        assert_eq!(
            parse_args(&v(&["--check", "--avd", "X"])),
            Ok(Action::Check(Some("X".into())))
        );
        assert_eq!(parse_args(&v(&["--help"])), Ok(Action::Help));
        assert_eq!(parse_args(&v(&["-V"])), Ok(Action::Version));
        assert_eq!(parse_args(&v(&["--mcp"])), Ok(Action::Mcp(None)));
        assert_eq!(
            parse_args(&v(&["--mcp", "--avd", "Android_Ringan"])),
            Ok(Action::Mcp(Some("Android_Ringan".into())))
        );
        assert_eq!(
            parse_args(&v(&["--avd", "X", "--mcp"])),
            Ok(Action::Mcp(Some("X".into())))
        );
        assert!(parse_args(&v(&["--avd"])).is_err());
        assert!(parse_args(&v(&["--avd", "  "])).is_err());
        assert!(parse_args(&v(&["--lain"])).is_err());
        assert!(parse_args(&v(&["--check", "--mcp"])).is_err());
    }
}
