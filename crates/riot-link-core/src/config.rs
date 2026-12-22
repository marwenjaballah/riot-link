use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Application metadata, directory paths, and Riot Games file mappings.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub app_data_dir: PathBuf,
    pub profiles_dir: PathBuf,
    pub settings_file: PathBuf,
    pub logs_dir: PathBuf,
    pub riot_local_dir: PathBuf,
}

impl AppPaths {
    /// Resolve default Windows paths (`%APPDATA%\RiotLink` and `%LOCALAPPDATA%\Riot Games`).
    pub fn default_windows() -> Self {
        let appdata = env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let local_appdata = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));

        let app_data_dir = appdata.join("RiotLink");
        Self {
            profiles_dir: app_data_dir.join("profiles"),
            settings_file: app_data_dir.join("settings.json"),
            logs_dir: app_data_dir.join("logs"),
            app_data_dir,
            riot_local_dir: local_appdata.join("Riot Games"),
        }
    }

    /// Create a custom `AppPaths` (primarily for isolated unit/integration tests).
    pub fn with_roots(app_data_dir: PathBuf, riot_local_dir: PathBuf) -> Self {
        Self {
            profiles_dir: app_data_dir.join("profiles"),
            settings_file: app_data_dir.join("settings.json"),
            logs_dir: app_data_dir.join("logs"),
            app_data_dir,
            riot_local_dir,
        }
    }

    pub fn riot_client_config_dir(&self) -> PathBuf {
        self.riot_local_dir.join("Riot Client").join("Config")
    }

    pub fn riot_client_lockfile(&self) -> PathBuf {
        self.riot_client_config_dir().join("lockfile")
    }

    pub fn riot_private_settings(&self) -> PathBuf {
        self.riot_local_dir
            .join("Riot Client")
            .join("Data")
            .join("RiotGamesPrivateSettings.yaml")
    }

    pub fn ensure_directories(&self) -> std::io::Result<()> {
        fs::create_dir_all(&self.app_data_dir)?;
        fs::create_dir_all(&self.profiles_dir)?;
        fs::create_dir_all(&self.logs_dir)?;
        Ok(())
    }
}

pub struct Config;

impl Config {
    pub const APP_NAME: &'static str = "Riot Link";
    pub const APP_VERSION: &'static str = env!("CARGO_PKG_VERSION");
    pub const AUTHOR_NAME: &'static str = "Marwen Jaballah";
    pub const AUTHOR_GITHUB: &'static str = "https://github.com/marwenjaballah";
    pub const GITHUB_REPO: &'static str = "marwenjaballah/riot-link";
    pub const GITHUB_RELEASES_URL: &'static str =
        "https://github.com/marwenjaballah/riot-link/releases";
    pub const GITHUB_API_LATEST_RELEASE: &'static str =
        "https://api.github.com/repos/marwenjaballah/riot-link/releases/latest";

    /// Files relative to `%LOCALAPPDATA%\Riot Games` backed up & swapped per account.
    pub const SESSION_FILES: &'static [&'static str] = &[
        "Riot Client/Data/RiotGamesPrivateSettings.yaml",
        "Riot Client/Config/RiotClientSettings.yaml",
        "League of Legends/Data/RiotGamesPrivateSettings.yaml",
        "League of Legends/Config/RiotClientSettings.yaml",
        "VALORANT/Data/RiotGamesPrivateSettings.yaml",
        "VALORANT/Config/RiotClientSettings.yaml",
        "Teamfight Tactics/Data/RiotGamesPrivateSettings.yaml",
        "Teamfight Tactics/Config/RiotClientSettings.yaml",
    ];

    /// Directories relative to `%LOCALAPPDATA%\Riot Games` backed up & swapped per account.
    pub const SESSION_DIRS: &'static [&'static str] = &["Riot Client/Data/Sessions"];

    /// Riot Client launcher processes (UI/Services only — NEVER game binaries).
    pub const RIOT_CLIENT_PROCESSES: &'static [&'static str] = &[
        "RiotClientServices.exe",
        "RiotClientUx.exe",
        "RiotClientUxRender.exe",
        "Riot Client.exe",
    ];

    /// Protected live game processes (switching is blocked while any of these run).
    pub const GAME_PROCESS_NAMES: &'static [(&'static str, &'static str)] = &[
        ("League of Legends.exe", "League of Legends"),
        ("VALORANT-Win64-Shipping.exe", "VALORANT"),
        ("VALORANT.exe", "VALORANT"),
    ];

    /// Dynamically locate `RiotClientServices.exe` on Windows:
    /// 1. Check Windows Uninstall Registry (`Riot Game riot_client.live` / `Riot Client`)
    /// 2. Check common drive paths (`C:`, `D:`, `E:`, `F:`, `G:`)
    pub fn find_riot_client_path() -> Option<PathBuf> {
        #[cfg(windows)]
        {
            if let Some(found) = find_riot_client_from_registry() {
                return Some(found);
            }
        }

        let common_subpaths = [
            "Riot Games/Riot Client/RiotClientServices.exe",
            "Program Files/Riot Games/Riot Client/RiotClientServices.exe",
            "Program Files (x86)/Riot Games/Riot Client/RiotClientServices.exe",
            "Games/Riot Games/Riot Client/RiotClientServices.exe",
        ];

        for drive in ['C', 'D', 'E', 'F', 'G'] {
            for sub in &common_subpaths {
                let candidate = Path::new(&format!("{drive}:\\")).join(sub);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }

        None
    }
}

#[cfg(windows)]
fn find_riot_client_from_registry() -> Option<PathBuf> {
    use winreg::enums::*;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let subkeys = [
        (
            &hkcu,
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Riot Game riot_client.live",
        ),
        (
            &hklm,
            r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Riot Game riot_client.live",
        ),
        (
            &hklm,
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Riot Client",
        ),
    ];

    for (root, path) in subkeys {
        if let Ok(key) = root.open_subkey_with_flags(path, KEY_READ) {
            if let Ok(install_loc) = key.get_value::<String, _>("InstallLocation") {
                let candidate = PathBuf::from(install_loc.trim().trim_matches('"'))
                    .join("RiotClientServices.exe");
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
            if let Ok(uninstall_str) = key.get_value::<String, _>("UninstallString") {
                if let Some(first_part) = uninstall_str.split(".exe").next() {
                    let exe = PathBuf::from(format!("{}.exe", first_part.trim().trim_matches('"')));
                    if let Some(parent) = exe.parent() {
                        let candidate = parent.join("RiotClientServices.exe");
                        if candidate.is_file() {
                            return Some(candidate);
                        }
                    }
                }
            }
        }
    }

    None
}
