use serde::Serialize;

/// One error type crosses every core seam. Tauri maps it to a serializable `{ code, message }`.
#[derive(Debug, thiserror::Error)]
pub enum NexoraError {
    #[error("Could not save your data. {0}")]
    Database(#[from] rusqlite::Error),
    #[error("Could not update your saved data. {0}")]
    Migration(String),
    #[error("Could not open a file. {0}")]
    Io(#[from] std::io::Error),
    #[error("Could not read the data. {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("Check this input: {0}")]
    Validation(String),
    #[error("Not found: {0}")]
    NotFound(String),
    #[error("Conflict: {0}")]
    Conflict(String),
    #[error("Permission denied: {0}")]
    PermissionDenied(String),
    #[error("Platform error: {0}")]
    Adapter(String),
    #[error("Could not start the game. {0}")]
    Launch(String),
    #[error("Could not check the game. {0}")]
    Process(String),
    #[error("Could not sync. {0}")]
    Sync(String),
    #[error("Sign-in failed. {0}")]
    Auth(String),
    #[error("Extension error: {0}")]
    Extension(String),
    #[error("Not supported: {0}")]
    Unsupported(String),
    #[error("Something went wrong. {0}")]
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
