use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use url::Url;

use crate::error::{NexoraError, Result};
use crate::http::{bearer_headers, HttpClient};
use crate::models::{rfc3339, CachedAccount};
use crate::preferences::CatalogGame;
use crate::token_store::{AuthTokens, TokenStore};

pub const CLOUD_URL_ENV: &str = "NEXORA_CLOUD_URL";
/// Development-only default. Plain HTTP is allowed only for loopback hosts.
pub const DEFAULT_LOCAL_CLOUD_URL: &str = "http://127.0.0.1:8000";

/// True only for loopback hosts: `localhost`, `127.0.0.1`, and `::1`.
pub(crate) fn is_loopback_host(host: Option<&str>) -> bool {
    // `url::Url::host_str` returns IPv6 hosts in brackets ("[::1]"); accept both forms.
    matches!(host, Some("localhost") | Some("127.0.0.1") | Some("[::1]") | Some("::1"))
}

/// Picks the cloud base URL. Precedence:
/// 1. an explicit runtime override (the `NEXORA_CLOUD_URL` environment variable),
/// 2. the value supplied at build time (release builds must use `https://`),
/// 3. the loopback development default, in debug builds only.
/// `CloudContext::new` still rejects plain HTTP for every non-loopback host.
pub fn resolve_cloud_url(
    runtime_override: Option<&str>,
    build_time_default: Option<&str>,
    debug_build: bool,
) -> Result<String> {
    if let Some(value) = runtime_override.map(str::trim).filter(|value| !value.is_empty()) {
        return Ok(value.to_string());
    }
    if let Some(value) = build_time_default.map(str::trim).filter(|value| !value.is_empty()) {
        if !debug_build && !value.starts_with("https://") {
            return Err(NexoraError::Validation(
                "This build needs a secure NEXORA_CLOUD_URL address set at build time".into(),
            ));
        }
        return Ok(value.to_string());
    }
    if debug_build {
        return Ok(DEFAULT_LOCAL_CLOUD_URL.to_string());
    }
    Err(NexoraError::Validation(
                    "Syncing is not set up. Build with NEXORA_CLOUD_URL set to your secure server address.".into(),
    ))
}

