use serde::Serialize;

/// One error type crosses every core seam. Tauri maps it to a serializable `{ code, message }`.
#[derive(Debug, thiserror::Error)]
pub enum NexoraError {
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("database migration failed: {0}")]
    Migration(String),
    #[error("file system error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("validation failed: {0}")]
    Validation(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("permission denied: {0}")]
    PermissionDenied(String),
    #[error("platform adapter error: {0}")]
    Adapter(String),
    #[error("game launch failed: {0}")]
    Launch(String),
    #[error("process detection failed: {0}")]
    Process(String),
    #[error("cloud sync failed: {0}")]
    Sync(String),
    #[error("authentication failed: {0}")]
    Auth(String),
    #[error("extension error: {0}")]
    Extension(String),
    #[error("not supported: {0}")]
    Unsupported(String),
    #[error("internal error: {0}")]
    Internal(String),
}

impl NexoraError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Database(_) | Self::Migration(_) => "DATABASE",
            Self::Io(_) => "IO",
            Self::Serialization(_) => "SERIALIZATION",
            Self::Validation(_) => "VALIDATION",
            Self::NotFound(_) => "NOT_FOUND",
            Self::Conflict(_) => "CONFLICT",
            Self::PermissionDenied(_) => "PERMISSION_DENIED",
            Self::Adapter(_) => "ADAPTER",
            Self::Launch(_) => "LAUNCH",
            Self::Process(_) => "PROCESS",
            Self::Sync(_) => "SYNC",
            Self::Auth(_) => "AUTH",
            Self::Extension(_) => "EXTENSION",
            Self::Unsupported(_) => "UNSUPPORTED",
            Self::Internal(_) => "INTERNAL",
        }
    }

    pub fn message(&self) -> String {
        self.to_string()
    }
}

impl Serialize for NexoraError {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct;
        let mut state = serializer.serialize_struct("NexoraError", 2)?;
        state.serialize_field("code", self.code())?;
        state.serialize_field("message", &self.message())?;
        state.end()
    }
}

pub type Result<T> = std::result::Result<T, NexoraError>;
