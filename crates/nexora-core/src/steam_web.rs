//! Steam owned-games sync through the Steam web session.
//!
//! The user signs in to Steam in a separate webview window owned by the desktop shell. Only the
//! web session cookies needed for two read-only GET requests are kept, and only in the OS
//! credential store. Requests run only when the user clicks Connect or Refresh: never on a
//! timer, never in the background, and never against any write endpoint (no purchases, license
//! claims, wishlist edits, or account changes).
//!
//! Endpoints used:
//! - `store.steampowered.com/dynamicstore/userdata/` returns `rgOwnedApps` and `rgOwnedPackages`.
//!   It covers private libraries and "Profile Features Limited" titles, but has no playtime.
//! - `steamcommunity.com/profiles/<steamid>/games/?tab=all` embeds `rgGames` (name, playtime,
//!   icon hash) for the signed-in user, even when the profile is private.
//! - Steam's public store batch endpoint (`IStoreBrowseService/GetItems`) fills in names and
//!   header images for owned apps missing from `rgGames`, in batches of 50.
//! - `store.steampowered.com/api/appdetails` is used one app at a time only for the few apps the
//!   store batch endpoint did not return (Steam ignores all but the last repeated `appids` value).
//! - Games that still have no store name use the short fallback title `Steam game` and are retried
//!   on the next library load or Refresh. Images use the public Steam CDN header URL.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::adapters::OwnedGame;
use crate::db::Database;
use crate::error::{NexoraError, Result};
use crate::library::{Library, SteamMetadataUpdate};
use crate::models::{rfc3339, Platform};
use crate::secrets::SecretStore;

pub const STEAM_LOGIN_URL: &str = "https://store.steampowered.com/login/";
pub const DYNAMICSTORE_URL: &str = "https://store.steampowered.com/dynamicstore/userdata/";
pub const APPSTORES_BASE: &str = "https://store.steampowered.com/api/appdetails";
pub const APPSTORES_BROWSE_BASE: &str = "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/";
pub const CDN_ROOT: &str = "https://cdn.cloudflare.steamstatic.com";
pub const CDN_HEADER_BASE: &str = "https://cdn.cloudflare.steamstatic.com/steam/apps";
pub const COMMUNITY_BASE: &str = "https://steamcommunity.com";
pub const ICON_BASE: &str = "https://media.steampowered.com/steamcommunity/public/images/apps";
/// A normal desktop browser User-Agent. Steam expects browser requests, not an app identifier.
pub const BROWSER_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
pub const SESSION_EXPIRED_MESSAGE: &str = "Your Steam sign-in has expired. Sign in to Steam again.";
pub const RATE_LIMITED_MESSAGE: &str = "Steam rate limited Nexora. Wait a few minutes, then try again.";
/// Ownership source marker stored on `ownerships.verification_method` for this flow.
pub const STEAM_WEB_SESSION_METHOD: &str = "steam_web_session";
/// Store lookups are batched and capped so one lookup never becomes a request flood.
const BROWSE_BATCH: usize = 50;
const BROWSE_MAX_REQUESTS: usize = 40;
const APPDETAILS_FALLBACK_MAX_REQUESTS: usize = 10;
const SESSION_SECRET_ACCOUNT: &str = "steam-web-session";
/// Shown for a Steam game whose store name cannot be loaded. It never exposes the raw app ID.
pub const STEAM_FALLBACK_TITLE: &str = "Steam game";

/// One cookie read from the OS webview. Values are secrets and never logged.
#[derive(Clone, PartialEq, Eq)]
pub struct WebviewCookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
}

impl fmt::Debug for WebviewCookie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebviewCookie")
            .field("name", &self.name)
            .field("domain", &self.domain)
            .field("path", &self.path)
            .field("value", &"[redacted]")
            .finish()
    }
}

/// The minimal Steam web session. Stored only in the OS credential store as JSON.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SteamWebSession {
    pub steam_id: String,
    pub store_login_secure: String,
    #[serde(default)]
    pub community_login_secure: Option<String>,
    #[serde(default)]
    pub store_session_id: Option<String>,
    #[serde(default)]
    pub community_session_id: Option<String>,
    #[serde(default)]
    pub refresh_token: Option<String>,
}

impl fmt::Debug for SteamWebSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SteamWebSession")
            .field("steam_id", &self.steam_id)
            .field("secrets", &"[redacted]")
            .finish()
    }
}

fn valid_steam_id(value: &str) -> bool {
    value.len() == 17 && value.chars().all(|c| c.is_ascii_digit()) && value.starts_with("7656119")
}

fn domain_matches(cookie: &WebviewCookie, hint: &str) -> bool {
    cookie.domain.trim().is_empty() || cookie.domain.to_ascii_lowercase().contains(hint)
}

fn pick_cookie(cookies: &[WebviewCookie], name: &str, domain_hint: Option<&str>) -> Option<String> {
    let matches = |cookie: &&WebviewCookie| {
        cookie.name == name && !cookie.value.trim().is_empty() && domain_hint.is_none_or(|hint| domain_matches(cookie, hint))
    };
    cookies
        .iter()
        .find(|cookie| matches(cookie))
        .or_else(|| cookies.iter().find(|cookie| cookie.name == name && !cookie.value.trim().is_empty()))
        .map(|cookie| cookie.value.trim().to_string())
}

impl SteamWebSession {
    /// Extracts only the cookies the two read-only requests need. Returns an auth error when no
    /// Steam login cookie is in the webview yet.
    pub fn from_cookies(cookies: &[WebviewCookie]) -> Result<Self> {
        let store_login_secure = pick_cookie(cookies, "steamLoginSecure", Some("steampowered.com"))
            .ok_or_else(|| NexoraError::Auth(SESSION_EXPIRED_MESSAGE.into()))?;
        let community_login_secure = pick_cookie(cookies, "steamLoginSecure", Some("steamcommunity.com"));
        let steam_id = steam_id_from_login_secure(&store_login_secure)
            .or_else(|| {
                cookies
                    .iter()
                    .filter(|cookie| matches!(cookie.name.as_str(), "steamid" | "steam_id"))
                    .map(|cookie| cookie.value.trim().to_string())
                    .find(|value| valid_steam_id(value))
            })
            .ok_or_else(|| NexoraError::Auth(SESSION_EXPIRED_MESSAGE.into()))?;
        Ok(Self {
            steam_id,
            store_login_secure,
            community_login_secure,
            store_session_id: pick_cookie(cookies, "sessionid", Some("steampowered.com")),
            community_session_id: pick_cookie(cookies, "sessionid", Some("steamcommunity.com")),
            refresh_token: pick_cookie(cookies, "steamRefresh_steam", None),
        })
    }

    pub fn is_valid(&self) -> bool {
        valid_steam_id(&self.steam_id) && !self.store_login_secure.trim().is_empty()
    }

    /// Cookie header for `store.steampowered.com` requests.
    pub fn store_cookie_header(&self) -> String {
        self.cookie_header(
            &self.store_login_secure,
            self.store_session_id.as_deref().or(self.community_session_id.as_deref()),
        )
    }

    /// Cookie header for `steamcommunity.com` requests.
    pub fn community_cookie_header(&self) -> String {
        let login = self.community_login_secure.as_deref().unwrap_or(&self.store_login_secure);
        let session = self.community_session_id.as_deref().or(self.store_session_id.as_deref());
        self.cookie_header(login, session)
    }

    fn cookie_header(&self, login_secure: &str, session_id: Option<&str>) -> String {
        let mut parts = vec![format!("steamLoginSecure={login_secure}")];
        if let Some(session_id) = session_id.filter(|value| !value.is_empty()) {
            parts.push(format!("sessionid={session_id}"));
        }
        if let Some(refresh) = self.refresh_token.as_deref().filter(|value| !value.is_empty()) {
            parts.push(format!("steamRefresh_steam={refresh}"));
        }
        parts.join("; ")
    }
}

/// `steamLoginSecure` is `<steamid>%7C%7C<token>` or `<steamid>||<token>` on some platforms.
fn steam_id_from_login_secure(value: &str) -> Option<String> {
    let lowered = value.to_ascii_lowercase();
    let cut = lowered.find("%7c%7c").or_else(|| value.find("||"));
    let candidate = match cut {
        Some(index) => &value[..index],
        None => return None,
    };
    let candidate = candidate.trim();
    valid_steam_id(candidate).then(|| candidate.to_string())
}

/// Stores the Steam web session in the OS credential store. Never SQLite, logs, or sync.
#[derive(Clone)]
pub struct SteamWebSessionVault {
    store: Arc<dyn SecretStore>,
}

impl SteamWebSessionVault {
    pub fn new(store: Arc<dyn SecretStore>) -> Self {
        Self { store }
    }

    pub fn load(&self) -> Result<Option<SteamWebSession>> {
        match self.store.read()? {
            Some(raw) => {
                let session: SteamWebSession = serde_json::from_str(&raw)
                    .map_err(|_| NexoraError::Auth("The saved Steam session is unreadable. Sign in to Steam again.".into()))?;
                Ok(session.is_valid().then_some(session))
            }
            None => Ok(None),
        }
    }

    pub fn save(&self, session: &SteamWebSession) -> Result<()> {
        if !session.is_valid() {
            return Err(NexoraError::Auth(SESSION_EXPIRED_MESSAGE.into()));
        }
        self.store.write(&serde_json::to_string(session)?)
    }

    pub fn clear(&self) -> Result<()> {
        self.store.delete()
    }
}

pub fn keyring_steam_web_session_vault() -> SteamWebSessionVault {
    SteamWebSessionVault::new(Arc::new(crate::secrets::KeyringSecretStore::new(SESSION_SECRET_ACCOUNT)))
}

/// One HTTP GET reply from the browser-like transport. No redirects are followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpReply {
    pub status: u16,
    pub location: Option<String>,
    pub body: String,
}

/// Narrow seam for the Steam web requests so tests can supply canned replies.
pub trait BrowserHttp: Send + Sync {
    fn get(&self, url: &str, headers: &BTreeMap<String, String>) -> Result<HttpReply>;
}

/// Production transport: HTTPS only, browser User-Agent, no redirect following, no retries.
pub struct ReqwestBrowserHttp {
    client: reqwest::blocking::Client,
}

