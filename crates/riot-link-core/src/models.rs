use chrono::Local;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

fn default_tag() -> String {
    "Main".to_string()
}

fn default_color() -> String {
    "#ff4655".to_string()
}

fn default_game() -> String {
    "riot_client".to_string()
}

fn default_created_at() -> String {
    Local::now().format("%Y-%m-%dT%H:%M:%S%.6f").to_string()
}

fn default_true() -> bool {
    true
}

fn default_theme_mode() -> String {
    "dark".to_string()
}

/// Account profile persisted in `%APPDATA%\RiotLink\profiles\<id>\profile.json`.
/// Field names and defaults are 100% compatible with Riot Link v0.x (Python).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccountProfile {
    #[serde(default = "generate_uuid")]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub username_hint: String,
    #[serde(default)]
    pub sub_id: Option<String>,
    #[serde(default = "default_tag")]
    pub tag: String,
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default = "default_game")]
    pub preferred_game: String,
    #[serde(default = "default_created_at")]
    pub created_at: String,
    #[serde(default)]
    pub last_used: Option<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub needs_reauth: bool,
    #[serde(default)]
    pub is_pinned: bool,
}

fn generate_uuid() -> String {
    Uuid::new_v4().to_string()
}

impl AccountProfile {
    pub fn new(
        name: impl Into<String>,
        tag: impl Into<String>,
        color: impl Into<String>,
        preferred_game: impl Into<String>,
        username_hint: impl Into<String>,
        sub_id: Option<String>,
        notes: impl Into<String>,
    ) -> Self {
        Self {
            id: generate_uuid(),
            name: name.into(),
            username_hint: username_hint.into(),
            sub_id,
            tag: tag.into(),
            color: color.into(),
            preferred_game: preferred_game.into(),
            created_at: default_created_at(),
            last_used: None,
            notes: notes.into(),
            needs_reauth: false,
            is_pinned: false,
        }
    }

    pub fn mark_used(&mut self) {
        self.last_used = Some(Local::now().format("%Y-%m-%dT%H:%M:%S%.6f").to_string());
    }
}

/// Application settings persisted in `%APPDATA%\RiotLink\settings.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppSettings {
    #[serde(default)]
    pub riot_client_path: Option<String>,
    #[serde(default = "default_true")]
    pub auto_launch: bool,
    #[serde(default = "default_game")]
    pub default_game: String,
    #[serde(default)]
    pub close_after_launch: bool,
    #[serde(default)]
    pub start_with_windows: bool,
    #[serde(default = "default_true")]
    pub start_minimized: bool,
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            riot_client_path: None,
            auto_launch: true,
            default_game: default_game(),
            close_after_launch: false,
            start_with_windows: false,
            start_minimized: true,
            theme_mode: default_theme_mode(),
        }
    }
}
