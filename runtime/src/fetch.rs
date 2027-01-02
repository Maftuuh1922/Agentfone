//! HTTPS downloads through the system curl. Loopback HTTP is allowed for tests.
use crate::sha256::{hex, sha256_file};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    thread,
    time::Duration,
};

pub struct Progress {
    pub done: AtomicU64,
    pub total: u64,
    pub cancel: AtomicBool,
}

impl Progress {
    pub fn new(total: u64) -> Self {
        Self {
            done: AtomicU64::new(0),
            total,
            cancel: AtomicBool::new(false),
        }
    }
    pub fn percent(&self) -> u64 {
        if self.total == 0 {
            return 0;
        }
        (self.done.load(Ordering::Relaxed) * 100 / self.total).min(100)
    }
}

pub fn allowed(url: &str) -> bool {
    if url.starts_with("https://") {
        return true;
    }
    url.starts_with("http://127.0.0.1:")
        || url.starts_with("http://localhost:")
        || url.starts_with("http://[::1]:")
}

pub fn get(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    get_for(url, limit, 60)
}

pub fn get_for(url: &str, limit: u64, seconds: u64) -> Result<Vec<u8>, String> {
    if !allowed(url) {
        return Err("alamat unduhan ditolak".into());
    }
    let mut cmd = curl();
    cmd.args([
        "-q",
        "-fsSL",
        "--max-time",
        &seconds.to_string(),
        "--max-filesize",
        &limit.to_string(),
    ]);
    proto(&mut cmd, url);
    cmd.arg(url);
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("unduhan gagal".into());
    }
    if out.stdout.len() as u64 > limit {
        return Err("unduhan terlalu besar".into());
    }
    Ok(out.stdout)
}

pub fn download(
    url: &str,
    dest: &Path,
    size: u64,
    digest: &str,
    progress: &Progress,
) -> Result<(), String> {
    if !allowed(url) {
        return Err("alamat unduhan ditolak".into());
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let partial = dest.with_extension("partial");
    if dest.is_file() && check(dest, size, digest).is_ok() {
        progress.done.store(size, Ordering::Relaxed);
        return Ok(());
    }
    let mut child = {
        let mut cmd = curl();
        cmd.args([
            "-q",
            "-fL",
            "--retry",
            "0",
            "--max-time",
            "7200",
            "--max-filesize",
            &size.to_string(),
            "-C",
            "-",
            "-o",
        ]);
        cmd.arg(&partial);
        proto(&mut cmd, url);
        cmd.arg(url);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        cmd.spawn().map_err(|e| format!("curl: {e}"))?
    };
    loop {
        if progress.cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("dibatalkan".into());
        }
        if let Ok(meta) = fs::metadata(&partial) {
            progress.done.store(meta.len().min(size), Ordering::Relaxed);
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return Err("unduhan gagal".into());
                }
                break;
            }
            Ok(None) => thread::sleep(Duration::from_millis(80)),
            Err(e) => return Err(e.to_string()),
        }
    }
    check(&partial, size, digest)?;
    fs::rename(&partial, dest).map_err(|e| e.to_string())?;
    progress.done.store(size, Ordering::Relaxed);
    Ok(())
}

pub fn check(path: &Path, size: u64, digest: &str) -> Result<(), String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() != size {
        return Err(format!("ukuran tidak cocok: {}", path.display()));
    }
    let got = sha256_file(path).ok_or_else(|| "sha256 gagal".to_string())?;
    if hex(&got) != digest.trim().to_ascii_lowercase() {
        return Err(format!("sha256 tidak cocok: {}", path.display()));
    }
    Ok(())
}

fn curl() -> Command {
    if cfg!(windows) {
        Command::new("curl.exe")
    } else {
        Command::new("curl")
    }
}

fn proto(cmd: &mut Command, url: &str) {
    if url.starts_with("https://") {
        cmd.args(["--proto", "=https", "--proto-redir", "=https"]);
    }
}

pub fn concat(parts: &[std::path::PathBuf], dest: &Path) -> Result<(), String> {
    let tmp = dest.with_extension("join");
    let mut out = fs::File::create(&tmp).map_err(|e| e.to_string())?;
    for part in parts {
        let mut input = fs::File::open(part).map_err(|e| e.to_string())?;
        let mut buf = [0u8; 65536];
        loop {
            let n = input.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        }
    }
    drop(out);
    fs::rename(&tmp, dest).map_err(|e| e.to_string())
}
