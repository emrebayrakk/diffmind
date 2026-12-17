use serde::Serialize;

/// Application-wide error type. Messages are user-facing and must never contain secrets.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Not found: {0}")]
    NotFound(String),
    #[error("Invalid input: {0}")]
    Invalid(String),
    #[error("Authentication failed: {0}")]
    Auth(String),
    #[error("Permission denied: {0}")]
    Forbidden(String),
    #[error("Rate limited by {provider}; retry after {retry_after_secs}s")]
    RateLimited { provider: String, retry_after_secs: u64 },
    #[error("Remote service error ({status}): {message}")]
    Remote { status: u16, message: String },
    #[error("Network error: {0}")]
    Network(String),
    #[error("AI provider error: {0}")]
    Ai(String),
    #[error("AI response could not be parsed: {0}")]
    AiOutput(String),
    #[error("Process error: {0}")]
    Process(String),
    #[error("Operation timed out after {0}s")]
    Timeout(u64),
    #[error("Operation cancelled")]
    Cancelled,
    #[error("Privacy policy blocked this operation: {0}")]
    Privacy(String),
    #[error("Credential store error: {0}")]
    Vault(String),
    #[error("Database error: {0}")]
    Database(String),
    #[error("Git error: {0}")]
    Git(String),
    #[error("Stale request: {0}")]
    Stale(String),
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, AppError>;

impl AppError {
    pub fn kind(&self) -> &'static str {
        match self {
            AppError::NotFound(_) => "not_found",
            AppError::Invalid(_) => "invalid",
            AppError::Auth(_) => "auth",
            AppError::Forbidden(_) => "forbidden",
            AppError::RateLimited { .. } => "rate_limited",
            AppError::Remote { .. } => "remote",
            AppError::Network(_) => "network",
            AppError::Ai(_) => "ai",
            AppError::AiOutput(_) => "ai_output",
            AppError::Process(_) => "process",
            AppError::Timeout(_) => "timeout",
            AppError::Cancelled => "cancelled",
            AppError::Privacy(_) => "privacy",
            AppError::Vault(_) => "vault",
            AppError::Database(_) => "database",
            AppError::Git(_) => "git",
            AppError::Stale(_) => "stale",
            AppError::Other(_) => "other",
        }
    }

    /// User-facing message in the current UI language, with secrets redacted.
    pub fn localized(&self) -> String {
        crate::security::redact::redact(&crate::i18n::localize_current(&self.to_string()))
    }

    /// Whether a retry of the same operation may succeed.
    pub fn is_transient(&self) -> bool {
        matches!(
            self,
            AppError::RateLimited { .. } | AppError::Network(_) | AppError::Timeout(_)
        ) || matches!(self, AppError::Remote { status, .. } if *status >= 500)
    }
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut st = s.serialize_struct("AppError", 2)?;
        st.serialize_field("kind", self.kind())?;
        st.serialize_field("message", &self.localized())?;
        st.end()
    }
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        match e {
            sqlx::Error::RowNotFound => AppError::NotFound("record".into()),
            other => AppError::Database(other.to_string()),
        }
    }
}
impl From<sqlx::migrate::MigrateError> for AppError {
    fn from(e: sqlx::migrate::MigrateError) -> Self {
        AppError::Database(e.to_string())
    }
}
impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::Invalid(format!("JSON: {e}"))
    }
}
impl From<reqwest::Error> for AppError {
    fn from(e: reqwest::Error) -> Self {
        if e.is_timeout() {
            AppError::Timeout(0)
        } else {
            // reqwest errors may contain URLs; we never put secrets in URLs, but redact anyway.
            AppError::Network(crate::security::redact::redact(&e.to_string()))
        }
    }
}
impl From<git2::Error> for AppError {
    fn from(e: git2::Error) -> Self {
        AppError::Git(e.message().to_string())
    }
}
impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        AppError::Other(format!("I/O: {e}"))
    }
}
impl From<keyring::Error> for AppError {
    fn from(e: keyring::Error) -> Self {
        AppError::Vault(e.to_string())
    }
}
