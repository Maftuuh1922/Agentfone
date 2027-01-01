//! VM image manifest, download, and local install state.
use crate::ed25519;
use crate::fetch::{self, Progress};
use crate::launcher::data_dir;
use crate::sha256::parse_hex;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

/// Ed25519 public key for `vm-manifest.json`. The private key is not in the repository.
pub const MANIFEST_KEY: [u8; 32] = [
    0xc3, 0xb4, 0xf3, 0x5a, 0xed, 0x29, 0x28, 0xb9, 0xf9, 0x7f, 0xe7, 0x23, 0x30, 0x2b, 0x2e, 0xaf,
    0xc0, 0x99, 0xd2, 0x31, 0x3a, 0x5f, 0x52, 0x91, 0x90, 0x37, 0x7c, 0x42, 0x00, 0x68, 0xe7, 0xd1,
];

const MANIFEST_URL: &str =
    "https://github.com/Maftuuh1922/Agentfone/releases/latest/download/vm-manifest.json";
const SIG_URL: &str =
    "https://github.com/Maftuuh1922/Agentfone/releases/latest/download/vm-manifest.json.sig";

/// Planned x86_64 image size from the two pinned Lineage parts in prepare.py.
/// Shown only when the release manifest is not published yet.
pub const PLANNED_SIZE: u64 = 1_428_571_136 + 1_428_571_136;

#[derive(Clone, Debug)]
pub struct Part {
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug)]
pub struct Image {
    pub version: String,
    pub size: u64,
    pub sha256: String,
    pub parts: Vec<Part>,
}

pub fn arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    }
}

pub fn root() -> PathBuf {
    data_dir().join("vm")
}

pub fn installed_version() -> Option<String> {
    let text = fs::read_to_string(root().join("current")).ok()?;
    let version = text.trim();
    if version.is_empty() {
        None
    } else {
        Some(version.to_owned())
    }
}

pub fn image_path(version: &str) -> PathBuf {
    root().join(version).join("image")
}

pub fn image_ready() -> bool {
    let Some(version) = installed_version() else {
        return false;
    };
    let path = image_path(&version);
    let Ok(meta) = fs::metadata(&path) else {
        return false;
    };
    meta.is_file() && meta.len() > 0
}

pub fn manifest_urls() -> (String, String) {
    if let Ok(base) = std::env::var("AGENTFONE_VM_BASE") {
        let base = base.trim_end_matches('/').to_owned();
        return (
            format!("{base}/vm-manifest.json"),
            format!("{base}/vm-manifest.json.sig"),
        );
    }
    (MANIFEST_URL.into(), SIG_URL.into())
}

pub fn pinned_key() -> [u8; 32] {
    if let Ok(text) = std::env::var("AGENTFONE_MANIFEST_KEY") {
        if let Some(bytes) = parse_hex(&text) {
            if let Ok(key) = <[u8; 32]>::try_from(bytes) {
                return key;
            }
        }
    }
    MANIFEST_KEY
}

pub fn fetch_manifest() -> Result<Image, String> {
    let (manifest_url, sig_url) = manifest_urls();
    let body = fetch::get(&manifest_url, 1 << 20)?;
    let sig = fetch::get(&sig_url, 128)?;
    let sig: [u8; 64] = sig
        .try_into()
        .map_err(|_| "tanda tangan manifest tidak lengkap".to_string())?;
    if !ed25519::verify(&pinned_key(), &body, &sig) {
        return Err("tanda tangan manifest ditolak".into());
    }
    parse_manifest(&body)
}

