use serde::{Deserialize, Serialize};

use crate::error::{NexoraError, Result};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AuthTokens {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: String,
    pub expires_in: i64,
    /// Unix epoch seconds at which the access token should be refreshed.
    #[serde(default)]
    pub expires_at: i64,
    pub user_id: String,
    pub device_id: String,
}

/// Tokens are opaque to the core. Production storage is the operating system credential vault.
pub trait TokenStore: Send + Sync {
    fn load(&self) -> Result<Option<AuthTokens>>;
    fn save(&self, tokens: &AuthTokens) -> Result<()>;
    fn clear(&self) -> Result<()>;
}

const SERVICE: &str = "com.quadton.nexora";
const ACCOUNT: &str = "cloud-session";

/// Uses Keychain on macOS, Credential Manager on Windows, and the kernel keyring on Linux.
/// The Linux kernel keyring may not survive a reboot; users sign in again when it is cleared.
pub struct KeyringTokenStore;

impl KeyringTokenStore {
    fn entry() -> Result<keyring::Entry> {
        keyring::Entry::new(SERVICE, ACCOUNT)
            .map_err(|e| NexoraError::Auth(format!("secure token storage is unavailable: {e}")))
    }
}

impl TokenStore for KeyringTokenStore {
    fn load(&self) -> Result<Option<AuthTokens>> {
        match Self::entry()?.get_password() {
            Ok(raw) => {
                let tokens = serde_json::from_str(&raw)?;
                Ok(Some(tokens))
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(NexoraError::Auth(format!("cannot read secure token storage: {e}"))),
        }
    }

    fn save(&self, tokens: &AuthTokens) -> Result<()> {
        let raw = serde_json::to_string(tokens)?;
        Self::entry()?
            .set_password(&raw)
            .map_err(|e| NexoraError::Auth(format!("cannot write secure token storage: {e}")))
    }

    fn clear(&self) -> Result<()> {
        match Self::entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(NexoraError::Auth(format!("cannot clear secure token storage: {e}"))),
        }
    }
}

/// Explicit in-memory token store for tests and browser-only previews. Never used by the desktop app.
#[derive(Default)]
pub struct MemoryTokenStore {
    inner: std::sync::Mutex<Option<AuthTokens>>,
}

impl TokenStore for MemoryTokenStore {
    fn load(&self) -> Result<Option<AuthTokens>> {
        Ok(self.inner.lock().map_err(|_| NexoraError::Internal("token lock poisoned".into()))?.clone())
    }

    fn save(&self, tokens: &AuthTokens) -> Result<()> {
        *self.inner.lock().map_err(|_| NexoraError::Internal("token lock poisoned".into()))? = Some(tokens.clone());
        Ok(())
    }

    fn clear(&self) -> Result<()> {
        *self.inner.lock().map_err(|_| NexoraError::Internal("token lock poisoned".into()))? = None;
        Ok(())
    }
}