impl ReqwestBrowserHttp {
    pub fn new() -> Result<Self> {
        let client = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .user_agent(BROWSER_USER_AGENT)
            .build()
            .map_err(|e| NexoraError::Internal(format!("Could not connect to Steam. {e}")))?;
        Ok(Self { client })
    }
}

impl BrowserHttp for ReqwestBrowserHttp {
    fn get(&self, url: &str, headers: &BTreeMap<String, String>) -> Result<HttpReply> {
        let parsed = reqwest::Url::parse(url)
            .map_err(|_| NexoraError::Validation("Could not make the Steam request".into()))?;
        if parsed.scheme() != "https" {
            return Err(NexoraError::Validation("Could not make a secure connection to Steam".into()));
        }
        let mut request = self.client.get(parsed);
        for (key, value) in headers {
            request = request.header(key, value);
        }
        let response = request
            .send()
            .map_err(|e| NexoraError::Adapter(format!("Could not reach Steam. Check your internet and try again. {e}")))?;
        let status = response.status().as_u16();
        let location = response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let body = response
            .text()
            .map_err(|e| NexoraError::Adapter(format!("Could not read the reply from Steam. Try again. {e}")))?;
        Ok(HttpReply { status, location, body })
    }
}

// ---------- Parsing ----------

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DynamicStore {
    pub owned_apps: Vec<u32>,
    pub owned_packages: Vec<u32>,
}

fn numeric_ids(value: &Value) -> Option<Vec<u32>> {
    let items = value.as_array()?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let id = item
            .as_u64()
            .or_else(|| item.as_str().and_then(|text| text.trim().parse::<u64>().ok()));
        if let Some(id) = id.and_then(|id| u32::try_from(id).ok()) {
            out.push(id);
        }
    }
    Some(out)
}

/// Parses `dynamicstore/userdata`. Missing `rgOwnedApps` means the session is not logged in.
pub fn parse_dynamicstore(body: &str) -> Result<DynamicStore> {
    let trimmed = body.trim().trim_start_matches(")]}'").trim();
    let value: Value = serde_json::from_str(trimmed).map_err(|_| {
        if trimmed.starts_with('<') || trimmed.is_empty() {
            NexoraError::Auth(SESSION_EXPIRED_MESSAGE.into())
        } else {
            NexoraError::Adapter("Steam returned an unexpected library response. Try again later.".into())
        }
    })?;
    let object = value
        .as_object()
        .ok_or_else(|| NexoraError::Adapter("Steam returned an unexpected library response. Try again later.".into()))?;
    let owned_apps = match object.get("rgOwnedApps") {
        Some(apps) => numeric_ids(apps)
            .ok_or_else(|| NexoraError::Adapter("Steam returned an unexpected library response. Try again later.".into()))?,
        None => return Err(NexoraError::Auth(SESSION_EXPIRED_MESSAGE.into())),
    };
    let owned_packages = object.get("rgOwnedPackages").and_then(numeric_ids).unwrap_or_default();
    if owned_apps.is_empty() && owned_packages.is_empty() {
        // Steam answers a signed-out dynamicstore request with empty arrays. Ask the user to sign
        // in again instead of saving an empty library over a working connection.
        return Err(NexoraError::Auth(SESSION_EXPIRED_MESSAGE.into()));
    }
    Ok(DynamicStore { owned_apps, owned_packages })
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RgGame {
    pub appid: u32,
    pub name: Option<String>,
    pub playtime_forever: Option<i64>,
    pub img_icon_url: Option<String>,
}

fn extract_json_container<'a>(html: &'a str, marker: &str, open: u8, close: u8) -> Option<&'a str> {
    let mut search_from = 0usize;
    while let Some(rel) = html[search_from..].find(marker) {
        let after_name = search_from + rel + marker.len();
        let tail = &html[after_name..];
        let trimmed = tail.trim_start();
        let offset = after_name + (tail.len() - trimmed.len());
        let first = trimmed.as_bytes().first().copied();
        if matches!(first, Some(b'=') | Some(b':')) {
            let after_sep = offset + 1;
            let Some(rel_open) = html[after_sep..].find(open as char) else {
                return None;
            };
            let start = after_sep + rel_open;
            let bytes = html.as_bytes();
            let mut depth = 0i32;
            let mut in_string = false;
            let mut escaped = false;
            for (index, byte) in bytes.iter().enumerate().skip(start) {
                if in_string {
                    if escaped {
                        escaped = false;
                    } else if *byte == b'\\' {
                        escaped = true;
                    } else if *byte == b'"' {
                        in_string = false;
                    }
                    continue;
                }
                if *byte == b'"' {
                    in_string = true;
                } else if *byte == open {
                    depth += 1;
                } else if *byte == close {
                    depth -= 1;
                    if depth == 0 {
                        return Some(&html[start..=index]);
                    }
                }
            }
            return None;
        }
        search_from = after_name;
    }
    None
}