pub fn parse_manifest(body: &[u8]) -> Result<Image, String> {
    let value: serde_json::Value =
        serde_json::from_slice(body).map_err(|_| "manifest bukan JSON".to_string())?;
    if value.get("format").and_then(|v| v.as_u64()) != Some(1) {
        return Err("format manifest tidak dikenal".into());
    }
    let version = value
        .get("version")
        .and_then(|v| v.as_str())
        .filter(|s| safe_version(s))
        .ok_or_else(|| "versi manifest tidak sah".to_string())?
        .to_owned();
    let arch = value
        .get("arches")
        .and_then(|v| v.get(arch()))
        .ok_or_else(|| format!("manifest tidak memuat {}", arch()))?;
    let size = arch
        .get("size")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| "ukuran gambar tidak ada".to_string())?;
    let sha256 = arch
        .get("sha256")
        .and_then(|v| v.as_str())
        .filter(|s| s.len() == 64)
        .ok_or_else(|| "sha256 gambar tidak ada".to_string())?
        .to_ascii_lowercase();
    let parts = arch
        .get("parts")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "daftar bagian tidak ada".to_string())?;
    if parts.is_empty() {
        return Err("daftar bagian kosong".into());
    }
    let mut parsed = Vec::new();
    let mut total = 0u64;
    for part in parts {
        let url = part
            .get("url")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "url bagian tidak ada".to_string())?
            .to_owned();
        if !fetch::allowed(&url) {
            return Err("url bagian ditolak".into());
        }
        let part_size = part
            .get("size")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| "ukuran bagian tidak ada".to_string())?;
        let digest = part
            .get("sha256")
            .and_then(|v| v.as_str())
            .filter(|s| s.len() == 64)
            .ok_or_else(|| "sha256 bagian tidak ada".to_string())?
            .to_ascii_lowercase();
        total = total.saturating_add(part_size);
        parsed.push(Part {
            url,
            size: part_size,
            sha256: digest,
        });
    }
    if total != size {
        return Err("jumlah ukuran bagian tidak sama dengan gambar".into());
    }
    Ok(Image {
        version,
        size,
        sha256,
        parts: parsed,
    })
}

fn safe_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() < 80
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

pub fn install(progress: &Arc<Progress>) -> Result<PathBuf, String> {
    let image = fetch_manifest()?;
    install_image(&image, progress)
}

pub fn install_image(image: &Image, progress: &Arc<Progress>) -> Result<PathBuf, String> {
    let dir = root().join(&image.version);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut paths = Vec::new();
    let mut done_before = 0u64;
    for (i, part) in image.parts.iter().enumerate() {
        if progress.cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("dibatalkan".into());
        }
        let dest = dir.join(format!("part-{i}"));
        let part_progress = Progress::new(part.size);
        download_part(part, &dest, progress, done_before, &part_progress)?;
        done_before += part.size;
        paths.push(dest);
    }
    let dest = image_path(&image.version);
    if paths.len() == 1 {
        fs::rename(&paths[0], &dest).map_err(|e| e.to_string())?;
    } else {
        fetch::concat(&paths, &dest)?;
    }
    fetch::check(&dest, image.size, &image.sha256)?;
    fs::write(root().join("current"), format!("{}\n", image.version)).map_err(|e| e.to_string())?;
    fs::write(
        dir.join("image.sha256"),
        format!("{}  image\n", image.sha256),
    )
    .map_err(|e| e.to_string())?;
    progress
        .done
        .store(image.size, std::sync::atomic::Ordering::Relaxed);
    Ok(dest)
}

fn download_part(
    part: &Part,
    dest: &Path,
    shared: &Progress,
    done_before: u64,
    part_progress: &Progress,
) -> Result<(), String> {
    let url = part.url.clone();
    let dest = dest.to_path_buf();
    let size = part.size;
    let digest = part.sha256.clone();
    // The download helper owns its own progress. Poll it into the shared counter.
    std::thread::scope(|scope| {
        let handle = scope.spawn(|| fetch::download(&url, &dest, size, &digest, part_progress));
        while !handle.is_finished() {
            if shared.cancel.load(std::sync::atomic::Ordering::Relaxed) {
                part_progress
                    .cancel
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
            let got = part_progress
                .done
                .load(std::sync::atomic::Ordering::Relaxed);
            shared
                .done
                .store(done_before + got, std::sync::atomic::Ordering::Relaxed);
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
        handle
            .join()
            .unwrap_or_else(|_| Err("unduhan terputus".into()))
    })
}

pub fn remove() -> Result<(), String> {
    let dir = root();
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn status_text() -> String {
    let version = installed_version().unwrap_or_else(|| "-".into());
    let image = if image_ready() { "ada" } else { "belum" };
    let engine = if crate::launcher::vm_binary().is_some() {
        "ada"
    } else {
        "belum"
    };
    format!(
        "versi {version}\ngambar {image}\npeluncur {engine}\narsitektur {}",
        arch()
    )
}

pub fn needs_download(manifest_version: &str) -> bool {
    !matches!(installed_version(), Some(current) if current == manifest_version && image_ready())
}

pub fn format_size(bytes: u64) -> String {
    let mut digits = bytes.to_string();
    let mut out = String::new();
    while digits.len() > 3 {
        let split = digits.len() - 3;
        out = format!(".{}{}", &digits[split..], out);
        digits.truncate(split);
    }
    format!("{digits}{out} bita")
}
