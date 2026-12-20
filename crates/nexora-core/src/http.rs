use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::Value;

use crate::auth::is_loopback_host;
use crate::error::{NexoraError, Result};

/// Narrow HTTP seam. Adapters and the sync engine never construct network clients themselves.
pub trait HttpClient: Send + Sync {
    fn get_json(&self, url: &str, headers: &BTreeMap<String, String>) -> Result<Value>;
    fn post_json(&self, url: &str, headers: &BTreeMap<String, String>, body: &Value) -> Result<Value>;
}

/// Production transport. TLS is provided by rustls; redirects are not followed so bearer
/// tokens and API keys cannot be forwarded to another host.
pub struct ReqwestHttp {
    client: reqwest::blocking::Client,
}

impl ReqwestHttp {
    pub fn new() -> Result<Self> {
        let client = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .user_agent("Nexora/0.1 (desktop)")
            .build()
            .map_err(|e| NexoraError::Internal(format!("Could not set up the network connection. {e}")))?;
        Ok(Self { client })
    }

    fn parse(response: reqwest::blocking::Response) -> Result<Value> {
        let status = response.status();
        let text = response
            .text()
            .map_err(|e| NexoraError::Sync(format!("Could not read the reply. {e}")))?;
        let value: Value = if text.is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&text).unwrap_or_else(|_| Value::String(text))
        };
        if status.is_success() {
            return Ok(value);
        }
        let detail = value
            .get("detail")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("HTTP {}", status.as_u16()));
        Err(match status.as_u16() {
            401 => NexoraError::Auth(detail),
            403 => NexoraError::PermissionDenied(detail),
            404 => NexoraError::NotFound(detail),
            409 => NexoraError::Conflict(detail),
            _ => NexoraError::Sync(format!("server returned {}: {}", status.as_u16(), detail)),
        })
    }
}

/// HTTPS everywhere; plain HTTP is permitted only for loopback cloud development.
fn ensure_allowed_url(url: &str) -> Result<()> {
    let parsed = reqwest::Url::parse(url).map_err(|_| NexoraError::Validation("Could not make the request. The address is not valid.".into()))?;
    if parsed.scheme() == "https" {
        return Ok(());
    }
    if parsed.scheme() == "http" && is_loopback_host(parsed.host_str()) {
        return Ok(());
    }
    Err(NexoraError::Validation("Could not make a secure connection.".into()))
}

impl HttpClient for ReqwestHttp {
    fn get_json(&self, url: &str, headers: &BTreeMap<String, String>) -> Result<Value> {
        ensure_allowed_url(url)?;
        let mut request = self.client.get(url);
        for (key, value) in headers {
            request = request.header(key, value);
        }
        let response = request
            .send()
            .map_err(|e| NexoraError::Sync(format!("Could not reach the server. Check your internet and try again. {e}")))?;
        Self::parse(response)
    }

    fn post_json(&self, url: &str, headers: &BTreeMap<String, String>, body: &Value) -> Result<Value> {
        ensure_allowed_url(url)?;
        let mut request = self.client.post(url).json(body);
        for (key, value) in headers {
            request = request.header(key, value);
        }
        let response = request
            .send()
            .map_err(|e| NexoraError::Sync(format!("Could not reach the server. Check your internet and try again. {e}")))?;
        Self::parse(response)
    }
}

pub fn bearer_headers(token: Option<&str>) -> BTreeMap<String, String> {
    let mut headers = BTreeMap::new();
    headers.insert("Accept".into(), "application/json".into());
    if let Some(token) = token {
        headers.insert("Authorization".into(), format!("Bearer {token}"));
    }
    headers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transport_allows_https_and_loopback_http_only() {
        assert!(ensure_allowed_url("https://api.nexora.example/v1").is_ok());
        assert!(ensure_allowed_url("http://127.0.0.1:8000/api/v1/auth/login").is_ok());
        assert!(ensure_allowed_url("http://localhost:8000/api/v1/sync/push").is_ok());
        assert!(ensure_allowed_url("http://[::1]:8000/api/v1/sync/push").is_ok());
        assert!(ensure_allowed_url("http://nexora.example/api").is_err());
        assert!(ensure_allowed_url("http://127.0.0.1.evil.example/api").is_err());
        assert!(ensure_allowed_url("http://192.168.1.20:8000/api").is_err());
        assert!(ensure_allowed_url("file:///etc/passwd").is_err());
    }
}