fn html_unescape_attr(value: &str) -> String {
    value
        .replace("&quot;", "\"")
        .replace("&#34;", "\"")
        .replace("&#x22;", "\"")
        .replace("&#X22;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&#X27;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn extract_html_attribute(html: &str, name: &str) -> Option<String> {
    let mut search_from = 0usize;
    let bytes = html.as_bytes();
    while let Some(rel) = html[search_from..].find(name) {
        let after = search_from + rel + name.len();
        if after < bytes.len() && (bytes[after].is_ascii_alphanumeric() || bytes[after] == b'-' || bytes[after] == b'_') {
            search_from = after;
            continue;
        }
        let mut index = after;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if bytes.get(index) != Some(&b'=') {
            search_from = after;
            continue;
        }
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let quote = *bytes.get(index)?;
        if quote != b'"' && quote != b'\'' {
            search_from = after;
            continue;
        }
        let start = index + 1;
        if let Some(end) = html[start..].find(quote as char) {
            return Some(html_unescape_attr(&html[start..start + end]));
        }
        return None;
    }
    None
}

fn rg_game_from_item(item: &Value, key_appid: Option<u32>) -> Option<RgGame> {
    let appid = item
        .get("appid")
        .and_then(|value| value.as_u64().or_else(|| value.as_str().and_then(|text| text.parse::<u64>().ok())))
        .and_then(|id| u32::try_from(id).ok())
        .or(key_appid)?;
    let name = item
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned);
    let playtime_forever = item
        .get("playtime_forever")
        .or_else(|| item.get("playtime"))
        .and_then(|value| {
            value
                .as_i64()
                .or_else(|| value.as_str().and_then(|text| text.trim().parse::<i64>().ok()))
        });
    let img_icon_url = item
        .get("img_icon_url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|hash| !hash.is_empty())
        .map(str::to_owned);
    Some(RgGame { appid, name, playtime_forever, img_icon_url })
}

fn parse_rg_games_value(value: &Value) -> Vec<RgGame> {
    match value {
        Value::Array(items) => items.iter().filter_map(|item| rg_game_from_item(item, None)).collect(),
        Value::Object(map) => {
            if let Some(items) = map.get("rgGames").and_then(Value::as_array) {
                return items.iter().filter_map(|item| rg_game_from_item(item, None)).collect();
            }
            map.iter()
                .filter_map(|(key, item)| rg_game_from_item(item, key.trim().parse::<u32>().ok()))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// Parses games data from the signed-in user's games page. Current pages store the JSON in a
/// `data-profile-gameslist` attribute; older pages embed `rgGames` or `g_rgAppContextData`.
/// A missing or malformed payload returns an empty list so games keep playtime 0.
pub fn parse_rg_games(html: &str) -> Vec<RgGame> {
    if let Some(raw) = extract_html_attribute(html, "data-profile-gameslist") {
        let trimmed = raw.trim().trim_start_matches(")]}'").trim();
        if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
            let games = parse_rg_games_value(&value);
            if !games.is_empty() {
                return games;
            }
        }
    }
    if let Some(raw) = extract_json_container(html, "rgGames", b'[', b']') {
        if let Ok(value) = serde_json::from_str::<Value>(raw) {
            let games = parse_rg_games_value(&value);
            if !games.is_empty() {
                return games;
            }
        }
    }
    if let Some(raw) = extract_json_container(html, "g_rgAppContextData", b'{', b'}') {
        if let Ok(value) = serde_json::from_str::<Value>(raw) {
            return parse_rg_games_value(&value);
        }
    }
    Vec::new()
}

fn json_string_after(html: &str, marker: &str) -> Option<String> {
    let start = html.find(marker)?;
    let bytes = html.as_bytes();
    let mut index = start + marker.len();
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    if bytes.get(index) == Some(&b':') {
        index += 1;
    }
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    if bytes.get(index) != Some(&b'"') {
        return None;
    }
    let quote_start = index;
    index += 1;
    let mut escaped = false;
    while index < bytes.len() {
        let byte = bytes[index];
        if escaped {
            escaped = false;
        } else if byte == b'\\' {
            escaped = true;
        } else if byte == b'"' {
            return serde_json::from_str::<String>(&html[quote_start..=index]).ok();
        }
        index += 1;
    }
    None
}

/// Reads the signed-in persona name from the games page HTML. No extra request is needed.
pub fn parse_persona_name(html: &str) -> Option<String> {
    if let Some(name) = json_string_after(html, "\"personaname\"") {
        let name = name.trim();
        if !name.is_empty() {
            return Some(name.to_string());
        }
    }
    let title_start = html.find("<title>")? + "<title>".len();
    let title_end = html[title_start..].find("</title>")? + title_start;
    let title = html[title_start..title_end].trim();
    // "Steam Community :: Persona" or "Steam Community :: Persona :: Games"
    let mut parts = title.split("::").map(str::trim).filter(|part| !part.is_empty());
    let first = parts.next()?;
    let candidate = if first.eq_ignore_ascii_case("Steam Community") {
        parts.next()?
    } else {
        first
    };
    let candidate = candidate.trim();
    (!candidate.is_empty()).then(|| candidate.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppDetails {
    pub name: String,
    pub header_image: Option<String>,
}

/// Parses the public `appdetails` batch response. Failed or missing entries are skipped.
pub fn parse_appdetails(body: &str) -> BTreeMap<u32, AppDetails> {
    let mut out = BTreeMap::new();
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(body) else {
        return out;
    };
    for (key, value) in map {
        let Ok(appid) = key.trim().parse::<u32>() else {
            continue;
        };
        if value.get("success").and_then(Value::as_bool) != Some(true) {
            continue;
        }
        let Some(data) = value.get("data") else {
            continue;
        };
        let Some(name) = data.get("name").and_then(Value::as_str).map(str::trim).filter(|name| !name.is_empty()) else {
            continue;
        };
        let header_image = data
            .get("header_image")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|url| url.starts_with("https://"))
            .map(str::to_owned);
        out.insert(appid, AppDetails { name: name.to_string(), header_image });
    }
    out
}

/// Parses the public store batch response. Failed, hidden, or unnamed entries are skipped.
/// Every named store app uses the simple public CDN header path for its cover. The hashed asset
/// path in the store reply lives under a different host and an earlier release built a 404 URL
/// from it, so it is not used.
pub fn parse_store_browse_items(body: &str) -> BTreeMap<u32, AppDetails> {
    let mut out = BTreeMap::new();
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        return out;
    };
    let Some(items) = value
        .get("response")
        .and_then(|response| response.get("store_items"))
        .and_then(Value::as_array)
    else {
        return out;
    };
    for item in items {
        let success = item
            .get("success")
            .is_some_and(|value| value.as_bool() == Some(true) || value.as_u64() == Some(1));
        if !success {
            continue;
        }
        let appid = item
            .get("appid")
            .and_then(|value| value.as_u64())
            .filter(|id| *id > 0)
            .or_else(|| {
                item.get("id")
                    .and_then(|value| value.as_u64().or_else(|| value.as_str().and_then(|text| text.parse::<u64>().ok())))
            })
            .and_then(|id| u32::try_from(id).ok());
        let Some(appid) = appid else {
            continue;
        };
        let Some(name) = item.get("name").and_then(Value::as_str).map(str::trim).filter(|name| !name.is_empty()) else {
            continue;
        };
        out.insert(
            appid,
            AppDetails {
                name: name.to_string(),
                header_image: Some(steam_cdn_header_url(appid)),
            },
        );
    }
    out
}

/// Builds a single-app appdetails request. Steam ignores all but the last repeated `appids=`
/// value, so callers always request one app ID at a time.
pub fn appdetails_url(appid: u32) -> String {
    format!("{APPSTORES_BASE}?appids={appid}&filters=basic&l=english")
}

fn store_browse_url(ids: &[u32]) -> String {
    let input = serde_json::json!({
        "ids": ids.iter().map(|id| serde_json::json!({"appid": id, "item_type": "app"})).collect::<Vec<_>>(),
        "context": {"language": "english", "country_code": "US"},
        "data_request": {"include_basic_info": true, "include_assets": true}
    });
    let mut url = url::Url::parse(APPSTORES_BROWSE_BASE).expect("valid store browse URL");
    url.query_pairs_mut().append_pair("input_json", &input.to_string());
    url.to_string()
}

/// Steam's public CDN header image. Works without a lookup, cookies, or a session.
pub fn steam_cdn_header_url(appid: u32) -> String {
    format!("{CDN_HEADER_BASE}/{appid}/header.jpg")
}

/// True when a saved Steam cover URL is missing, a legacy tiny icon, or the broken hashed CDN
/// path that earlier versions built from the store reply (for example
/// `https://cdn.cloudflare.steamstatic.com/steam/apps/730/<hash>/header.jpg`).
pub fn needs_steam_cover(appid: u32, cover_url: Option<&str>) -> bool {
    let Some(url) = cover_url.map(str::trim).filter(|url| !url.is_empty()) else {
        return true;
    };
    if !url.starts_with("https://") {
        return true;
    }
    if url.starts_with(ICON_BASE) {
        return true;
    }
    let prefix = format!("{CDN_HEADER_BASE}/{appid}/");
    if let Some(rest) = url.strip_prefix(&prefix) {
        let path = rest.split('?').next().unwrap_or(rest);
        return path != "header.jpg";
    }
    false
}

/// True for saved placeholder names such as `Steam 730`, `Steam app 730`, or `Steam game`.
pub fn is_placeholder_title(appid: u32, title: &str) -> bool {
    let lower = title.trim().to_ascii_lowercase();
    if lower == STEAM_FALLBACK_TITLE.to_ascii_lowercase() || lower == "steam app" {
        return true;
    }
    for prefix in ["steam app", "steam"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            let rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ':' || c == '#');
            if rest.parse::<u32>().ok() == Some(appid) {
                return true;
            }
        }
    }
    false
}

/// Merges the owned app list with playtime/name data from `rgGames`, app details, and the local
/// library cache. Every owned app is kept; a title missing from `rgGames` gets playtime 0.
pub fn merge_owned_games(
    owned_apps: &[u32],
    rg_games: &[RgGame],
    appdetails: &BTreeMap<u32, AppDetails>,
    known_titles: &BTreeMap<u32, String>,
) -> Vec<OwnedGame> {
    let rg_by_app: BTreeMap<u32, &RgGame> = rg_games.iter().map(|game| (game.appid, game)).collect();
    let mut seen = BTreeSet::new();
    let mut owned = Vec::with_capacity(owned_apps.len());
    for &appid in owned_apps {
        if !seen.insert(appid) {
            continue;
        }
        let rg = rg_by_app.get(&appid).copied();
        let details = appdetails.get(&appid);
        let title = rg
            .and_then(|game| {
                game.name
                    .clone()
                    .filter(|name| !is_placeholder_title(appid, name))
            })
            .or_else(|| details.map(|item| item.name.clone()))
            .or_else(|| {
                known_titles
                    .get(&appid)
                    .filter(|name| !is_placeholder_title(appid, name))
                    .cloned()
            })
            .unwrap_or_else(|| STEAM_FALLBACK_TITLE.to_string());
        let playtime_minutes = rg.and_then(|game| game.playtime_forever).unwrap_or(0).max(0);
        let cover_url = details
            .and_then(|item| item.header_image.clone())
            .or_else(|| Some(steam_cdn_header_url(appid)));
        owned.push(OwnedGame {
            platform_game_id: appid.to_string(),
            title,
            playtime_minutes: Some(playtime_minutes),
            cover_url,
        });
    }
    owned
}

/// Owned apps that need an `appdetails` lookup: no name from `rgGames` and no real cached title.
pub fn apps_needing_details(
    owned_apps: &[u32],
    rg_games: &[RgGame],
    known_titles: &BTreeMap<u32, String>,
) -> Vec<u32> {
    let named: BTreeSet<u32> = rg_games
        .iter()
        .filter(|game| {
            game.name
                .as_deref()
                .is_some_and(|name| !name.trim().is_empty() && !is_placeholder_title(game.appid, name))
        })
        .map(|game| game.appid)
        .collect();
    let mut seen = BTreeSet::new();
    owned_apps
        .iter()
        .copied()
        .filter(|appid| seen.insert(*appid))
        .filter(|appid| {
            let cached = known_titles
                .get(appid)
                .is_some_and(|title| !is_placeholder_title(*appid, title));
            !named.contains(appid) && !cached
        })
        .collect()
}

// ---------- Fetch ----------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamWebLibrary {
    pub account_id: String,
    pub display_name: String,
    pub owned: Vec<OwnedGame>,
    pub playtime_games: usize,
    pub playtime_missing: usize,
    pub warnings: Vec<String>,
}

#[derive(Clone)]
pub struct SteamWebService {
    http: Arc<dyn BrowserHttp>,
}

fn request_headers(cookie: Option<&str>, accept: &str, referer: &str) -> BTreeMap<String, String> {
    let mut headers = BTreeMap::new();
    headers.insert("Accept".into(), accept.into());
    headers.insert("Accept-Language".into(), "en-US,en;q=0.9".into());
    headers.insert("Referer".into(), referer.into());
    if let Some(cookie) = cookie {
        headers.insert("Cookie".into(), cookie.to_string());
    }
    headers
}

fn is_login_redirect(location: Option<&str>) -> bool {
    match location {
        Some(location) => {
            let lower = location.to_ascii_lowercase();
            lower.contains("login") || lower.contains("openid") || lower.contains("/account/")
        }
        None => true,
    }
}

impl SteamWebService {
    pub fn production() -> Result<Self> {
        Ok(Self { http: Arc::new(ReqwestBrowserHttp::new()?) })
    }

    pub fn with_http(http: Arc<dyn BrowserHttp>) -> Self {
        Self { http }
    }

    fn get(&self, url: &str, headers: &BTreeMap<String, String>, _context: &str) -> Result<HttpReply> {
        self.http
            .get(url, headers)
            .map_err(|error| NexoraError::Adapter(format!("Could not load your Steam library. Check your internet and try again. {}", sanitize_message(&error.to_string()))))
    }

    /// Public, cookie-free store name and header image lookup. The store batch endpoint is the
    /// primary source (50 apps per request). Single-app appdetails requests cover a few apps the
    /// store batch endpoint does not return.
    fn fetch_public_details(&self, ids: &[u32], warnings: &mut Vec<String>) -> BTreeMap<u32, AppDetails> {
        let mut details = BTreeMap::new();
        if ids.is_empty() {
            return details;
        }
        let headers = request_headers(None, "application/json", "https://store.steampowered.com/");
        for (index, batch) in ids.chunks(BROWSE_BATCH).enumerate() {
            if index >= BROWSE_MAX_REQUESTS {
                push_warning_once(
                    warnings,
                    "Steam has more owned games than one lookup can name. Press Refresh now to name the rest.".into(),
                );
                break;
            }
            match self.get(&store_browse_url(batch), &headers, "game details") {
                Ok(reply) if (200..=299).contains(&reply.status) => {
                    details.extend(parse_store_browse_items(&reply.body));
                }
                Ok(reply) if reply.status == 429 => {
                    push_warning_once(warnings, "Steam asked Nexora to wait before loading game names. Press Refresh now in a few minutes.".into());
                    return details;
                }
                Ok(reply) => {
                    push_warning_once(
                        warnings,
                        format!("Steam could not load game names (code {}). Some games show as \"{STEAM_FALLBACK_TITLE}\" and will be tried again on the next load or Refresh.", reply.status),
                    );
                    break;
                }
                Err(error) => {
                    push_warning_once(
                        warnings,
                        format!("Could not reach Steam for game names. Some games show as \"{STEAM_FALLBACK_TITLE}\" and will be tried again on the next load or Refresh. {}", sanitize_message(&error.to_string())),
                    );
                    break;
                }
            }
        }
        let unresolved: Vec<u32> = ids.iter().copied().filter(|id| !details.contains_key(id)).collect();
        for (index, appid) in unresolved.into_iter().enumerate() {
            if index >= APPDETAILS_FALLBACK_MAX_REQUESTS {
                break;
            }
            match self.get(&appdetails_url(appid), &headers, "game details") {
                Ok(reply) if (200..=299).contains(&reply.status) => {
                    details.extend(parse_appdetails(&reply.body));
                }
                Ok(reply) if reply.status == 429 => {
                    push_warning_once(warnings, "Steam asked Nexora to wait before loading game names. Press Refresh now in a few minutes.".into());
                    break;
                }
                Ok(_) | Err(_) => break,
            }
        }
        details
    }

