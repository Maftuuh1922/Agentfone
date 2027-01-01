//! Once-a-day release check and atomic binary swap.
use crate::fetch;
use crate::launcher::data_dir;
use crate::sha256::{hex, sha256_file};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const API: &str = "https://api.github.com/repos/Maftuuh1922/Agentfone/releases/latest";

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub sha256: String,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn updates_enabled() -> bool {
    match fs::read_to_string(data_dir().join("settings")) {
        Ok(text) => !text.lines().any(|line| line.trim() == "updates=off"),
        Err(_) => true,
    }
}

pub fn set_updates(enabled: bool) {
    let dir = data_dir();
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(
        dir.join("settings"),
        if enabled {
            "updates=on\n"
        } else {
            "updates=off\n"
        },
    );
}

pub fn due() -> bool {
    if !updates_enabled() {
        return false;
    }
    let Ok(text) = fs::read_to_string(data_dir().join("update-stamp")) else {
        return true;
    };
    let Ok(prev) = text.trim().parse::<u64>() else {
        return true;
    };
    now().saturating_sub(prev) >= 86_400
}

fn mark_checked() {
    let dir = data_dir();
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(dir.join("update-stamp"), format!("{}\n", now()));
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn check(force: bool) -> Result<Option<Release>, String> {
    if !force && !due() {
        return Ok(None);
    }
    let api = std::env::var("AGENTFONE_RELEASE_API").unwrap_or_else(|_| API.into());
    let body = match fetch::get_for(&api, 1 << 20, 4) {
        Ok(body) => body,
        Err(_) => {
            // Offline or no release yet. Do not block launch.
            if !force {
                mark_checked();
            }
            return Ok(None);
        }
    };
    if !force {
        mark_checked();
    }
    let value: serde_json::Value =
        serde_json::from_slice(&body).map_err(|_| "rilis bukan JSON".to_string())?;
    let tag = value
        .get("tag_name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "tag rilis tidak ada".to_string())?;
    let version = tag.trim_start_matches('v').to_owned();
    if !newer(&version, current_version()) {
        return Ok(None);
    }
    let want = asset_name();
    let assets = value
        .get("assets")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "aset rilis tidak ada".to_string())?;
    let mut url = None;
    let mut sums_url = None;
    for asset in assets {
        let name = asset.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let download = asset
            .get("browser_download_url")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if name == want {
            url = Some(download.to_owned());
        }
        if name == "SHA256SUMS" {
            sums_url = Some(download.to_owned());
        }
    }
    let url = url.ok_or_else(|| format!("aset {want} tidak ada"))?;
    let sums_url = sums_url.ok_or_else(|| "SHA256SUMS tidak ada".to_string())?;
    if !fetch::allowed(&url) || !fetch::allowed(&sums_url) {
        return Err("alamat rilis ditolak".into());
    }
    let sums = fetch::get(&sums_url, 1 << 16)?;
    let sums = String::from_utf8(sums).map_err(|_| "SHA256SUMS bukan teks".to_string())?;
    let sha256 = sums
        .lines()
        .find_map(|line| {
            let mut parts = line.split_whitespace();
            let digest = parts.next()?;
            let name = parts.next()?.trim_start_matches('*');
            (name == want && digest.len() == 64).then(|| digest.to_ascii_lowercase())
        })
        .ok_or_else(|| format!("SHA256SUMS tidak memuat {want}"))?;
    Ok(Some(Release {
        version,
        url,
        sha256,
    }))
}

pub fn asset_name() -> String {
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    if cfg!(target_os = "macos") {
        format!("agentfone-macos-{arch}")
    } else if cfg!(windows) {
        format!("agentfone-windows-{arch}.exe")
    } else {
        format!("agentfone-linux-{arch}")
    }
}

pub fn newer(candidate: &str, current: &str) -> bool {
    parse_semver(candidate) > parse_semver(current)
}

fn parse_semver(text: &str) -> (u64, u64, u64) {
    let mut parts = text.split('.');
    let n = |part: Option<&str>| {
        part.and_then(|s| {
            s.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse()
                .ok()
        })
        .unwrap_or(0)
    };
    (n(parts.next()), n(parts.next()), n(parts.next()))
}

pub fn apply(release: &Release) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = data_dir().join("update");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let staged = dir.join("agentfone.new");
    let _ = fs::remove_file(&staged);
    let progress = fetch::Progress::new(0);
    // Size is checked after download against the digest. Allow a generous cap.
    download_asset(&release.url, &staged, &release.sha256, &progress)?;
    swap(&exe, &staged)
}

fn download_asset(
    url: &str,
    dest: &Path,
    digest: &str,
    progress: &fetch::Progress,
) -> Result<(), String> {
    if !fetch::allowed(url) {
        return Err("alamat unduhan ditolak".into());
    }
    let mut cmd = std::process::Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    cmd.args(["-q", "-fsSL", "--max-time", "600", "-o"]);
    cmd.arg(dest);
    if url.starts_with("https://") {
        cmd.args(["--proto", "=https", "--proto-redir", "=https"]);
    }
    let status = cmd.arg(url).status().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("unduhan pembaruan gagal".into());
    }
    let got = sha256_file(dest).ok_or_else(|| "sha256 gagal".to_string())?;
    if hex(&got) != digest {
        let _ = fs::remove_file(dest);
        return Err("sha256 pembaruan tidak cocok".into());
    }
    let _ = progress;
    Ok(())
}

pub fn swap(exe: &Path, staged: &Path) -> Result<PathBuf, String> {
    let prev = previous_path(exe);
    let _ = fs::remove_file(&prev);
    fs::rename(exe, &prev).map_err(|e| format!("tidak bisa menyimpan versi lama: {e}"))?;
    if let Err(e) = fs::rename(staged, exe) {
        let _ = fs::rename(&prev, exe);
        return Err(format!("tidak bisa memasang versi baru: {e}"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(exe, fs::Permissions::from_mode(0o755));
    }
    Ok(prev)
}

pub fn rollback() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let prev = previous_path(&exe);
    if !prev.is_file() {
        return Err("tidak ada versi sebelumnya".into());
    }
    let tmp = exe.with_extension("rollback-tmp");
    fs::rename(&exe, &tmp).map_err(|e| e.to_string())?;
    if let Err(e) = fs::rename(&prev, &exe) {
        let _ = fs::rename(&tmp, &exe);
        return Err(e.to_string());
    }
    let _ = fs::rename(&tmp, &prev);
    Ok(())
}

fn previous_path(exe: &Path) -> PathBuf {
    let mut name = exe
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_else(|| "agentfone".into());
    name.push(".prev");
    exe.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_orders_releases() {
        assert!(newer("0.1.1", "0.1.0"));
        assert!(newer("0.2.0", "0.1.9"));
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("0.1.0", "0.2.0"));
    }
}
