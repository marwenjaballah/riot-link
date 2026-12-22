use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use riot_link_core::Config;

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: String,
    pub notes: String,
    pub download_url: String,
    pub asset_name: String,
    pub checksums_url: String,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

pub fn parse_version(ver: &str) -> (u32, u32, u32) {
    let cleaned = ver
        .trim()
        .trim_start_matches('v')
        .split('-')
        .next()
        .unwrap_or("0.0.0");
    let mut parts = cleaned.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

pub fn check_for_updates() -> Result<Option<ReleaseInfo>, String> {
    let resp: GithubRelease = ureq::get(Config::GITHUB_API_LATEST_RELEASE)
        .set("User-Agent", &format!("RiotLink/{}", Config::APP_VERSION))
        .set("Accept", "application/vnd.github.v3+json")
        .call()
        .map_err(|e| format!("Network error: {e}"))?
        .into_json()
        .map_err(|e| format!("Invalid GitHub response: {e}"))?;

    let remote_ver = parse_version(&resp.tag_name);
    let current_ver = parse_version(Config::APP_VERSION);

    if remote_ver <= current_ver {
        return Ok(None);
    }

    let exe_asset = resp
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("riotlink.exe"))
        .or_else(|| {
            resp.assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
        });

    let checksums_asset = resp
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("checksums.txt"));

    let (Some(exe), Some(chk)) = (exe_asset, checksums_asset) else {
        return Ok(None);
    };

    Ok(Some(ReleaseInfo {
        tag: resp.tag_name.clone(),
        version: resp.tag_name.trim_start_matches('v').to_string(),
        notes: resp
            .body
            .filter(|b| !b.trim().is_empty())
            .or(resp.name)
            .unwrap_or_else(|| "Performance improvements and bug fixes.".to_string()),
        download_url: exe.browser_download_url.clone(),
        asset_name: exe.name.clone(),
        checksums_url: chk.browser_download_url.clone(),
    }))
}

pub fn download_verify_and_replace(release: &ReleaseInfo) -> Result<PathBuf, String> {
    // 1. Fetch expected SHA256
    let checksums_text = ureq::get(&release.checksums_url)
        .set("User-Agent", &format!("RiotLink/{}", Config::APP_VERSION))
        .call()
        .map_err(|e| format!("Failed to fetch checksums.txt: {e}"))?
        .into_string()
        .map_err(|e| format!("Failed to read checksums.txt: {e}"))?;

    let expected_hash = checksums_text
        .lines()
        .find_map(|line| {
            let mut parts = line.split_whitespace();
            let hash = parts.next()?;
            let name = parts.next()?;
            if name.eq_ignore_ascii_case(&release.asset_name) && hash.len() == 64 {
                Some(hash.to_ascii_lowercase())
            } else {
                None
            }
        })
        .ok_or_else(|| format!("No SHA256 entry for {} in checksums.txt", release.asset_name))?;

    // 2. Download binary to temp file
    let tmp_path = std::env::temp_dir().join(format!("riotlink_update_{}.exe", release.version));
    let mut reader = ureq::get(&release.download_url)
        .set("User-Agent", &format!("RiotLink/{}", Config::APP_VERSION))
        .call()
        .map_err(|e| format!("Failed to download update: {e}"))?
        .into_reader();

    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Download read error: {e}"))?;

    // 3. Verify SHA256
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let actual_hash = hex::encode(hasher.finalize());
    if actual_hash != expected_hash {
        return Err(format!(
            "SHA256 mismatch! Expected {expected_hash}, got {actual_hash}"
        ));
    }

    std::fs::write(&tmp_path, &bytes).map_err(|e| format!("Failed to write temp binary: {e}"))?;

    // 4. Atomically replace current executable (no Python/VBS/temp DLL issues!)
    self_replace::self_replace(&tmp_path).map_err(|e| format!("Self-replace failed: {e}"))?;
    let _ = std::fs::remove_file(&tmp_path);

    let exe = std::env::current_exe().map_err(|e| format!("Could not resolve current_exe: {e}"))?;
    Ok(exe)
}

pub fn relaunch_exe(exe: &PathBuf) -> Result<(), String> {
    let mut cmd = Command::new(exe);
    if let Some(parent) = exe.parent() {
        cmd.current_dir(parent);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0000_0008 | 0x0000_0200 | 0x0800_0000);
    }

    cmd.spawn()
        .map_err(|e| format!("Failed to relaunch updated binary: {e}"))?;
    std::process::exit(0);
}