    /// Fetches owned games and playtime with exactly the requests described in the module docs.
    pub fn fetch_library(
        &self,
        session: &SteamWebSession,
        known_titles: &BTreeMap<u32, String>,
    ) -> Result<SteamWebLibrary> {
        if !session.is_valid() {
            return Err(NexoraError::Auth(SESSION_EXPIRED_MESSAGE.into()));
        }
        let mut warnings = Vec::new();

        // 1. Owned apps (works with private libraries and Profile Features Limited titles).
        let store_headers = request_headers(
            Some(&session.store_cookie_header()),
            "application/json, text/plain, */*",
            "https://store.steampowered.com/",
        );
        let store_reply = self.get(DYNAMICSTORE_URL, &store_headers, "library")?;
        let dynamicstore = match store_reply.status {
            200..=299 => parse_dynamicstore(&store_reply.body)?,
            300..=399 => {
                if is_login_redirect(store_reply.location.as_deref()) {
                    return Err(NexoraError::Auth(SESSION_EXPIRED_MESSAGE.into()));
                }
                return Err(NexoraError::Adapter(format!(
                    "Steam sent an unexpected reply. Try again later. (Code {})",
                    store_reply.status
                )));
            }
            401 | 403 => return Err(NexoraError::Auth(SESSION_EXPIRED_MESSAGE.into())),
            429 => return Err(NexoraError::Adapter(RATE_LIMITED_MESSAGE.into())),
            status => {
                return Err(NexoraError::Adapter(format!(
                    "Steam could not load your library. Try again later. (Code {status})"
                )))
            }
        };

        // 2. Games page with playtime (works for the signed-in user even with a private profile).
        let games_url = format!("{COMMUNITY_BASE}/profiles/{}/games/?tab=all&l=english", session.steam_id);
        let community_headers = request_headers(
            Some(&session.community_cookie_header()),
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            &format!("{COMMUNITY_BASE}/profiles/{}/", session.steam_id),
        );
        let games_reply = self.get(&games_url, &community_headers, "games page")?;
        let (rg_games, display_name) = match games_reply.status {
            200..=299 => (parse_rg_games(&games_reply.body), parse_persona_name(&games_reply.body)),
            300..=399 => {
                if is_login_redirect(games_reply.location.as_deref()) {
                    return Err(NexoraError::Auth(SESSION_EXPIRED_MESSAGE.into()));
                }
                warnings.push("Steam did not return the games page. Playtime was not loaded.".into());
                (Vec::new(), None)
            }
            401 | 403 => return Err(NexoraError::Auth(SESSION_EXPIRED_MESSAGE.into())),
            429 => return Err(NexoraError::Adapter(RATE_LIMITED_MESSAGE.into())),
            status => {
                warnings.push(format!(
                    "Steam could not load the games page. Play time was not updated. (Code {status})"
                ));
                (Vec::new(), None)
            }
        };
        if rg_games.is_empty() && warnings.is_empty() {
            warnings.push("Steam did not share play time. Owned games were kept with no play time.".into());
        }

        // 3. Public store lookup (no cookies) only for games without a real name yet.
        let unknown = apps_needing_details(&dynamicstore.owned_apps, &rg_games, known_titles);
        let appdetails = self.fetch_public_details(&unknown, &mut warnings);

        let owned = merge_owned_games(&dynamicstore.owned_apps, &rg_games, &appdetails, known_titles);
        let unnamed = owned
            .iter()
            .filter(|game| {
                game.platform_game_id
                    .parse::<u32>()
                    .is_ok_and(|id| is_placeholder_title(id, &game.title))
            })
            .count();
        if unnamed > 0 {
            push_warning_once(
                &mut warnings,
                format!(
                    "Steam did not return store names for {unnamed} owned {}. {} show as \"{STEAM_FALLBACK_TITLE}\" and will be tried again on the next load or Refresh.",
                    if unnamed == 1 { "game" } else { "games" },
                    if unnamed == 1 { "It" } else { "They" }
                ),
            );
        }
        let rg_ids: BTreeSet<u32> = rg_games.iter().map(|game| game.appid).collect();
        let playtime_games = owned
            .iter()
            .filter(|game| game.platform_game_id.parse::<u32>().is_ok_and(|id| rg_ids.contains(&id)))
            .count();
        let playtime_missing = owned.len().saturating_sub(playtime_games);
        let display_name = display_name.unwrap_or_else(|| format!("Steam account {}", session.steam_id));
        Ok(SteamWebLibrary {
            account_id: session.steam_id.clone(),
            display_name,
            owned,
            playtime_games,
            playtime_missing,
            warnings,
        })
    }
}

