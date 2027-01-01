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
pub struct ImageFile {
    pub name: String,
    pub size: u64,
    pub sha256: String,
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug)]
pub struct Image {
    pub version: String,
    pub size: u64,
    pub files: Vec<ImageFile>,
}

/// Manifest key for this host. Linux boots the virtio disks. The Mac app boots the VZ files.
pub fn host_key() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "mac-arm64",
        ("macos", _) => "mac-x86_64",
        ("windows", "aarch64") => "windows-arm64",
        ("windows", _) => "windows-x86_64",
        (_, "aarch64") => "linux-arm64",
        _ => "linux-x86_64",
    }
}

pub fn required_files() -> &'static [&'static str] {
    match host_key() {
        "mac-x86_64" | "mac-arm64" => &[
            "kernel",
            "preview5/seed.img",
            "preview5/driver.img",
            "preview5/phone-init-v1.img",
            "preview5/phone-vz-v3.iso",
        ],
        "linux-arm64" => &["arm64/vda.img"],
        _ => &[
            "x86_64/vda.img",
            "x86_64/vdb.img",
            "x86_64/efi_vars.fd",
            "x86_64/READY",
        ],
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
    root().join(version)
}

pub fn image_ready() -> bool {
    let Some(version) = installed_version() else {
        return false;
    };
    let dir = image_path(&version);
    if !dir.join("SHA256SUMS").is_file() {
        return false;
    }
    required_files().iter().all(|name| {
        fs::metadata(dir.join(name))
            .map(|meta| meta.is_file() && meta.len() > 0)
            .unwrap_or(false)
    })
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
    if value.get("format").and_then(|v| v.as_u64()) != Some(2) {
        return Err("format manifest tidak dikenal".into());
    }
    let version = value
        .get("version")
        .and_then(|v| v.as_str())
        .filter(|s| safe_version(s))
        .ok_or_else(|| "versi manifest tidak sah".to_string())?
        .to_owned();
    let host = value
        .get("hosts")
        .and_then(|v| v.get(host_key()))
        .ok_or_else(|| format!("manifest tidak memuat {}", host_key()))?;
    let files = host
        .get("files")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "daftar berkas tidak ada".to_string())?;
    if files.is_empty() {
        return Err("daftar berkas kosong".into());
    }
    let mut parsed = Vec::new();
    let mut total = 0u64;
    for file in files {
        let name = file
            .get("name")
            .and_then(|v| v.as_str())
            .filter(|s| safe_name(s))
            .ok_or_else(|| "nama berkas tidak sah".to_string())?
            .to_owned();
        let size = file
            .get("size")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| "ukuran berkas tidak ada".to_string())?;
        let sha256 = file
            .get("sha256")
            .and_then(|v| v.as_str())
            .filter(|s| s.len() == 64)
            .ok_or_else(|| "sha256 berkas tidak ada".to_string())?
            .to_ascii_lowercase();
        let parts = file
            .get("parts")
            .and_then(|v| v.as_array())
            .ok_or_else(|| "daftar bagian tidak ada".to_string())?;
        if parts.is_empty() {
            return Err("daftar bagian kosong".into());
        }
        let mut parsed_parts = Vec::new();
        let mut part_total = 0u64;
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
            part_total = part_total.saturating_add(part_size);
            parsed_parts.push(Part {
                url,
                size: part_size,
                sha256: digest,
            });
        }
        if part_total != size {
            return Err("jumlah ukuran bagian tidak sama dengan berkas".into());
        }
        total = total.saturating_add(size);
        parsed.push(ImageFile {
            name,
            size,
            sha256,
            parts: parsed_parts,
        });
    }
    for need in required_files() {
        if !parsed.iter().any(|file| file.name == *need) {
            return Err(format!("manifest tidak memuat {need}"));
        }
    }
    Ok(Image {
        version,
        size: total,
        files: parsed,
    })
}

fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() < 180
        && !name.starts_with('/')
        && !name.contains('\\')
        && name
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '/'))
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
    let mut done_before = 0u64;
    let mut sums = String::new();
    for (file_index, file) in image.files.iter().enumerate() {
        let mut paths = Vec::new();
        for (i, part) in file.parts.iter().enumerate() {
            if progress.cancel.load(std::sync::atomic::Ordering::Relaxed) {
                return Err("dibatalkan".into());
            }
            let dest = dir.join(format!("part-{file_index}-{i}"));
            let part_progress = Progress::new(part.size);
            download_part(part, &dest, progress, done_before, &part_progress)?;
            done_before += part.size;
            paths.push(dest);
        }
        let dest = dir.join(&file.name);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        if paths.len() == 1 {
            fs::rename(&paths[0], &dest).map_err(|e| e.to_string())?;
        } else {
            fetch::concat(&paths, &dest)?;
            for path in &paths {
                let _ = fs::remove_file(path);
            }
        }
        fetch::check(&dest, file.size, &file.sha256)?;
        sums.push_str(&format!("{}  {}\n", file.sha256, file.name));
    }
    fs::write(dir.join("SHA256SUMS"), sums).map_err(|e| e.to_string())?;
    fs::write(root().join("current"), format!("{}\n", image.version)).map_err(|e| e.to_string())?;
    progress
        .done
        .store(image.size, std::sync::atomic::Ordering::Relaxed);
    Ok(dir)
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
        "versi {version}\ngambar {image}\npeluncur {engine}\nhost {}",
        host_key()
    )
}

pub fn needs_download(manifest_version: &str) -> bool {
    !matches!(installed_version(), Some(current) if current == manifest_version && image_ready())
}

pub fn format_size(bytes: u64) -> String {
    let gib = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    let text = format!("{gib:.1}").replace('.', ",");
    format!("± {text} GB")
}

#[cfg(test)]
mod tests {
    #[test]
    fn planned_size_reads_as_gigabytes() {
        assert_eq!(super::format_size(super::PLANNED_SIZE), "± 2,7 GB");
    }
}
