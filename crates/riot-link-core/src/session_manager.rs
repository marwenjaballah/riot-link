use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::Serialize;
use serde_yaml::Value as YamlValue;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::autostart::{is_autostart_enabled, is_autostart_minimized, set_autostart};
use crate::config::{AppPaths, Config};
use crate::error::{Result, RiotLinkError};
use crate::models::{AccountProfile, AppSettings};
use crate::process_manager::ProcessManager;

#[derive(Debug, Clone, Default)]
struct ActiveSessionCache {
    mtime_ns: u128,
    size: u64,
    has_session: bool,
    sub_id: Option<String>,
    username_hint: String,
}

#[derive(Debug, Clone)]
pub struct ActiveSessionInfo {
    pub has_session: bool,
    pub sub_id: Option<String>,
    pub username_hint: String,
}

fn write_json_atomic<T: Serialize>(filepath: &Path, data: &T) -> Result<()> {
    if let Some(parent) = filepath.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_name = format!(
        "{}.tmp",
        filepath
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("data")
    );
    let tmp_path = filepath.with_file_name(tmp_name);
    let json = serde_json::to_string_pretty(data)?;
    fs::write(&tmp_path, json)?;
    fs::rename(&tmp_path, filepath)?;
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    if !src.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else if file_type.is_file() {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn parse_session_yaml(yaml_path: &Path) -> ActiveSessionInfo {
    let Ok(content) = fs::read_to_string(yaml_path) else {
        return ActiveSessionInfo {
            has_session: false,
            sub_id: None,
            username_hint: String::new(),
        };
    };

    let Ok(YamlValue::Mapping(root)) = serde_yaml::from_str::<YamlValue>(&content) else {
        return ActiveSessionInfo {
            has_session: false,
            sub_id: None,
            username_hint: String::new(),
        };
    };

    let mut has_session = false;

    if let Some(YamlValue::Mapping(riot_login)) = root.get(YamlValue::String("riot-login".into()))
    {
        if let Some(persist) = riot_login.get(YamlValue::String("persist".into())) {
            if !persist.is_null() {
                has_session = true;
            }
        }
    }

    let mut id_token_str: Option<&str> = None;
    if let Some(YamlValue::Mapping(psl)) = root.get(YamlValue::String("psl".into())) {
        if let Some(YamlValue::Mapping(auth)) = psl.get(YamlValue::String("authorization".into())) {
            if let Some(riot_client) = auth.get(YamlValue::String("riot-client".into())) {
                if !riot_client.is_null() {
                    has_session = true;
                }
                if let Some(YamlValue::Mapping(rc_map)) = Some(riot_client) {
                    if let Some(YamlValue::String(tok)) =
                        rc_map.get(YamlValue::String("id_token".into()))
                    {
                        id_token_str = Some(tok.as_str());
                    }
                }
            }
        }
    }

    if let Some(YamlValue::Mapping(rso)) = root.get(YamlValue::String("rso-authenticator".into())) {
        for (k, _) in rso {
            if k.as_str() != Some("tdid") {
                has_session = true;
                break;
            }
        }
    }

    let mut sub_id = None;
    let mut username_hint = String::new();

    if let Some(token) = id_token_str {
        let parts: Vec<&str> = token.split('.').collect();
        if parts.len() >= 2 {
            // URL_SAFE_NO_PAD tolerates missing '=' padding; strip any trailing '=' just in case
            let b64 = parts[1].trim_end_matches('=');
            if let Ok(decoded) = URL_SAFE_NO_PAD.decode(b64) {
                if let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&decoded) {
                    sub_id = payload
                        .get("sub")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());

                    if let Some(acct) = payload.get("acct").and_then(|v| v.as_object()) {
                        let game_name = acct.get("game_name").and_then(|v| v.as_str());
                        let tag_line = acct.get("tag_line").and_then(|v| v.as_str());
                        match (game_name, tag_line) {
                            (Some(g), Some(t)) if !g.is_empty() && !t.is_empty() => {
                                username_hint = format!("{g}#{t}");
                            }
                            (Some(g), _) if !g.is_empty() => {
                                username_hint = g.to_string();
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    }

    ActiveSessionInfo {
        has_session,
        sub_id,
        username_hint,
    }
}

pub struct SessionManager {
    pub paths: AppPaths,
    pub settings: AppSettings,
    active_cache: ActiveSessionCache,
    sub_cache: HashMap<(PathBuf, u128, u64), Option<String>>,
}

impl SessionManager {
    pub fn new() -> Result<Self> {
        Self::with_paths(AppPaths::default_windows(), true)
    }

    /// Construct a `SessionManager` with custom paths (useful for isolated tests).
    pub fn with_paths(paths: AppPaths, sync_os: bool) -> Result<Self> {
        paths.ensure_directories()?;
        let mut mgr = Self {
            paths,
            settings: AppSettings::default(),
            active_cache: ActiveSessionCache::default(),
            sub_cache: HashMap::new(),
        };
        mgr.settings = mgr.load_settings(sync_os)?;
        Ok(mgr)
    }

    pub fn load_settings(&mut self, sync_os: bool) -> Result<AppSettings> {
        let mut settings = if self.paths.settings_file.is_file() {
            let content = fs::read_to_string(&self.paths.settings_file)?;
            serde_json::from_str::<AppSettings>(&content).unwrap_or_default()
        } else {
            AppSettings::default()
        };

        if sync_os {
            if is_autostart_enabled() {
                settings.start_with_windows = true;
                settings.start_minimized = is_autostart_minimized();
            } else {
                settings.start_with_windows = false;
            }

            if settings.riot_client_path.is_none() {
                if let Some(detected) = Config::find_riot_client_path() {
                    settings.riot_client_path = Some(detected.to_string_lossy().to_string());
                }
            }
        }

        self.save_settings(&settings, sync_os)?;
        Ok(settings)
    }

    pub fn save_settings(&mut self, settings: &AppSettings, sync_os: bool) -> Result<()> {
        self.settings = settings.clone();
        write_json_atomic(&self.paths.settings_file, settings)?;
        if sync_os {
            set_autostart(settings.start_with_windows, settings.start_minimized);
        }
        Ok(())
    }

    pub fn get_account_dir(&self, account_id: &str) -> PathBuf {
        self.paths.profiles_dir.join(account_id)
    }

    pub fn invalidate_session_cache(&mut self) {
        self.active_cache = ActiveSessionCache::default();
    }

    pub fn get_accounts(&self) -> Vec<AccountProfile> {
        let mut accounts = Vec::new();
        let Ok(entries) = fs::read_dir(&self.paths.profiles_dir) else {
            return accounts;
        };

        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let meta_file = path.join("profile.json");
                if meta_file.is_file() {
                    if let Ok(content) = fs::read_to_string(&meta_file) {
                        if let Ok(acc) = serde_json::from_str::<AccountProfile>(&content) {
                            accounts.push(acc);
                        }
                    }
                }
            }
        }

        // Sort: Pinned accounts first, then most recently used / created
        accounts.sort_by(|a, b| {
            let pin_cmp = b.is_pinned.cmp(&a.is_pinned);
            if pin_cmp != std::cmp::Ordering::Equal {
                return pin_cmp;
            }
            let a_ts = a.last_used.as_deref().unwrap_or(&a.created_at);
            let b_ts = b.last_used.as_deref().unwrap_or(&b.created_at);
            b_ts.cmp(a_ts)
        });

        accounts
    }

    pub fn get_account(&self, account_id: &str) -> Option<AccountProfile> {
        let meta_file = self.get_account_dir(account_id).join("profile.json");
        let content = fs::read_to_string(meta_file).ok()?;
        serde_json::from_str(&content).ok()
    }

    pub fn update_account_metadata(&self, account: &AccountProfile) -> Result<()> {
        let meta_file = self.get_account_dir(&account.id).join("profile.json");
        if !meta_file.is_file() {
            return Err(RiotLinkError::AccountNotFound(account.id.clone()));
        }
        write_json_atomic(&meta_file, account)
    }

    pub fn toggle_pin_account(&self, account_id: &str) -> Result<bool> {
        let mut account = self
            .get_account(account_id)
            .ok_or_else(|| RiotLinkError::AccountNotFound(account_id.to_string()))?;
        account.is_pinned = !account.is_pinned;
        self.update_account_metadata(&account)?;
        Ok(account.is_pinned)
    }

    pub fn mark_account_reauth(&self, account_id: &str, needs_reauth: bool) -> Result<()> {
        if let Some(mut account) = self.get_account(account_id) {
            account.needs_reauth = needs_reauth;
            self.update_account_metadata(&account)?;
        }
        Ok(())
    }

    pub fn get_active_session_info(&mut self) -> ActiveSessionInfo {
        let main_settings = self.paths.riot_private_settings();
        if !main_settings.is_file() {
            self.active_cache = ActiveSessionCache::default();
            return ActiveSessionInfo {
                has_session: false,
                sub_id: None,
                username_hint: String::new(),
            };
        }

        let Ok(meta) = fs::metadata(&main_settings) else {
            return ActiveSessionInfo {
                has_session: self.active_cache.has_session,
                sub_id: self.active_cache.sub_id.clone(),
                username_hint: self.active_cache.username_hint.clone(),
            };
        };

        let size = meta.len();
        let mtime_ns = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);

        if mtime_ns == self.active_cache.mtime_ns && size == self.active_cache.size {
            return ActiveSessionInfo {
                has_session: self.active_cache.has_session,
                sub_id: self.active_cache.sub_id.clone(),
                username_hint: self.active_cache.username_hint.clone(),
            };
        }

        let info = parse_session_yaml(&main_settings);
        self.active_cache = ActiveSessionCache {
            mtime_ns,
            size,
            has_session: info.has_session,
            sub_id: info.sub_id.clone(),
            username_hint: info.username_hint.clone(),
        };
        info
    }

    pub fn has_active_riot_session(&mut self) -> bool {
        self.get_active_session_info().has_session
    }

    pub fn extract_session_username_hint(&mut self) -> String {
        self.get_active_session_info().username_hint
    }

    pub fn get_account_sub_id(&mut self, yaml_path: &Path) -> Option<String> {
        if !yaml_path.is_file() {
            return None;
        }
        let meta = fs::metadata(yaml_path).ok()?;
        let size = meta.len();
        let mtime_ns = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);

        let key = (yaml_path.to_path_buf(), mtime_ns, size);
        if let Some(cached) = self.sub_cache.get(&key) {
            return cached.clone();
        }

        let info = parse_session_yaml(yaml_path);
        self.sub_cache.insert(key, info.sub_id.clone());
        info.sub_id
    }

    pub fn get_active_account_id(&mut self) -> Option<String> {
        let info = self.get_active_session_info();
        if !info.has_session {
            return None;
        }
        let cur_sub = info.sub_id?;

        let accounts = self.get_accounts();
        for mut account in accounts {
            if account.needs_reauth {
                continue;
            }
            if let Some(ref sub) = account.sub_id {
                if sub == &cur_sub {
                    return Some(account.id);
                }
                continue;
            }

            let saved_file = self
                .get_account_dir(&account.id)
                .join("files")
                .join("Riot Client")
                .join("Data")
                .join("RiotGamesPrivateSettings.yaml");
            if let Some(sub) = self.get_account_sub_id(&saved_file) {
                account.sub_id = Some(sub.clone());
                let _ = self.update_account_metadata(&account);
                if sub == cur_sub {
                    return Some(account.id);
                }
            }
        }

        None
    }

    fn snapshot_current_files(&self, files_dir: &Path) -> Result<()> {
        fs::create_dir_all(files_dir)?;
        for rel_file in Config::SESSION_FILES {
            let src = self.paths.riot_local_dir.join(rel_file);
            if src.is_file() {
                let dst = files_dir.join(rel_file);
                if let Some(parent) = dst.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(&src, &dst)?;
            }
        }
        for rel_dir in Config::SESSION_DIRS {
            let src_dir = self.paths.riot_local_dir.join(rel_dir);
            if src_dir.is_dir() {
                let dst_dir = files_dir.join(rel_dir);
                if dst_dir.exists() {
                    let _ = fs::remove_dir_all(&dst_dir);
                }
                copy_dir_recursive(&src_dir, &dst_dir)?;
            }
        }
        Ok(())
    }

    pub fn save_current_account(
        &mut self,
        name: impl Into<String>,
        tag: impl Into<String>,
        color: impl Into<String>,
        preferred_game: impl Into<String>,
        username_hint: impl Into<String>,
        notes: impl Into<String>,
    ) -> Result<AccountProfile> {
        let info = self.get_active_session_info();
        if !info.has_session {
            return Err(RiotLinkError::NoActiveSession);
        }

        let hint_input = username_hint.into();
        let final_hint = if hint_input.is_empty() {
            info.username_hint
        } else {
            hint_input
        };

        let mut account = AccountProfile::new(
            name,
            tag,
            color,
            preferred_game,
            final_hint,
            info.sub_id,
            notes,
        );
        account.mark_used();

        let profile_dir = self.get_account_dir(&account.id);
        let files_dir = profile_dir.join("files");
        self.snapshot_current_files(&files_dir)?;
        write_json_atomic(&profile_dir.join("profile.json"), &account)?;

        Ok(account)
    }

    pub fn update_account_session(&mut self, account_id: &str) -> Result<AccountProfile> {
        let info = self.get_active_session_info();
        if !info.has_session {
            return Err(RiotLinkError::NoActiveSession);
        }

        let profile_dir = self.get_account_dir(account_id);
        if !profile_dir.is_dir() {
            return Err(RiotLinkError::AccountNotFound(account_id.to_string()));
        }

        self.snapshot_current_files(&profile_dir.join("files"))?;

        let mut account = self
            .get_account(account_id)
            .ok_or_else(|| RiotLinkError::AccountNotFound(account_id.to_string()))?;
        account.mark_used();
        account.needs_reauth = false;
        if let Some(sub) = info.sub_id {
            account.sub_id = Some(sub);
        }
        if account.username_hint.is_empty() && !info.username_hint.is_empty() {
            account.username_hint = info.username_hint;
        }
        write_json_atomic(&profile_dir.join("profile.json"), &account)?;
        Ok(account)
    }

    pub fn delete_account(&self, account_id: &str) -> Result<()> {
        let profile_dir = self.get_account_dir(account_id);
        if profile_dir.is_dir() {
            fs::remove_dir_all(profile_dir)?;
        }
        Ok(())
    }

    /// Atomically swap Riot Client session & settings to `account_id` with rollback protection.
    pub fn switch_to_account(
        &mut self,
        account_id: &str,
        auto_launch: Option<bool>,
    ) -> Result<()> {
        let running_games = ProcessManager::get_running_games();
        if !running_games.is_empty() {
            return Err(RiotLinkError::GameRunning(running_games.join(", ")));
        }

        let profile_dir = self.get_account_dir(account_id);
        let files_dir = profile_dir.join("files");
        let meta_file = profile_dir.join("profile.json");
        if !files_dir.is_dir() || !meta_file.is_file() {
            return Err(RiotLinkError::ProfileFilesMissing(account_id.to_string()));
        }

        let mut account: AccountProfile = serde_json::from_str(&fs::read_to_string(&meta_file)?)?;

        if ProcessManager::is_riot_running(&self.paths) {
            ProcessManager::close_riot_client_launcher(&self.paths, Duration::from_secs(4));
        }

        let backup_dir = self.paths.app_data_dir.join(".session_swap_backup");
        if backup_dir.exists() {
            let _ = fs::remove_dir_all(&backup_dir);
        }
        fs::create_dir_all(&backup_dir)?;

        let swap_result: std::io::Result<()> = (|| {
            // 1. Backup current Riot files
            for rel_file in Config::SESSION_FILES {
                let src = self.paths.riot_local_dir.join(rel_file);
                if src.is_file() {
                    let dst = backup_dir.join(rel_file);
                    if let Some(parent) = dst.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::copy(&src, &dst)?;
                }
            }
            for rel_dir in Config::SESSION_DIRS {
                let src = self.paths.riot_local_dir.join(rel_dir);
                if src.is_dir() {
                    copy_dir_recursive(&src, &backup_dir.join(rel_dir))?;
                }
            }

            // 2. Clear active files
            for rel_file in Config::SESSION_FILES {
                let target = self.paths.riot_local_dir.join(rel_file);
                if target.is_file() {
                    let _ = fs::remove_file(&target);
                }
            }
            for rel_dir in Config::SESSION_DIRS {
                let target = self.paths.riot_local_dir.join(rel_dir);
                if target.is_dir() {
                    let _ = fs::remove_dir_all(&target);
                }
            }

            // 3. Copy target account's files into %LOCALAPPDATA%\Riot Games
            for rel_file in Config::SESSION_FILES {
                let src = files_dir.join(rel_file);
                if src.is_file() {
                    let dst = self.paths.riot_local_dir.join(rel_file);
                    if let Some(parent) = dst.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::copy(&src, &dst)?;
                }
            }
            for rel_dir in Config::SESSION_DIRS {
                let src = files_dir.join(rel_dir);
                if src.is_dir() {
                    copy_dir_recursive(&src, &self.paths.riot_local_dir.join(rel_dir))?;
                }
            }
            Ok(())
        })();

        if let Err(err) = swap_result {
            // Rollback
            for rel_file in Config::SESSION_FILES {
                let bak = backup_dir.join(rel_file);
                if bak.is_file() {
                    let dst = self.paths.riot_local_dir.join(rel_file);
                    if let Some(parent) = dst.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    let _ = fs::copy(&bak, &dst);
                }
            }
            for rel_dir in Config::SESSION_DIRS {
                let bak = backup_dir.join(rel_dir);
                if bak.is_dir() {
                    let _ = copy_dir_recursive(&bak, &self.paths.riot_local_dir.join(rel_dir));
                }
            }
            let _ = fs::remove_dir_all(&backup_dir);
            return Err(RiotLinkError::SwapRolledBack(err.to_string()));
        }

        let _ = fs::remove_dir_all(&backup_dir);

        account.mark_used();
        self.invalidate_session_cache();
        write_json_atomic(&meta_file, &account)?;

        let should_launch = auto_launch.unwrap_or(self.settings.auto_launch);
        if should_launch {
            let mut exe_path = self
                .settings
                .riot_client_path
                .as_deref()
                .map(PathBuf::from)
                .unwrap_or_default();

            if !exe_path.is_file() {
                if let Some(detected) = Config::find_riot_client_path() {
                    exe_path = detected;
                    let mut updated = self.settings.clone();
                    updated.riot_client_path = Some(exe_path.to_string_lossy().to_string());
                    let _ = self.save_settings(&updated, true);
                }
            }

            if exe_path.is_file() {
                ProcessManager::launch(&exe_path)?;
            }
        }

        Ok(())
    }

    pub fn prepare_new_login(&mut self) -> Result<bool> {
        let running_games = ProcessManager::get_running_games();
        if !running_games.is_empty() {
            return Err(RiotLinkError::GameRunning(running_games.join(", ")));
        }

        ProcessManager::close_riot_client_launcher(&self.paths, Duration::from_secs(4));

        for rel_file in Config::SESSION_FILES {
            let target = self.paths.riot_local_dir.join(rel_file);
            if target.is_file() {
                let _ = fs::remove_file(&target);
            }
        }
        for rel_dir in Config::SESSION_DIRS {
            let target = self.paths.riot_local_dir.join(rel_dir);
            if target.is_dir() {
                let _ = fs::remove_dir_all(&target);
            }
        }

        self.invalidate_session_cache();

        let exe_path = self
            .settings
            .riot_client_path
            .as_deref()
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .or_else(Config::find_riot_client_path);

        if let Some(path) = exe_path {
            ProcessManager::launch(&path)?;
            return Ok(true);
        }
        Ok(false)
    }

    pub fn export_accounts(&self, dest_zip: &Path) -> Result<usize> {
        let file = File::create(dest_zip)?;
        let mut zip = ZipWriter::new(file);
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        let mut count = 0usize;
        if self.paths.profiles_dir.is_dir() {
            for entry in fs::read_dir(&self.paths.profiles_dir)? {
                let entry = entry?;
                let profile_path = entry.path();
                if profile_path.is_dir() && profile_path.join("profile.json").is_file() {
                    count += 1;
                    add_dir_to_zip(&mut zip, &profile_path, &self.paths.app_data_dir, options)?;
                }
            }
        }

        if self.paths.settings_file.is_file() {
            zip.start_file("settings.json", options)?;
            let mut f = File::open(&self.paths.settings_file)?;
            let mut buf = Vec::new();
            f.read_to_end(&mut buf)?;
            zip.write_all(&buf)?;
        }

        zip.finish()?;
        Ok(count)
    }

    pub fn import_accounts(&mut self, source_zip: &Path) -> Result<usize> {
        let file = File::open(source_zip)?;
        let mut archive = ZipArchive::new(file)?;
        let mut imported_count = 0usize;

        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            let name = entry.name().to_string();

            // Strict path traversal guard
            if name.contains("..") || name.starts_with('/') || name.starts_with('\\') {
                continue;
            }
            if entry.is_dir() {
                continue;
            }

            if name.starts_with("profiles/") && name.ends_with("profile.json") {
                imported_count += 1;
            }

            let target = self.paths.app_data_dir.join(&name);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = File::create(target)?;
            std::io::copy(&mut entry, &mut out)?;
        }

        self.invalidate_session_cache();
        Ok(imported_count)
    }
}

fn add_dir_to_zip<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    dir: &Path,
    base: &Path,
    options: SimpleFileOptions,
) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            add_dir_to_zip(zip, &path, base, options)?;
        } else if path.is_file() {
            let rel = path
                .strip_prefix(base)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            zip.start_file(rel, options)?;
            let mut f = File::open(&path)?;
            let mut buf = Vec::new();
            f.read_to_end(&mut buf)?;
            zip.write_all(&buf)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_test_paths(label: &str) -> AppPaths {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("riot_link_test_{label}_{nanos}"));
        let app_data = root.join("appdata");
        let riot_local = root.join("riot_local");
        fs::create_dir_all(&app_data).unwrap();
        fs::create_dir_all(&riot_local).unwrap();
        AppPaths::with_roots(app_data, riot_local)
    }

    fn write_sample_riot_yaml(riot_local: &Path, sub: &str, game_name: &str, tag: &str) {
        let payload = serde_json::json!({
            "sub": sub,
            "acct": { "game_name": game_name, "tag_line": tag }
        });
        let b64 = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&payload).unwrap());
        let jwt = format!("eyJhbGciOiJSUzI1NiJ9.{b64}.sig");
        let yaml = format!(
            "riot-login:\n  persist: true\npsl:\n  authorization:\n    riot-client:\n      id_token: \"{jwt}\"\n"
        );
        let target = riot_local
            .join("Riot Client")
            .join("Data")
            .join("RiotGamesPrivateSettings.yaml");
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, yaml).unwrap();
    }

    #[test]
    fn save_switch_reimport_and_export_roundtrip() {
        let paths = temp_test_paths("roundtrip");
        let mut mgr = SessionManager::with_paths(paths.clone(), false).unwrap();

        assert!(!mgr.has_active_riot_session());

        // Account A active
        write_sample_riot_yaml(&paths.riot_local_dir, "sub-aaa-111", "Viconee", "EUW");
        let lol_cfg = paths
            .riot_local_dir
            .join("League of Legends/Config/RiotClientSettings.yaml");
        fs::create_dir_all(lol_cfg.parent().unwrap()).unwrap();
        fs::write(&lol_cfg, "setting: accountA\n").unwrap();

        assert!(mgr.has_active_riot_session());
        let acc_a = mgr
            .save_current_account("Main", "Main", "#ff4655", "riot_client", "", "Primary")
            .unwrap();
        assert_eq!(acc_a.username_hint, "Viconee#EUW");
        assert_eq!(acc_a.sub_id.as_deref(), Some("sub-aaa-111"));
        assert_eq!(mgr.get_active_account_id().as_deref(), Some(acc_a.id.as_str()));

        // Account B active
        write_sample_riot_yaml(&paths.riot_local_dir, "sub-bbb-222", "Vico", "NA1");
        fs::write(&lol_cfg, "setting: accountB\n").unwrap();
        mgr.invalidate_session_cache();

        let acc_b = mgr
            .save_current_account("Alt", "Alt", "#0ac8b9", "riot_client", "", "")
            .unwrap();
        assert_eq!(mgr.get_active_account_id().as_deref(), Some(acc_b.id.as_str()));

        // Switch back to Account A without launching Riot Client
        mgr.switch_to_account(&acc_a.id, Some(false)).unwrap();
        assert_eq!(mgr.get_active_account_id().as_deref(), Some(acc_a.id.as_str()));
        assert_eq!(fs::read_to_string(&lol_cfg).unwrap(), "setting: accountA\n");

        // Re-import updated settings for Account A
        fs::write(&lol_cfg, "setting: accountA_updated\n").unwrap();
        mgr.update_account_session(&acc_a.id).unwrap();
        let saved_lol = mgr
            .get_account_dir(&acc_a.id)
            .join("files/League of Legends/Config/RiotClientSettings.yaml");
        assert_eq!(
            fs::read_to_string(saved_lol).unwrap(),
            "setting: accountA_updated\n"
        );

        // Export & import into fresh manager
        let zip_path = paths.app_data_dir.parent().unwrap().join("backup.zip");
        let exported = mgr.export_accounts(&zip_path).unwrap();
        assert_eq!(exported, 2);

        let paths2 = temp_test_paths("import");
        let mut mgr2 = SessionManager::with_paths(paths2.clone(), false).unwrap();
        let imported = mgr2.import_accounts(&zip_path).unwrap();
        assert_eq!(imported, 2);
        assert_eq!(mgr2.get_accounts().len(), 2);

        let _ = fs::remove_dir_all(paths.app_data_dir.parent().unwrap());
        let _ = fs::remove_dir_all(paths2.app_data_dir.parent().unwrap());
    }
}