fn push_warning_once(warnings: &mut Vec<String>, warning: String) {
    if !warnings.contains(&warning) {
        warnings.push(warning);
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SteamMetadataReport {
    pub checked: usize,
    pub updated: usize,
    pub remaining: usize,
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// One read-only repair pass for Steam rows that still show a placeholder title or no artwork.
/// Public store data only: no cookies are sent and no Steam account data is changed.
pub fn repair_steam_metadata(
    library: &Library,
    service: &SteamWebService,
    now: DateTime<Utc>,
) -> Result<SteamMetadataReport> {
    let targets = library.steam_metadata_targets()?;
    if targets.is_empty() {
        return Ok(SteamMetadataReport::default());
    }
    let mut warnings = Vec::new();
    let name_ids: Vec<u32> = targets.iter().filter(|target| target.needs_name).map(|target| target.appid).collect();
    let details = service.fetch_public_details(&name_ids, &mut warnings);
    let mut updates = Vec::new();
    let mut remaining = 0usize;
    for target in &targets {
        let found = details.get(&target.appid);
        let resolved_title = if target.needs_name {
            found
                .map(|item| item.name.trim().to_string())
                .filter(|name| !name.is_empty() && !is_placeholder_title(target.appid, name))
        } else {
            None
        };
        if target.needs_name && resolved_title.is_none() {
            remaining += 1;
        }
        let cover_url = if target.needs_cover {
            found
                .and_then(|item| item.header_image.clone())
                .or_else(|| Some(steam_cdn_header_url(target.appid)))
        } else {
            None
        };
        let fallback_title = if target.needs_name
            && resolved_title.is_none()
            && target.title.trim().to_ascii_lowercase() != STEAM_FALLBACK_TITLE.to_ascii_lowercase()
        {
            Some(STEAM_FALLBACK_TITLE.to_string())
        } else {
            None
        };
        let title = resolved_title.or(fallback_title);
        if title.is_some() || cover_url.is_some() {
            updates.push(SteamMetadataUpdate { appid: target.appid, title, cover_url });
        }
    }
    let updated = if updates.is_empty() { 0 } else { library.apply_steam_metadata(&updates, now)? };
    if remaining > 0 {
        push_warning_once(
            &mut warnings,
            format!(
                "Steam did not return store names for {remaining} owned {}. {} show as \"{STEAM_FALLBACK_TITLE}\". Check your internet connection, then press Refresh now in Settings > Steam.",
                if remaining == 1 { "game" } else { "games" },
                if remaining == 1 { "It" } else { "They" }
            ),
        );
    }
    Ok(SteamMetadataReport { checked: targets.len(), updated, remaining, warnings })
}

/// Removes anything that looks like a cookie header from transport errors before surfacing them.
fn sanitize_message(message: &str) -> String {
    if let Some(index) = message.to_ascii_lowercase().find("steamloginsecure=") {
        format!("{}[redacted]", &message[..index])
    } else {
        message.to_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SteamWebSyncReport {
    pub account_id: String,
    pub display_name: String,
    pub owned_games: usize,
    pub playtime_games: usize,
    pub synced_at: String,
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// Runs one user-triggered sync and writes the result into the local SQLite library.
pub fn sync_steam_web_library(
    library: &Library,
    db: &Database,
    service: &SteamWebService,
    session: &SteamWebSession,
    now: DateTime<Utc>,
) -> Result<SteamWebSyncReport> {
    let known_titles = library.steam_known_titles()?;
    let fetched = match service.fetch_library(session, &known_titles) {
        Ok(fetched) => fetched,
        Err(error) => {
            if matches!(error, NexoraError::Auth(_)) {
                // The stored cookies no longer work. Reflect that in the UI state.
                let _ = library.set_platform_connection_state(Platform::Steam, "expired", now);
            }
            return Err(error);
        }
    };
    let (_, _) = library.apply_verified_ownership(
        Platform::Steam,
        &fetched.account_id,
        &fetched.display_name,
        STEAM_WEB_SESSION_METHOD,
        &fetched.owned,
        now,
    )?;
    let _ = db.record_activity(
        "steam_web_library_synced",
        &serde_json::json!({
            "ownedGames": fetched.owned.len(),
            "playtimeGames": fetched.playtime_games,
            // Never include cookies, tokens, or SteamID here.
        }),
    );
    Ok(SteamWebSyncReport {
        account_id: fetched.account_id,
        display_name: fetched.display_name,
        owned_games: fetched.owned.len(),
        playtime_games: fetched.playtime_games,
        synced_at: rfc3339(now),
        warnings: fetched.warnings,
    })
}

/// Marks a Steam web account as disconnected after its cookies are deleted.
pub fn mark_steam_disconnected(library: &Library, now: DateTime<Utc>) -> Result<()> {
    library.set_platform_connection_state(Platform::Steam, "revoked", now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::MemorySecretStore;
    use std::sync::Mutex;

    fn cookie(name: &str, value: &str, domain: &str) -> WebviewCookie {
        WebviewCookie { name: name.into(), value: value.into(), domain: domain.into(), path: "/".into() }
    }

    fn session() -> SteamWebSession {
        SteamWebSession {
            steam_id: "76561198000000001".into(),
            store_login_secure: "76561198000000001%7C%7CSECRETSTORE".into(),
            community_login_secure: Some("76561198000000001%7C%7CSECRETCOMMUNITY".into()),
            store_session_id: Some("store123".into()),
            community_session_id: Some("community456".into()),
            refresh_token: Some("refresh789".into()),
        }
    }

    #[test]
    fn dynamicstore_parser_reads_owned_apps_and_packages() {
        let body = r#"{"rgOwnedApps":[440,620,"730",0],"rgOwnedPackages":[1,2],"rgWishlist":[999]}"#;
        let parsed = parse_dynamicstore(body).unwrap();
        assert_eq!(parsed.owned_apps, vec![440, 620, 730, 0]);
        assert_eq!(parsed.owned_packages, vec![1, 2]);

        let wrapped = ")]}'\n{\"rgOwnedApps\":[],\"rgOwnedPackages\":[7]}";
        assert_eq!(parse_dynamicstore(wrapped).unwrap().owned_apps, Vec::<u32>::new());
    }

    #[test]
    fn dynamicstore_reports_expired_sign_in_for_login_page_or_missing_apps() {
        for body in ["<html>login</html>", "{}", "{\"rgOwnedPackages\":[]}", "{\"rgOwnedApps\":[],\"rgOwnedPackages\":[]}"] {
            let error = parse_dynamicstore(body).unwrap_err();
            assert!(matches!(error, NexoraError::Auth(_)), "body: {body}");
            assert_eq!(error.to_string(), format!("Sign-in failed. {SESSION_EXPIRED_MESSAGE}"));
        }
        assert!(matches!(parse_dynamicstore("not json").unwrap_err(), NexoraError::Adapter(_)));
        assert!(matches!(parse_dynamicstore(r#"{"rgOwnedApps":"nope"}"#).unwrap_err(), NexoraError::Adapter(_)));
    }

    #[test]
    fn rggames_parser_reads_appid_name_playtime_and_icon() {
        let html = r#"<html><script>var g_rgProfileData = {"personaname":"Nova","steamid":"76561198000000001"};
        var rgGames = [{"appid":440,"name":"Team Fortress 2","playtime_forever":321,"img_icon_url":"abc123"},
        {"appid":620,"name":"Portal 2","playtime_forever":0},{"appid":"730","name":"CS [bracket] \"quoted\"","playtime_forever":"55"}];
        var other = [1,2,3];</script></html>"#;
        let games = parse_rg_games(html);
        assert_eq!(games.len(), 3);
        assert_eq!(games[0], RgGame { appid: 440, name: Some("Team Fortress 2".into()), playtime_forever: Some(321), img_icon_url: Some("abc123".into()) });
        assert_eq!(games[1].playtime_forever, Some(0));
        assert_eq!(games[2].appid, 730);
        assert_eq!(games[2].name.as_deref(), Some("CS [bracket] \"quoted\""));
        assert_eq!(games[2].playtime_forever, Some(55));
        assert_eq!(parse_persona_name(html).as_deref(), Some("Nova"));
    }

    #[test]
    fn rggames_parser_is_graceful_when_array_is_missing_or_broken() {
        assert!(parse_rg_games("<html>private or sign-in page</html>").is_empty());
        assert!(parse_rg_games("var rgGames = [{\"appid\": 440, ").is_empty());
        assert!(parse_rg_games("var rgGames = [1,2,3];").is_empty());
        assert_eq!(parse_persona_name("<title>Steam Community :: Nova :: Games</title>").as_deref(), Some("Nova"));
        assert_eq!(parse_persona_name("<title>Steam Community :: Nova</title>").as_deref(), Some("Nova"));
        assert_eq!(parse_persona_name("<html></html>"), None);
    }

    #[test]
    fn rggames_parser_reads_profile_gameslist_attribute_and_app_context_data() {
        let json = r#"{"rgGames":[{"appid":440,"name":"Team Fortress 2","playtime_forever":321,"img_icon_url":"abc123"},{"appid":620,"name":"Portal 2","playtime_forever":0}]}"#;
        let escaped = json.replace('"', "&quot;");
        let html = format!(
            r#"<div id="gameslist_config" data-profile-gameslist="{escaped}"></div>"#
        );
        let games = parse_rg_games(&html);
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].appid, 440);
        assert_eq!(games[0].name.as_deref(), Some("Team Fortress 2"));
        assert_eq!(games[0].playtime_forever, Some(321));
        assert_eq!(games[0].img_icon_url.as_deref(), Some("abc123"));
        assert_eq!(games[1].playtime_forever, Some(0));

        let context_html = r#"<script>var g_rgAppContextData = {"440":{"appid":440,"name":"Team Fortress 2"},"620":{"appid":620,"name":"Portal 2","playtime_forever":25}};</script>"#;
        let games = parse_rg_games(context_html);
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].name.as_deref(), Some("Team Fortress 2"));
        assert_eq!(games[1].name.as_deref(), Some("Portal 2"));
        assert_eq!(games[1].playtime_forever, Some(25));
    }

    #[test]
    fn appdetails_parser_keeps_successful_entries_only() {
        let body = r#"{
            "440": {"success": true, "data": {"name": "Team Fortress 2", "header_image": "https://cdn.example/440.jpg"}},
            "620": {"success": false},
            "730": {"success": true, "data": {"name": ""}}
        }"#;
        let parsed = parse_appdetails(body);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[&440].name, "Team Fortress 2");
        assert_eq!(parsed[&440].header_image.as_deref(), Some("https://cdn.example/440.jpg"));
    }

    #[test]
    fn appdetails_parser_reads_real_shaped_response_and_store_browse_fallback() {
        let body = r#"{
            "730": {
                "success": true,
                "data": {
                    "type": "game",
                    "name": "Counter-Strike 2",
                    "steam_appid": 730,
                    "required_age": 0,
                    "is_free": true,
                    "short_description": "For over two decades, Counter-Strike has offered an elite competitive experience.",
                    "developers": ["Valve"],
                    "publishers": ["Valve"],
                    "header_image": "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/730/header.jpg",
                    "capsule_image": "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/730/capsule_231x87.jpg"
                }
            },
            "999999": {"success": false}
        }"#;
        let parsed = parse_appdetails(body);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[&730].name, "Counter-Strike 2");
        assert_eq!(
            parsed[&730].header_image.as_deref(),
            Some("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/730/header.jpg")
        );

        let browse = r#"{"response":{"store_items":[{"item_type":0,"id":730,"success":1,"visible":true,"name":"Counter-Strike 2","appid":730},{"success":0,"appid":999999}]}}"#;
        let parsed = parse_store_browse_items(browse);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[&730].name, "Counter-Strike 2");
        assert_eq!(
            parsed[&730].header_image.as_deref(),
            Some(steam_cdn_header_url(730).as_str())
        );
    }

    #[test]
    fn appdetails_url_requests_one_app_id_at_a_time() {
        assert_eq!(appdetails_url(730), format!("{APPSTORES_BASE}?appids=730&filters=basic&l=english"));
        assert_eq!(appdetails_url(101), format!("{APPSTORES_BASE}?appids=101&filters=basic&l=english"));
        assert_eq!(appdetails_url(440).matches("appids=").count(), 1);
    }

    #[test]
    fn store_browse_parser_reads_names_and_asset_header_urls() {
        let body = r#"{
            "response": {
                "store_items": [
                    {
                        "item_type": 0,
                        "id": 730,
                        "success": 1,
                        "visible": true,
                        "name": "Counter-Strike 2",
                        "appid": 730,
                        "assets": {
                            "asset_url_format": "steam/apps/730/${FILENAME}?t=1793054556",
                            "header": "162664aa5da85f418105350c5d67ca565f6c3713/header.jpg"
                        }
                    },
                    {"item_type": 0, "id": 578, "success": 15, "visible": false, "name": "", "appid": 0},
                    {"success": 1, "id": 440, "name": "Team Fortress 2"},
                    {"success": 0, "appid": 999999, "name": "Hidden"}
                ]
            }
        }"#;
        let parsed = parse_store_browse_items(body);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[&730].name, "Counter-Strike 2");
        assert_eq!(
            parsed[&730].header_image.as_deref(),
            Some(steam_cdn_header_url(730).as_str())
        );
        assert_eq!(parsed[&440].name, "Team Fortress 2");
        assert_eq!(
            parsed[&440].header_image.as_deref(),
            Some(steam_cdn_header_url(440).as_str()),
            "every named store item uses the simple public header path"
        );
        assert!(parse_store_browse_items("not json").is_empty());
    }

    #[test]
    fn store_browse_url_batches_ids_into_one_json_parameter() {
        let ids: Vec<u32> = (101..=120).collect();
        let url = store_browse_url(&ids);
        assert!(url.starts_with(APPSTORES_BROWSE_BASE));
        let mut parsed = url::Url::parse(&url).unwrap();
        let input_json = parsed
            .query_pairs()
            .find(|(key, _)| key == "input_json")
            .map(|(_, value)| value.into_owned())
            .unwrap();
        let value: Value = serde_json::from_str(&input_json).unwrap();
        assert_eq!(value["ids"].as_array().unwrap().len(), 20);
        assert_eq!(value["ids"][0]["appid"], 101);
        assert_eq!(value["data_request"]["include_assets"], true);
        assert_eq!(value["context"]["country_code"], "US");
    }

    #[test]
    fn playtime_merge_keeps_every_owned_app_and_falls_back_to_zero() {
        let rg_games = vec![
            RgGame { appid: 440, name: Some("Team Fortress 2".into()), playtime_forever: Some(321), img_icon_url: Some("hash440".into()) },
            RgGame { appid: 620, name: Some("Portal 2".into()), playtime_forever: None, img_icon_url: None },
        ];
        let mut appdetails = BTreeMap::new();
        appdetails.insert(730, AppDetails { name: "Counter-Strike 2".into(), header_image: Some("https://cdn.example/730.jpg".into()) });
        let mut known = BTreeMap::new();
        known.insert(10, "Cached Title".to_string());
        known.insert(99, "Steam app 99".to_string());
        let owned = merge_owned_games(&[440, 620, 730, 10, 440, 99], &rg_games, &appdetails, &known);
        assert_eq!(owned.len(), 5, "duplicates are removed and every owned app is kept");
        assert_eq!(owned[0], OwnedGame {
            platform_game_id: "440".into(),
            title: "Team Fortress 2".into(),
            playtime_minutes: Some(321),
            cover_url: Some(steam_cdn_header_url(440)),
        });
        assert_eq!(owned[1].title, "Portal 2");
        assert_eq!(owned[1].playtime_minutes, Some(0));
        assert_eq!(owned[1].cover_url.as_deref(), Some(steam_cdn_header_url(620).as_str()));
        assert_eq!(owned[2].title, "Counter-Strike 2");
        assert_eq!(owned[2].playtime_minutes, Some(0), "a game missing from rgGames keeps playtime 0");
        assert_eq!(owned[2].cover_url.as_deref(), Some("https://cdn.example/730.jpg"));
        assert_eq!(owned[3].title, "Cached Title");
        assert_eq!(owned[3].cover_url.as_deref(), Some(steam_cdn_header_url(10).as_str()));
        assert_eq!(owned[4].title, STEAM_FALLBACK_TITLE, "an unresolved game never shows its raw app ID");
        assert_eq!(owned[4].cover_url.as_deref(), Some(steam_cdn_header_url(99).as_str()));

        let unknown = apps_needing_details(&[440, 620, 730, 10, 99, 99], &rg_games, &known);
        assert_eq!(unknown, vec![730, 99], "placeholder cache entries still need details");
        assert!(is_placeholder_title(99, "Steam 99"));
        assert!(is_placeholder_title(730, "Steam app 730"));
        assert!(is_placeholder_title(730, "steam app 730"));
        assert!(is_placeholder_title(730, "Steam game"));
        assert!(is_placeholder_title(730, "steam game"));
        assert!(!is_placeholder_title(730, "Counter-Strike 2"));
        assert!(!is_placeholder_title(730, "Steam game 2"));
    }

    #[test]
    fn unresolved_steam_apps_are_not_merged_by_their_fallback_title() {
        let db = Database::open_in_memory().unwrap();
        let library = Library::new(db);
        let now = DateTime::parse_from_rfc3339("2026-12-20T12:00:00Z").unwrap().with_timezone(&Utc);
        let owned = vec![
            OwnedGame { platform_game_id: "730".into(), title: STEAM_FALLBACK_TITLE.into(), playtime_minutes: Some(0), cover_url: Some(steam_cdn_header_url(730)) },
            OwnedGame { platform_game_id: "440".into(), title: STEAM_FALLBACK_TITLE.into(), playtime_minutes: Some(0), cover_url: Some(steam_cdn_header_url(440)) },
        ];
        library
            .apply_verified_ownership(Platform::Steam, "76561198000000001", "Nova", STEAM_WEB_SESSION_METHOD, &owned, now)
            .unwrap();
        let games = library.list_games(&Default::default()).unwrap();
        assert_eq!(games.len(), 2, "two unnamed apps stay two separate library rows");
        assert!(games.iter().all(|game| game.title == STEAM_FALLBACK_TITLE));
        assert_eq!(library.steam_metadata_targets().unwrap().len(), 2);
    }

    #[test]
    fn session_extraction_keeps_only_needed_cookies_and_validates_steam_id() {
        let cookies = vec![
            cookie("steamLoginSecure", "76561198000000001%7C%7CSECRET", ".steampowered.com"),
            cookie("steamLoginSecure", "76561198000000001%7C%7CSECRETC", ".steamcommunity.com"),
            cookie("sessionid", "storesid", "store.steampowered.com"),
            cookie("sessionid", "communitysid", ".steamcommunity.com"),
            cookie("steamRefresh_steam", "refresh", ".steampowered.com"),
            cookie("birthtime", "123", ".steampowered.com"),
        ];
        let session = SteamWebSession::from_cookies(&cookies).unwrap();
        assert_eq!(session.steam_id, "76561198000000001");
        assert_eq!(session.store_login_secure, "76561198000000001%7C%7CSECRET");
        assert_eq!(session.store_session_id.as_deref(), Some("storesid"));
        assert_eq!(session.community_session_id.as_deref(), Some("communitysid"));
        assert_eq!(session.refresh_token.as_deref(), Some("refresh"));
        let store_header = session.store_cookie_header();
        assert!(store_header.contains("steamLoginSecure=76561198000000001%7C%7CSECRET"));
        assert!(store_header.contains("sessionid=storesid"));
        assert!(store_header.contains("steamRefresh_steam=refresh"));
        assert!(!store_header.contains("birthtime"));
        let community_header = session.community_cookie_header();
        assert!(community_header.contains("sessionid=communitysid"));
        assert!(community_header.contains("SECRETC"));
        assert!(!format!("{session:?}").contains("SECRET"), "Debug never prints cookie values");

        assert!(SteamWebSession::from_cookies(&[]).is_err());
        assert!(SteamWebSession::from_cookies(&[cookie("sessionid", "only", ".steampowered.com")]).is_err());
        // A cookie with a bad SteamID cannot start a session.
        let bad = vec![cookie("steamLoginSecure", "123%7C%7Ctoken", ".steampowered.com")];
        assert!(SteamWebSession::from_cookies(&bad).is_err());
    }

    #[test]
    fn session_vault_round_trips_in_memory_and_clears() {
        let store = Arc::new(MemorySecretStore::default());
        let vault = SteamWebSessionVault::new(store.clone());
        assert!(vault.load().unwrap().is_none());
        vault.save(&session()).unwrap();
        assert_eq!(vault.load().unwrap().unwrap(), session());
        assert!(store.read().unwrap().unwrap().contains("steamId"), "session stays in the secret store only");
        vault.clear().unwrap();
        assert!(vault.load().unwrap().is_none());
        let invalid = SteamWebSession { steam_id: "123".into(), ..session() };
        assert!(vault.save(&invalid).is_err());
    }

    #[derive(Clone)]
    struct FakeBrowser {
        replies: Arc<Mutex<BTreeMap<String, HttpReply>>>,
        seen: Arc<Mutex<Vec<(String, BTreeMap<String, String>)>>>,
    }

    impl FakeBrowser {
        fn new(replies: Vec<(&str, HttpReply)>) -> Self {
            let map = replies.into_iter().map(|(key, reply)| (key.to_string(), reply)).collect();
            Self { replies: Arc::new(Mutex::new(map)), seen: Arc::new(Mutex::new(Vec::new())) }
        }

        fn reply(&self, key: &str) -> HttpReply {
            self.replies
                .lock()
                .unwrap()
                .get(key)
                .cloned()
                .unwrap_or_else(|| HttpReply { status: 404, location: None, body: "not found".into() })
        }
    }

    impl BrowserHttp for FakeBrowser {
        fn get(&self, url: &str, headers: &BTreeMap<String, String>) -> Result<HttpReply> {
            self.seen.lock().unwrap().push((url.to_string(), headers.clone()));
            if url.starts_with(DYNAMICSTORE_URL) {
                return Ok(self.reply("dynamicstore"));
            }
            if url.starts_with(COMMUNITY_BASE) {
                return Ok(self.reply("games"));
            }
            if url.starts_with(APPSTORES_BASE) {
                return Ok(self.reply("appdetails"));
            }
            if url.starts_with(APPSTORES_BROWSE_BASE) {
                let reply = self.reply("browse");
                if reply.status == 200 {
                    let ids: BTreeSet<u32> = url::Url::parse(url)
                        .ok()
                        .and_then(|parsed| {
                            parsed
                                .query_pairs()
                                .find(|(key, _)| key == "input_json")
                                .map(|(_, value)| value.into_owned())
                        })
                        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
                        .and_then(|value| {
                            value.get("ids").and_then(Value::as_array).map(|items| {
                                items
                                    .iter()
                                    .filter_map(|item| item.get("appid").and_then(Value::as_u64).map(|id| id as u32))
                                    .collect()
                            })
                        })
                        .unwrap_or_default();
                    if let Ok(Value::Object(mut root)) = serde_json::from_str::<Value>(&reply.body) {
                        if let Some(items) = root
                            .get_mut("response")
                            .and_then(|response| response.get_mut("store_items"))
                            .and_then(Value::as_array_mut)
                        {
                            items.retain(|item| {
                                item.get("appid")
                                    .and_then(Value::as_u64)
                                    .is_some_and(|id| ids.contains(&(id as u32)))
                            });
                            let filtered = HttpReply {
                                status: reply.status,
                                location: reply.location.clone(),
                                body: Value::Object(root).to_string(),
                            };
                            return Ok(filtered);
                        }
                    }
                }
                return Ok(reply);
            }
            Err(NexoraError::Adapter("unexpected test URL".into()))
        }
    }

    const DYNAMICSTORE_BODY: &str = r#"{"rgOwnedApps":[440,620,730],"rgOwnedPackages":[]}"#;
    const GAMES_BODY: &str = r#"<title>Steam Community :: Nova</title>
        <script>var g_rgProfileData = {"personaname":"Nova","steamid":"76561198000000001"};
        var rgGames = [{"appid":440,"name":"Team Fortress 2","playtime_forever":321,"img_icon_url":"h440"},
        {"appid":620,"name":"Portal 2","playtime_forever":12,"img_icon_url":"h620"}];</script>"#;
    const APPDETAILS_BODY: &str = r#"{"730":{"success":true,"data":{"name":"Counter-Strike 2","header_image":"https://cdn.example/730.jpg"}}}"#;

    fn ok(body: &str) -> HttpReply {
        HttpReply { status: 200, location: None, body: body.into() }
    }

    #[test]
    fn fetch_makes_one_dynamicstore_one_games_and_one_store_browse_request() {
        let browse = r#"{"response":{"store_items":[{"appid":730,"success":1,"name":"Counter-Strike 2","assets":{"asset_url_format":"steam/apps/730/${FILENAME}?t=1","header":"h/header.jpg"}}]}}"#;
        let browser = FakeBrowser::new(vec![
            ("dynamicstore", ok(DYNAMICSTORE_BODY)),
            ("games", ok(GAMES_BODY)),
            ("browse", ok(browse)),
        ]);
        let service = SteamWebService::with_http(Arc::new(browser.clone()));
        let fetched = service.fetch_library(&session(), &BTreeMap::new()).unwrap();
        assert_eq!(fetched.account_id, "76561198000000001");
        assert_eq!(fetched.display_name, "Nova");
        assert_eq!(fetched.owned.len(), 3);
        assert_eq!(fetched.playtime_games, 2);
        assert_eq!(fetched.playtime_missing, 1);
        assert_eq!(fetched.owned[0].playtime_minutes, Some(321));
        assert_eq!(fetched.owned[2].title, "Counter-Strike 2");
        assert_eq!(fetched.owned[2].playtime_minutes, Some(0));
        assert_eq!(
            fetched.owned[2].cover_url.as_deref(),
            Some(steam_cdn_header_url(730).as_str())
        );
        assert!(fetched.warnings.is_empty());

        let seen = browser.seen.lock().unwrap();
        assert_eq!(seen.len(), 3, "no retries or extra requests");
        assert_eq!(seen[0].0, DYNAMICSTORE_URL);
        assert_eq!(seen[0].1.get("Cookie").unwrap(), &session().store_cookie_header());
        assert_eq!(seen[1].0, "https://steamcommunity.com/profiles/76561198000000001/games/?tab=all&l=english");
        assert_eq!(seen[1].1.get("Cookie").unwrap(), &session().community_cookie_header());
        assert!(seen[2].0.starts_with(APPSTORES_BROWSE_BASE));
        assert!(!seen[2].1.contains_key("Cookie"), "public store requests never carry Steam cookies");
        assert!(seen.iter().all(|(url, headers)| url.starts_with("https://") && headers.contains_key("Referer")));
    }

    #[test]
    fn store_lookup_batches_by_fifty_and_falls_back_to_single_appdetails() {
        let owned: Vec<u32> = (101..=225).collect();
        let dynamic = serde_json::json!({"rgOwnedApps": &owned, "rgOwnedPackages": []}).to_string();
        let browse_items: Vec<_> = owned
            .iter()
            .filter(|id| **id != 125)
            .map(|id| serde_json::json!({"appid": id, "success": 1, "name": format!("Store Game {id}")}))
            .collect();
        let browse = serde_json::json!({"response": {"store_items": browse_items}}).to_string();
        let appdetails = r#"{"125":{"success":true,"data":{"name":"Detail Game 125","header_image":"https://cdn.example/125.jpg"}}}"#;
        let browser = FakeBrowser::new(vec![
            ("dynamicstore", ok(&dynamic)),
            ("games", ok("<html>no games data</html>")),
            ("browse", ok(&browse)),
            ("appdetails", ok(appdetails)),
        ]);
        let service = SteamWebService::with_http(Arc::new(browser.clone()));
        let fetched = service.fetch_library(&session(), &BTreeMap::new()).unwrap();
        assert_eq!(fetched.owned.len(), 125);
        assert_eq!(fetched.owned[0].title, "Store Game 101");
        assert_eq!(fetched.owned[0].cover_url.as_deref(), Some(steam_cdn_header_url(101).as_str()));
        assert_eq!(fetched.owned[23].title, "Store Game 124");
        assert_eq!(fetched.owned[24].title, "Detail Game 125");
        assert_eq!(fetched.owned[24].cover_url.as_deref(), Some("https://cdn.example/125.jpg"));
        assert_eq!(fetched.owned[124].title, "Store Game 225");
        let seen = browser.seen.lock().unwrap();
        let browse_urls: Vec<&str> = seen
            .iter()
            .filter(|(url, _)| url.starts_with(APPSTORES_BROWSE_BASE))
            .map(|(url, _)| url.as_str())
            .collect();
        assert_eq!(browse_urls.len(), 3, "125 apps use three batches of at most 50");
        let batch_len = |url: &str| {
            let mut parsed = url::Url::parse(url).unwrap();
            let raw = parsed.query_pairs().find(|(key, _)| key == "input_json").unwrap().1.into_owned();
            let value: Value = serde_json::from_str(&raw).unwrap();
            value["ids"].as_array().unwrap().len()
        };
        assert_eq!(browse_urls.iter().map(|url| batch_len(url)).collect::<Vec<_>>(), vec![50, 50, 25]);
        let appdetails_urls: Vec<&str> = seen
            .iter()
            .filter(|(url, _)| url.starts_with(APPSTORES_BASE))
            .map(|(url, _)| url.as_str())
            .collect();
        assert_eq!(appdetails_urls, vec![appdetails_url(125).as_str()]);
    }

    #[test]
    fn refresh_replaces_saved_placeholder_title_and_sets_header_image() {
        let db = Database::open_in_memory().unwrap();
        let library = Library::new(db.clone());
        let now = DateTime::parse_from_rfc3339("2026-12-20T12:00:00Z").unwrap().with_timezone(&Utc);
        library
            .apply_verified_ownership(
                Platform::Steam,
                "76561198000000001",
                "Nova",
                STEAM_WEB_SESSION_METHOD,
                &[OwnedGame {
                    platform_game_id: "730".into(),
                    title: "Steam 730".into(),
                    playtime_minutes: Some(0),
                    cover_url: None,
                }],
                now,
            )
            .unwrap();
        assert!(library.steam_known_titles().unwrap().is_empty(), "placeholders are not cached titles");
        let browser = FakeBrowser::new(vec![
            ("dynamicstore", ok(r#"{"rgOwnedApps":[730],"rgOwnedPackages":[]}"#)),
            ("games", ok("<html>no games data</html>")),
            ("browse", ok(r#"{"response":{"store_items":[{"appid":730,"success":1,"name":"Counter-Strike 2"}]}}"#)),
        ]);
        let service = SteamWebService::with_http(Arc::new(browser));
        let report = sync_steam_web_library(&library, &db, &service, &session(), now).unwrap();
        assert_eq!(report.owned_games, 1);
        let games = library.list_games(&Default::default()).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].title, "Counter-Strike 2");
        assert_eq!(games[0].cover_url.as_deref(), Some(steam_cdn_header_url(730).as_str()));
        let conn = db.lock().unwrap();
        let identity_title: String = conn
            .query_row("SELECT title FROM game_identities WHERE platform_game_id = '730'", [], |row| row.get(0))
            .unwrap();
        assert_eq!(identity_title, "Counter-Strike 2");
        drop(conn);
        assert_eq!(library.steam_known_titles().unwrap().get(&730).map(String::as_str), Some("Counter-Strike 2"));
    }

    #[test]
    fn cached_titles_skip_appdetails_requests() {
        let browser = FakeBrowser::new(vec![
            ("dynamicstore", ok(DYNAMICSTORE_BODY)),
            ("games", ok(r#"var rgGames = [{"appid":440,"name":"Team Fortress 2","playtime_forever":5}];"#)),
        ]);
        let service = SteamWebService::with_http(Arc::new(browser.clone()));
        let known = BTreeMap::from([
            (620, "Portal 2".to_string()),
            (730, "Counter-Strike 2".to_string()),
        ]);
        let fetched = service.fetch_library(&session(), &known).unwrap();
        assert_eq!(fetched.owned.len(), 3);
        assert_eq!(fetched.owned[1].title, "Portal 2");
        assert_eq!(fetched.owned[2].title, "Counter-Strike 2");
        assert_eq!(fetched.owned[1].playtime_minutes, Some(0));
        let seen = browser.seen.lock().unwrap();
        assert_eq!(seen.len(), 2, "no appdetails call when titles are already cached");
        assert!(seen.iter().all(|(url, _)| !url.starts_with(APPSTORES_BASE)));
    }

    #[test]
    fn broken_games_page_falls_back_to_owned_games_with_zero_playtime() {
        let browser = FakeBrowser::new(vec![
            ("dynamicstore", ok(r#"{"rgOwnedApps":[440],"rgOwnedPackages":[]}"#)),
            ("games", HttpReply { status: 503, location: None, body: "down".into() }),
            ("appdetails", ok(APPDETAILS_BODY)),
        ]);
        let service = SteamWebService::with_http(Arc::new(browser.clone()));
        let fetched = service.fetch_library(&session(), &BTreeMap::new()).unwrap();
        assert_eq!(fetched.owned.len(), 1);
        assert_eq!(fetched.owned[0].title, STEAM_FALLBACK_TITLE, "an unresolved game shows the app-ID-free fallback");
        assert!(!fetched.owned[0].title.contains("440"));
        assert_eq!(fetched.owned[0].playtime_minutes, Some(0));
        assert_eq!(fetched.playtime_games, 0);
        assert_eq!(fetched.owned[0].cover_url.as_deref(), Some(steam_cdn_header_url(440).as_str()));
        assert!(!fetched.warnings.is_empty());
    }

    #[test]
    fn production_csp_allows_steam_cdn_images() {
        let config: Value = serde_json::from_str(include_str!("../../../apps/desktop/src-tauri/tauri.conf.json")).unwrap();
        let csp = config["app"]["security"]["csp"].as_str().unwrap();
        let img_src = csp
            .split(';')
            .map(str::trim)
            .find(|directive| directive.starts_with("img-src "))
            .expect("production CSP has an img-src directive");
        assert!(img_src.split_whitespace().any(|source| source == "https:"), "img-src must allow https images: {img_src}");
        assert!(steam_cdn_header_url(730).starts_with("https://cdn.cloudflare.steamstatic.com/"));
        assert!(CDN_HEADER_BASE.starts_with("https://"));
    }

    #[test]
    fn repair_updates_placeholder_rows_and_fills_missing_artwork_once() {
        let db = Database::open_in_memory().unwrap();
        let library = Library::new(db.clone());
        let now = DateTime::parse_from_rfc3339("2026-12-20T12:00:00Z").unwrap().with_timezone(&Utc);
        library
            .apply_verified_ownership(
                Platform::Steam,
                "76561198000000001",
                "Nova",
                STEAM_WEB_SESSION_METHOD,
                &[
                    OwnedGame {
                        platform_game_id: "730".into(),
                        title: "Steam app 730".into(),
                        playtime_minutes: Some(0),
                        cover_url: None,
                    },
                    OwnedGame {
                        platform_game_id: "440".into(),
                        title: "Team Fortress 2".into(),
                        playtime_minutes: Some(0),
                        cover_url: None,
                    },
                ],
                now,
            )
            .unwrap();
        assert_eq!(library.steam_metadata_targets().unwrap().len(), 2);
        let browse = r#"{"response":{"store_items":[{"appid":730,"success":1,"name":"Counter-Strike 2","assets":{"asset_url_format":"steam/apps/730/${FILENAME}?t=1","header":"h/header.jpg"}}]}}"#;
        let browser = FakeBrowser::new(vec![("browse", ok(browse))]);
        let service = SteamWebService::with_http(Arc::new(browser.clone()));
        let report = repair_steam_metadata(&library, &service, now).unwrap();
        assert_eq!(report.checked, 2);
        assert_eq!(report.updated, 2);
        assert_eq!(report.remaining, 0);
        assert!(report.warnings.is_empty());
        let games = library.list_games(&Default::default()).unwrap();
        let cs2 = games.iter().find(|game| game.title == "Counter-Strike 2").unwrap();
        assert_eq!(cs2.cover_url.as_deref(), Some(steam_cdn_header_url(730).as_str()));
        let tf2 = games.iter().find(|game| game.title == "Team Fortress 2").unwrap();
        assert_eq!(tf2.cover_url.as_deref(), Some(steam_cdn_header_url(440).as_str()));
        assert!(library.steam_metadata_targets().unwrap().is_empty(), "a resolved library makes no targets");
        assert_eq!(browser.seen.lock().unwrap().len(), 1, "one store request names the unresolved app");

        let second = repair_steam_metadata(&library, &service, now).unwrap();
        assert_eq!(second, SteamMetadataReport::default());
        assert_eq!(browser.seen.lock().unwrap().len(), 1, "a clean library makes no requests");
    }

    #[test]
    fn saved_steam_cover_urls_are_checked_for_legacy_and_broken_cdn_paths() {
        assert!(needs_steam_cover(730, None));
        assert!(needs_steam_cover(730, Some("  ")));
        assert!(needs_steam_cover(730, Some("http://cdn.example/730.jpg")));
        assert!(needs_steam_cover(
            730,
            Some("https://media.steampowered.com/steamcommunity/public/images/apps/730/icon.jpg")
        ));
        assert!(
            needs_steam_cover(730, Some("https://cdn.cloudflare.steamstatic.com/steam/apps/730/162664aa/header.jpg?t=1")),
            "the old hashed asset path returns 404 and must be repaired"
        );
        assert!(!needs_steam_cover(730, Some(&steam_cdn_header_url(730))));
        assert!(!needs_steam_cover(730, Some("https://cdn.cloudflare.steamstatic.com/steam/apps/730/header.jpg?t=1")));
        assert!(!needs_steam_cover(
            730,
            Some("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/730/header.jpg?t=1")
        ));
        assert_eq!(steam_cdn_header_url(730), "https://cdn.cloudflare.steamstatic.com/steam/apps/730/header.jpg");
    }

    #[test]
    fn repair_replaces_a_broken_hashed_cdn_cover_without_extra_requests() {
        let db = Database::open_in_memory().unwrap();
        let library = Library::new(db.clone());
        let now = DateTime::parse_from_rfc3339("2026-12-20T12:00:00Z").unwrap().with_timezone(&Utc);
        library
            .apply_verified_ownership(
                Platform::Steam,
                "76561198000000001",
                "Nova",
                STEAM_WEB_SESSION_METHOD,
                &[OwnedGame {
                    platform_game_id: "730".into(),
                    title: "Counter-Strike 2".into(),
                    playtime_minutes: Some(0),
                    cover_url: Some("https://cdn.cloudflare.steamstatic.com/steam/apps/730/162664aa/header.jpg?t=1".into()),
                }],
                now,
            )
            .unwrap();
        let targets = library.steam_metadata_targets().unwrap();
        assert_eq!(targets.len(), 1);
        assert!(!targets[0].needs_name);
        assert!(targets[0].needs_cover);
        let browser = FakeBrowser::new(Vec::new());
        let service = SteamWebService::with_http(Arc::new(browser.clone()));
        let report = repair_steam_metadata(&library, &service, now).unwrap();
        assert_eq!(report.checked, 1);
        assert_eq!(report.updated, 1);
        assert_eq!(report.remaining, 0);
        assert!(report.warnings.is_empty());
        assert!(browser.seen.lock().unwrap().is_empty(), "a known name needs no store request");
        let games = library.list_games(&Default::default()).unwrap();
        assert_eq!(games[0].cover_url.as_deref(), Some(steam_cdn_header_url(730).as_str()));
        assert!(library.steam_metadata_targets().unwrap().is_empty());
    }

    #[test]
    fn repair_keeps_fallback_title_and_reports_why_when_lookup_fails() {
        let db = Database::open_in_memory().unwrap();
        let library = Library::new(db.clone());
        let now = DateTime::parse_from_rfc3339("2026-12-20T12:00:00Z").unwrap().with_timezone(&Utc);
        library
            .apply_verified_ownership(
                Platform::Steam,
                "76561198000000001",
                "Nova",
                STEAM_WEB_SESSION_METHOD,
                &[OwnedGame {
                    platform_game_id: "730".into(),
                    title: "Steam app 730".into(),
                    playtime_minutes: Some(0),
                    cover_url: None,
                }],
                now,
            )
            .unwrap();
        let browser = FakeBrowser::new(vec![("browse", HttpReply { status: 503, location: None, body: "down".into() })]);
        let service = SteamWebService::with_http(Arc::new(browser));
        let report = repair_steam_metadata(&library, &service, now).unwrap();
        assert_eq!(report.remaining, 1);
        assert_eq!(report.updated, 1, "the raw placeholder is replaced by the safe fallback");
        assert!(!report.warnings.is_empty());
        let games = library.list_games(&Default::default()).unwrap();
        assert_eq!(games[0].title, STEAM_FALLBACK_TITLE);
        assert_eq!(games[0].cover_url.as_deref(), Some(steam_cdn_header_url(730).as_str()));
        assert_eq!(library.steam_metadata_targets().unwrap().len(), 1, "the fallback title is retried next load");
    }

    #[test]
    fn login_redirect_and_rate_limit_stop_immediately_with_clear_messages() {
        let redirect = FakeBrowser::new(vec![(
            "dynamicstore",
            HttpReply { status: 302, location: Some("https://store.steampowered.com/login/".into()), body: String::new() },
        )]);
        let error = SteamWebService::with_http(Arc::new(redirect.clone()))
            .fetch_library(&session(), &BTreeMap::new())
            .unwrap_err();
        assert!(matches!(error, NexoraError::Auth(_)));
        assert!(error.to_string().contains("Sign in to Steam again"));
        assert_eq!(redirect.seen.lock().unwrap().len(), 1, "stops after the login redirect");

        let limited = FakeBrowser::new(vec![(
            "dynamicstore",
            HttpReply { status: 429, location: None, body: "slow down".into() },
        )]);
        let error = SteamWebService::with_http(Arc::new(limited.clone()))
            .fetch_library(&session(), &BTreeMap::new())
            .unwrap_err()
            .to_string();
        assert!(error.contains("rate limited"));
        assert_eq!(limited.seen.lock().unwrap().len(), 1, "a rate limit stops instead of retrying");
    }

    #[test]
    fn expired_session_is_marked_and_successful_sync_saves_games_with_session_source_marker() {
        let db = Database::open_in_memory().unwrap();
        let library = Library::new(db.clone());
        let now = DateTime::parse_from_rfc3339("2026-12-20T12:00:00Z").unwrap().with_timezone(&Utc);

        let expired_browser = FakeBrowser::new(vec![("dynamicstore", HttpReply { status: 200, location: None, body: "{}".into() })]);
        let service = SteamWebService::with_http(Arc::new(expired_browser));
        assert!(sync_steam_web_library(&library, &db, &service, &session(), now).is_err());

        let browser = FakeBrowser::new(vec![
            ("dynamicstore", ok(DYNAMICSTORE_BODY)),
            ("games", ok(GAMES_BODY)),
            ("appdetails", ok(APPDETAILS_BODY)),
        ]);
        let service = SteamWebService::with_http(Arc::new(browser));
        let report = sync_steam_web_library(&library, &db, &service, &session(), now).unwrap();
        assert_eq!(report.owned_games, 3);
        assert_eq!(report.display_name, "Nova");
        let games = library.list_games(&Default::default()).unwrap();
        assert_eq!(games.len(), 3);
        assert!(games.iter().all(|game| game.ownership_verified));
        let game_620 = games.iter().find(|game| game.title == "Portal 2").unwrap();
        assert_eq!(game_620.cover_url, Some(steam_cdn_header_url(620)));
        let official = library.platform_playtime(&game_620.id).unwrap();
        assert_eq!(official[0].playtime_minutes, 12);
        let accounts = library.platform_accounts().unwrap();
        assert_eq!(accounts[0]["displayName"], "Nova");
        assert_eq!(accounts[0]["connectionState"], "connected");
        assert_eq!(accounts[0]["verifiedGames"], 3);
        let conn = db.lock().unwrap();
        let method: String = conn
            .query_row("SELECT verification_method FROM ownerships LIMIT 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(method, STEAM_WEB_SESSION_METHOD);
        // Cookies are never written to SQLite.
        let leaked: i64 = conn
            .query_row(
                "SELECT (SELECT COUNT(*) FROM activity_events WHERE payload LIKE '%SECRET%')
                      + (SELECT COUNT(*) FROM platform_accounts WHERE COALESCE(display_name,'') LIKE '%SECRET%')
                      + (SELECT COUNT(*) FROM settings WHERE value LIKE '%SECRET%')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(leaked, 0);
    }

    #[test]
    fn disconnect_marks_the_account_revoked_and_keeps_local_games() {
        let db = Database::open_in_memory().unwrap();
        let library = Library::new(db.clone());
        let now = DateTime::parse_from_rfc3339("2026-12-20T12:00:00Z").unwrap().with_timezone(&Utc);
        let browser = FakeBrowser::new(vec![
            ("dynamicstore", ok(DYNAMICSTORE_BODY)),
            ("games", ok(GAMES_BODY)),
            ("appdetails", ok(APPDETAILS_BODY)),
        ]);
        let service = SteamWebService::with_http(Arc::new(browser));
        sync_steam_web_library(&library, &db, &service, &session(), now).unwrap();
        mark_steam_disconnected(&library, now).unwrap();
        let accounts = library.platform_accounts().unwrap();
        assert_eq!(accounts[0]["connectionState"], "revoked");
        assert_eq!(library.list_games(&Default::default()).unwrap().len(), 3, "owned games stay in the local library");
    }
}
