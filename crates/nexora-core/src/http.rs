use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::Value;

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
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .user_agent("Nexora/0.1 (desktop)")
            .build()
            .map_err(|e| NexoraError::Internal(format!("cannot build HTTP client: {e}")))?;
        Ok(Self { client })
    }

    fn parse(response: reqwest::blocking::Response) -> Result<Value> {
        let status = response.status();
        let text = response
            .text()
            .map_err(|e| NexoraError::Sync(format!("cannot read server response: {e}")))?;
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

impl HttpClient for ReqwestHttp {
    fn get_json(&self, url: &str, headers: &BTreeMap<String, String>) -> Result<Value> {
        let mut request = self.client.get(url);
        for (key, value) in headers {
            request = request.header(key, value);
        }
        let response = request
            .send()
            .map_err(|e| NexoraError::Sync(format!("network request failed: {e}")))?;
        Self::parse(response)
    }

    fn post_json(&self, url: &str, headers: &BTreeMap<String, String>, body: &Value) -> Result<Value> {
        let mut request = self.client.post(url).json(body);
        for (key, value) in headers {
            request = request.header(key, value);
        }
        let response = request
            .send()
            .map_err(|e| NexoraError::Sync(format!("network request failed: {e}")))?;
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