fn now_epoch() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Owns the cloud endpoint, HTTP transport, and OS-backed token store. Both authentication and
/// synchronization use this shared seam so token refresh is implemented once.
pub struct CloudContext {
    base_url: String,
    http: Arc<dyn HttpClient>,
    tokens: Arc<dyn TokenStore>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CloudUser {
    pub id: String,
    pub email: String,
    pub display_name: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CloudDevice {
    pub id: String,
    pub name: String,
    pub platform: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AuthSession {
    pub user: CloudUser,
    pub device: CloudDevice,
    #[serde(skip)]
    pub tokens: Option<AuthTokens>,
}

impl CloudContext {
    pub fn new(base_url: &str, http: Arc<dyn HttpClient>, tokens: Arc<dyn TokenStore>) -> Result<Self> {
        let base_url = base_url.trim().trim_end_matches('/').to_string();
        let parsed = Url::parse(&base_url).map_err(|_| NexoraError::Validation("The sync address is not valid".into()))?;
        let local_dev = is_loopback_host(parsed.host_str());
        if parsed.scheme() != "https" && !(parsed.scheme() == "http" && local_dev) {
            return Err(NexoraError::Validation(
                "The sync address must use a secure connection (plain connections are allowed only for local testing)".into(),
            ));
        }
        Ok(Self { base_url, http, tokens })
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn token_store(&self) -> &Arc<dyn TokenStore> {
        &self.tokens
    }

    /// Transport helpers for modules that already obtained authorization headers from this context.
    pub(crate) fn post(&self, url: &str, headers: &BTreeMap<String, String>, body: &Value) -> Result<Value> {
        self.http.post_json(url, headers, body)
    }

    pub(crate) fn get(&self, url: &str, headers: &BTreeMap<String, String>) -> Result<Value> {
        self.http.get_json(url, headers)
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    fn parse_session(&self, response: &Value) -> Result<AuthSession> {
        let user_value = response.get("user").cloned().unwrap_or(Value::Null);
        let device_value = response.get("device").cloned().unwrap_or(Value::Null);
        let user: CloudUser = serde_json::from_value(user_value)
            .map_err(|e| NexoraError::Auth(format!("unexpected user response: {e}")))?;
        let device: CloudDevice = serde_json::from_value(device_value)
            .map_err(|e| NexoraError::Auth(format!("unexpected device response: {e}")))?;
        let expires_in = response.get("expiresIn").and_then(Value::as_i64).unwrap_or(900);
        let tokens = AuthTokens {
            access_token: response.get("accessToken").and_then(Value::as_str).unwrap_or_default().to_string(),
            refresh_token: response.get("refreshToken").and_then(Value::as_str).unwrap_or_default().to_string(),
            token_type: response.get("tokenType").and_then(Value::as_str).unwrap_or("bearer").to_string(),
            expires_in,
            expires_at: now_epoch() + expires_in,
            user_id: user.id.clone(),
            device_id: device.id.clone(),
        };
        if tokens.access_token.is_empty() || tokens.refresh_token.is_empty() {
            return Err(NexoraError::Auth("Could not finish sign-in. Try again.".into()));
        }
        self.tokens.save(&tokens)?;
        Ok(AuthSession { user, device, tokens: Some(tokens) })
    }

    pub fn register(
        &self,
        email: &str,
        password: &str,
        display_name: &str,
        device_name: &str,
        platform: &str,
    ) -> Result<AuthSession> {
        validate_email(email)?;
        if password.chars().count() < 10 {
            return Err(NexoraError::Validation("Use at least 10 characters for your password".into()));
        }
        let response = self.http.post_json(
            &self.url("/api/v1/auth/register"),
            &bearer_headers(None),
            &json!({
                "email": email.trim(),
                "password": password,
                "displayName": display_name.trim(),
                "deviceName": device_name.trim(),
                "platform": platform,
            }),
        )?;
        self.parse_session(&response)
    }

    pub fn login(&self, email: &str, password: &str, device_name: &str, platform: &str) -> Result<AuthSession> {
        validate_email(email)?;
        let response = self.http.post_json(
            &self.url("/api/v1/auth/login"),
            &bearer_headers(None),
            &json!({
                "email": email.trim(),
                "password": password,
                "deviceName": device_name.trim(),
                "platform": platform,
            }),
        )?;
        self.parse_session(&response)
    }

    pub fn refresh(&self) -> Result<AuthSession> {
        let stored = self.tokens.load()?.ok_or_else(|| NexoraError::Auth("Sign in to continue".into()))?;
        let response = self.http.post_json(
            &self.url("/api/v1/auth/refresh"),
            &bearer_headers(None),
            &json!({ "refreshToken": stored.refresh_token }),
        )?;
        self.parse_session(&response)
    }

    /// Returns a valid access token, refreshing it shortly before expiry. A failed refresh clears
    /// local credentials, but cached account data and the local library remain readable offline.
    pub fn valid_access_token(&self) -> Result<String> {
        let stored = self.tokens.load()?.ok_or_else(|| NexoraError::Auth("Sign in to continue".into()))?;
        if stored.expires_at > now_epoch() + 30 {
            return Ok(stored.access_token);
        }
        match self.refresh() {
            Ok(session) => Ok(session.tokens.map(|t| t.access_token).unwrap_or(stored.access_token)),
            Err(e) => {
                let _ = self.tokens.clear();
                Err(e)
            }
        }
    }

    pub fn authorized_headers(&self) -> Result<BTreeMap<String, String>> {
        Ok(bearer_headers(Some(&self.valid_access_token()?)))
    }

    pub fn logout(&self) -> Result<()> {
        if let Some(stored) = self.tokens.load()? {
            if let Ok(headers) = self.authorized_headers() {
                // Best effort: local sign-out must succeed even if the server is unreachable.
                let _ = self.http.post_json(
                    &self.url("/api/v1/auth/logout"),
                    &headers,
                    &json!({ "refreshToken": stored.refresh_token }),
                );
            }
        }
        self.tokens.clear()
    }

    pub fn me(&self) -> Result<Value> {
        self.http.get_json(&self.url("/api/v1/auth/me"), &self.authorized_headers()?)
    }

    /// Reads the public discovery catalog from the cloud. The desktop app caches the result
    /// locally and leaves the catalog empty when the cloud is unreachable.
    pub fn fetch_catalog(&self) -> Result<Vec<CatalogGame>> {
        let response = self
            .http
            .get_json(&self.url("/api/v1/discovery/games?section=all&limit=100"), &bearer_headers(None))?;
        let items = response
            .as_array()
            .ok_or_else(|| NexoraError::Sync("Could not load the game catalog".into()))?;
        Ok(items.iter().filter_map(CatalogGame::from_cloud).collect())
    }

    pub fn cache_account(&self, db: &crate::db::Database, user: &CloudUser) -> Result<()> {
        db.cache_account(&CachedAccount {
            user_id: user.id.clone(),
            email: user.email.clone(),
            display_name: user.display_name.clone(),
            cached_at: rfc3339(chrono::Utc::now()),
        })
    }
}

fn validate_email(email: &str) -> Result<()> {
    let email = email.trim();
    if email.len() > 254 || !email.contains('@') || email.starts_with('@') || email.ends_with('@') || email.contains(char::is_whitespace) {
        return Err(NexoraError::Validation("Enter a valid email address".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::HttpClient;
    use crate::token_store::MemoryTokenStore;
    use std::sync::Mutex;

    struct FakeHttp {
        responses: Mutex<Vec<Value>>,
        calls: Mutex<Vec<(String, Value)>>,
    }

    impl FakeHttp {
        fn new(responses: Vec<Value>) -> Arc<Self> {
            Arc::new(Self { responses: Mutex::new(responses), calls: Mutex::new(vec![]) })
        }
    }

    impl HttpClient for FakeHttp {
        fn get_json(&self, url: &str, _headers: &BTreeMap<String, String>) -> Result<Value> {
            self.calls.lock().unwrap().push((url.to_string(), Value::Null));
            Ok(self.responses.lock().unwrap().remove(0))
        }
        fn post_json(&self, url: &str, _headers: &BTreeMap<String, String>, body: &Value) -> Result<Value> {
            self.calls.lock().unwrap().push((url.to_string(), body.clone()));
            let mut responses = self.responses.lock().unwrap();
            if responses.is_empty() {
                return Err(NexoraError::Sync("network down".into()));
            }
            Ok(responses.remove(0))
        }
    }

    fn session_json(access: &str, refresh: &str, expires_in: i64) -> Value {
        json!({
            "accessToken": access, "refreshToken": refresh, "tokenType": "bearer", "expiresIn": expires_in,
            "user": {"id": "u1", "email": "pilot@nexora.test", "displayName": "Pilot"},
            "device": {"id": "d1", "name": "Desktop", "platform": "linux"}
        })
    }

    #[test]
    fn cloud_url_must_be_https_except_loopback_hosts() {
        let http = FakeHttp::new(vec![]);
        let store = Arc::new(MemoryTokenStore::default());
        for blocked in [
            "http://nexora.example",
            "http://192.168.1.10:8000",
            "http://127.0.0.1.evil.example",
            "http://localhost.evil.example",
            "ftp://localhost",
        ] {
            assert!(CloudContext::new(blocked, http.clone(), store.clone()).is_err(), "{blocked} must be rejected");
        }
        for allowed in ["http://127.0.0.1:8000", "http://localhost:8000", "http://[::1]:8000", "https://nexora.example/"] {
            assert!(CloudContext::new(allowed, http.clone(), store.clone()).is_ok(), "{allowed} must be allowed");
        }
    }

    #[test]
    fn resolve_cloud_url_prefers_runtime_then_build_time_and_requires_https_in_release() {
        assert_eq!(resolve_cloud_url(None, None, true).unwrap(), DEFAULT_LOCAL_CLOUD_URL);
        let missing = resolve_cloud_url(None, None, false).unwrap_err().to_string();
        assert!(missing.contains("NEXORA_CLOUD_URL"), "{missing}");
        assert_eq!(
            resolve_cloud_url(None, Some("https://api.nexora.example"), false).unwrap(),
            "https://api.nexora.example"
        );
        assert!(resolve_cloud_url(None, Some("http://api.nexora.example"), false).is_err());
        assert!(resolve_cloud_url(None, Some("http://127.0.0.1:8000"), false).is_err(), "release builds must use https");
        assert_eq!(
            resolve_cloud_url(Some("https://override.example"), Some("https://api.nexora.example"), false).unwrap(),
            "https://override.example"
        );
        assert_eq!(
            resolve_cloud_url(Some("   "), Some("https://api.nexora.example"), true).unwrap(),
            "https://api.nexora.example"
        );
        assert_eq!(resolve_cloud_url(None, Some("http://localhost:8000"), true).unwrap(), "http://localhost:8000");
    }

    #[test]
    fn login_stores_tokens_and_refresh_rotates_them() {
        let http = FakeHttp::new(vec![session_json("access-1", "refresh-1", 1), session_json("access-2", "refresh-2", 900)]);
        let store = Arc::new(MemoryTokenStore::default());
        let cloud = CloudContext::new("https://nexora.test", http.clone(), store.clone()).unwrap();
        let session = cloud.login("pilot@nexora.test", "correct horse battery", "Desktop", "linux").unwrap();
        assert_eq!(session.user.display_name, "Pilot");
        assert_eq!(store.load().unwrap().unwrap().access_token, "access-1");
        // expires_at is now + 1 second, so the token is refreshed before use.
        let token = cloud.valid_access_token().unwrap();
        assert_eq!(token, "access-2");
        assert_eq!(store.load().unwrap().unwrap().refresh_token, "refresh-2");
        let calls = http.calls.lock().unwrap();
        assert_eq!(calls[0].0, "https://nexora.test/api/v1/auth/login");
        assert_eq!(calls[1].0, "https://nexora.test/api/v1/auth/refresh");
        assert_eq!(calls[1].1["refreshToken"], "refresh-1");
    }

    #[test]
    fn short_or_malformed_inputs_are_rejected_before_network() {
        let http = FakeHttp::new(vec![]);
        let cloud = CloudContext::new("https://nexora.test", http.clone(), Arc::new(MemoryTokenStore::default())).unwrap();
        assert!(cloud.register("bad-email", "longenoughpassword", "Pilot", "Desktop", "linux").is_err());
        assert!(cloud.register("pilot@nexora.test", "short", "Pilot", "Desktop", "linux").is_err());
        assert!(cloud.login("pilot@nexora.test", "any", "Desktop", "linux").is_err(), "no token response means failure");
        assert_eq!(http.calls.lock().unwrap().len(), 1, "only valid-shaped login reached transport");
    }

    #[test]
    fn discovery_catalog_is_fetched_without_tokens_and_mapped() {
        let http = FakeHttp::new(vec![json!([{
            "id": "mosslight", "title": "Mosslight", "summary": "Grow.", "developer": "Studio",
            "genres": ["Puzzle"], "releaseDate": "2026-05-01", "accentColor": "#98C379", "trendingScore": 12
        }])]);
        let store = Arc::new(MemoryTokenStore::default());
        let cloud = CloudContext::new("https://nexora.test", http.clone(), store).unwrap();
        let catalog = cloud.fetch_catalog().unwrap();
        assert_eq!(catalog.len(), 1);
        assert_eq!(catalog[0].id, "mosslight");
        assert_eq!(catalog[0].developer, "Studio");
        let calls = http.calls.lock().unwrap();
        assert_eq!(calls[0].0, "https://nexora.test/api/v1/discovery/games?section=all&limit=100");
    }
}
