use thiserror::Error;

#[derive(Debug, Error)]
pub enum RiotLinkError {
    #[error("No active Riot session found. Please open Riot Client, sign in with 'Stay signed in' checked, and try again.")]
    NoActiveSession,

    #[error("Account profile '{0}' not found.")]
    AccountNotFound(String),

    #[error("Account profile files are missing for '{0}'.")]
    ProfileFilesMissing(String),

    #[error("A live game ({0}) is currently running. Close the match before switching accounts.")]
    GameRunning(String),

    #[error("RiotClientServices.exe not found{0}")]
    RiotClientNotFound(String),

    #[error("Session swap failed and was safely rolled back: {0}")]
    SwapRolledBack(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("YAML parsing error: {0}")]
    Yaml(#[from] serde_yaml::Error),

    #[error("ZIP archive error: {0}")]
    Zip(#[from] zip::result::ZipError),
}

pub type Result<T> = std::result::Result<T, RiotLinkError>;
