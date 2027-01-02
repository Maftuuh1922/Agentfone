//! Command-line library and engine messages. No window required.
use std::{fs, path::PathBuf, process::Command};

fn agentfone() -> Command {
    Command::new(env!("CARGO_BIN_EXE_agentfone"))
}

fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("agentfone-cli-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn vm_engine_says_when_the_vm_is_missing() {
    let home = scratch();
    let out = agentfone()
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env_remove("AGENTFONE_VM")
        .args(["--engine", "vm"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("Gambar VM belum diunduh") || err.contains("Peluncur VM belum terpasang"),
        "{err}"
    );
}

#[test]
fn install_and_apps_use_the_shared_folder() {
    let home = scratch();
    let apk = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/ui.apk");
    if !apk.is_file() {
        return;
    }
    let installed = agentfone()
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .args(["install", apk.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        installed.status.success(),
        "{}",
        String::from_utf8_lossy(&installed.stderr)
    );
    let listed = agentfone()
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .arg("apps")
        .output()
        .unwrap();
    assert!(listed.status.success());
    let text = String::from_utf8_lossy(&listed.stdout);
    assert!(text.contains('\t'), "{text}");
    assert!(home.join(".agentfone/apps").is_dir());
}

#[test]
fn launcher_shot_writes_a_png() {
    let dir = scratch();
    let path = dir.join("launcher.png");
    let out = agentfone()
        .args(["--launcher-shot", path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let bytes = fs::read(&path).unwrap();
    assert!(bytes.starts_with(b"\x89PNG"));
}
