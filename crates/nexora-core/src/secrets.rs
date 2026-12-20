use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::error::{NexoraError, Result};

/// Raw secret storage. Production uses the operating system credential vault; tests use memory.
pub trait SecretStore: Send + Sync {
    fn read(&self) -> Result<Option<String>>;
    fn write(&self, value: &str) -> Result<()>;
    fn delete(&self) -> Result<()>;
}

const SERVICE: &str = "com.quadton.nexora";

/// Keychain on macOS, Credential Manager on Windows, kernel keyring on Linux.
pub struct KeyringSecretStore {
    service: String,
    account: String,
}

impl KeyringSecretStore {
    pub fn new(account: &str) -> Self {
        Self { service: SERVICE.to_string(), account: account.to_string() }
    }

    fn entry(&self) -> Result<keyring::Entry> {
        keyring::Entry::new(&self.service, &self.account)
            .map_err(|e| NexoraError::Auth(format!("secure credential storage is unavailable: {e}")))
    }
}

impl SecretStore for KeyringSecretStore {
    fn read(&self) -> Result<Option<String>> {
        match self.entry()?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(NexoraError::Auth(format!("cannot read secure credential storage: {e}"))),
        }
    }

    fn write(&self, value: &str) -> Result<()> {
        self.entry()?
            .set_password(value)
            .map_err(|e| NexoraError::Auth(format!("cannot write secure credential storage: {e}")))
    }

    fn delete(&self) -> Result<()> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(NexoraError::Auth(format!("cannot clear secure credential storage: {e}"))),
        }
    }
}

#[derive(Default)]
pub struct MemorySecretStore {
    inner: Mutex<Option<String>>,
}

impl SecretStore for MemorySecretStore {
    fn read(&self) -> Result<Option<String>> {
        Ok(self.inner.lock().map_err(|_| NexoraError::Internal("secret lock poisoned".into()))?.clone())
    }

    fn write(&self, value: &str) -> Result<()> {
        *self.inner.lock().map_err(|_| NexoraError::Internal("secret lock poisoned".into()))? = Some(value.to_string());
        Ok(())
    }

    fn delete(&self) -> Result<()> {
        *self.inner.lock().map_err(|_| NexoraError::Internal("secret lock poisoned".into()))? = None;
        Ok(())
    }
}

/// Steam Web API credentials. Never written to SQLite, logs, activity events, or sync payloads.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SteamCredentials {
    pub api_key: String,
    pub steam_id: String,
}

impl SteamCredentials {
    pub fn validate(&self) -> Result<()> {
        let key = self.api_key.trim();
        let id = self.steam_id.trim();
        if key.is_empty() {
            return Err(NexoraError::Validation(
                "Enter your Steam Web API key. Installed games work without a key.".into(),
            ));
        }
        if key.len() != 32 || !key.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(NexoraError::Validation(
                "Steam Web API keys are 32 letters and numbers. Copy the key again from steamcommunity.com/dev/apikey.".into(),
            ));
        }
        if id.len() != 17 || !id.chars().all(|c| c.is_ascii_digit()) || !id.starts_with("7656119") {
            return Err(NexoraError::Validation(
                "SteamID64 must be the 17-digit number that starts with 7656119. It is in your Steam profile link.".into(),
            ));
        }
        Ok(())
    }

    pub fn normalized(&self) -> Self {
        Self { api_key: self.api_key.trim().to_string(), steam_id: self.steam_id.trim().to_string() }
    }
}

/// Stores and loads Steam Web API credentials through an OS-backed secret store seam.
#[derive(Clone)]
pub struct SteamCredentialVault {
    store: Arc<dyn SecretStore>,
}

impl SteamCredentialVault {
    pub fn new(store: Arc<dyn SecretStore>) -> Self {
        Self { store }
    }

    pub fn load(&self) -> Result<Option<SteamCredentials>> {
        match self.store.read()? {
            Some(raw) => {
                let credentials: SteamCredentials = serde_json::from_str(&raw)
                    .map_err(|_| NexoraError::Auth("stored Steam credentials are unreadable; verify again".into()))?;
                Ok(Some(credentials))
            }
            None => Ok(None),
        }
    }

    /// Saves only after validation. The caller stores credentials after a successful API check.
    pub fn save(&self, credentials: &SteamCredentials) -> Result<()> {
        let normalized = credentials.normalized();
        normalized.validate()?;
        let raw = serde_json::to_string(&normalized)?;
        self.store.write(&raw)
    }

    pub fn clear(&self) -> Result<()> {
        self.store.delete()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vault_round_trips_credentials_in_memory_without_touching_disk() {
        let store = Arc::new(MemorySecretStore::default());
        let vault = SteamCredentialVault::new(store.clone());
        assert!(vault.load().unwrap().is_none());
        let credentials = SteamCredentials { api_key: " 0123456789ABCDEF0123456789ABCDEF ".into(), steam_id: " 76561198000000001 ".into() };
        vault.save(&credentials).unwrap();
        let loaded = vault.load().unwrap().unwrap();
        assert_eq!(loaded.api_key, "0123456789ABCDEF0123456789ABCDEF");
        assert_eq!(loaded.steam_id, "76561198000000001");
        assert!(store.read().unwrap().unwrap().contains("apiKey"));
        vault.clear().unwrap();
        assert!(vault.load().unwrap().is_none());
    }

    #[test]
    fn malformed_credentials_are_rejected_before_storage() {
        let vault = SteamCredentialVault::new(Arc::new(MemorySecretStore::default()));
        assert!(vault.save(&SteamCredentials { api_key: "".into(), steam_id: "76561198000000001".into() }).is_err());
        assert!(vault.save(&SteamCredentials { api_key: "0123456789ABCDEF0123456789ABCDEF".into(), steam_id: "123".into() }).is_err());
        assert!(vault.save(&SteamCredentials { api_key: "key with spaces".into(), steam_id: "76561198000000001".into() }).is_err());
        assert!(vault.load().unwrap().is_none());
    }

    #[test]
    fn wrong_key_shape_and_wrong_id_get_clear_messages() {
        let bad_key = SteamCredentials { api_key: "not-a-real-key".into(), steam_id: "76561198000000001".into() }
            .validate()
            .unwrap_err()
            .to_string();
        assert!(bad_key.contains("32 letters and numbers"));
        assert!(bad_key.contains("steamcommunity.com/dev/apikey"));

        let short_key = SteamCredentials { api_key: "1234".into(), steam_id: "76561198000000001".into() }
            .validate()
            .unwrap_err()
            .to_string();
        assert!(short_key.contains("32 letters and numbers"));

        // 17 digits but not an individual SteamID64 prefix.
        let bad_id = SteamCredentials { api_key: "0123456789ABCDEF0123456789ABCDEF".into(), steam_id: "12345678901234567".into() }
            .validate()
            .unwrap_err()
            .to_string();
        assert!(bad_id.contains("17-digit number that starts with 7656119"));
        assert!(bad_id.contains("Steam profile link"));

        assert!(SteamCredentials { api_key: "0123456789abcdef0123456789ABCDEF".into(), steam_id: "76561198000000001".into() }
            .validate()
            .is_ok());
    }
}
