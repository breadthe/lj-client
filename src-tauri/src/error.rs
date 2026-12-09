use serde::{Serialize, Serializer};

/// Errors returned by Tauri commands. Serialized to the frontend as a plain message string.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// Bad input from the user; the message is shown as-is in the UI.
    #[error("{0}")]
    Invalid(String),
    #[error("You're not connected to LaraJobs. Connect your account in Settings.")]
    NotConnected,
    /// The access token was refused; it may only have expired.
    #[error("LaraJobs refused the sign-in token.")]
    Unauthorized,
    #[error("LaraJobs asked the app to wait {0} seconds before the next call.")]
    RateLimited(u64),
    #[error("Network problem: {0}")]
    Network(String),
    #[error("LaraJobs said: {0}")]
    Server(String),
    #[error("Keychain problem: {0}")]
    Keychain(String),
    #[error("Database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

impl From<reqwest::Error> for AppError {
    fn from(e: reqwest::Error) -> Self {
        AppError::Network(e.without_url().to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::Server(format!("unreadable response ({e})"))
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
