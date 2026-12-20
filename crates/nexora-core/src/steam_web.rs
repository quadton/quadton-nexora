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
//! - `store.steampowered.com/api/appdetails` (public, no cookies, batched) fills in names and
//!   header images only for owned apps missing from `rgGames`.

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
use crate::library::Library;
use crate::models::{rfc3339, Platform};
use crate::secrets::SecretStore;

pub const STEAM_LOGIN_URL: &str = "https://store.steampowered.com/login/";
pub const DYNAMICSTORE_URL: &str = "https://store.steampowered.com/dynamicstore/userdata/";
pub const APPSTORES_BASE: &str = "https://store.steampowered.com/api/appdetails";
pub const COMMUNITY_BASE: &str = "https://steamcommunity.com";
pub const ICON_BASE: &str = "https://media.steampowered.com/steamcommunity/public/images/apps";
/// A normal desktop browser User-Agent. Steam expects browser requests, not an app identifier.
pub const BROWSER_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
pub const SESSION_EXPIRED_MESSAGE: &str = "Your Steam sign-in has expired. Sign in to Steam again.";
pub const RATE_LIMITED_MESSAGE: &str = "Steam rate limited Nexora. Wait a few minutes, then try again.";
/// Ownership source marker stored on `ownerships.verification_method` for this flow.
pub const STEAM_WEB_SESSION_METHOD: &str = "steam_web_session";
/// App details are batched and capped so one refresh never becomes a request flood.
const APPDETAILS_BATCH: usize = 20;
const APPDETAILS_MAX_REQUESTS: usize = 10;
const SESSION_SECRET_ACCOUNT: &str = "steam-web-session";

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

fn extract_rg_games_json(html: &str) -> Option<&str> {
    let mut search_from = 0usize;
    while let Some(rel) = html[search_from..].find("rgGames") {
        let after_name = search_from + rel + "rgGames".len();
        let tail = &html[after_name..];
        let trimmed = tail.trim_start();
        let offset = after_name + (tail.len() - trimmed.len());
        let first = trimmed.as_bytes().first().copied();
        if matches!(first, Some(b'=') | Some(b':')) {
            let after_sep = offset + 1;
            let Some(rel_bracket) = html[after_sep..].find('[') else {
                return None;
            };
            let start = after_sep + rel_bracket;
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
                match *byte {
                    b'"' => in_string = true,
                    b'[' => depth += 1,
                    b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(&html[start..=index]);
                        }
                    }
                    _ => {}
                }
            }
            return None;
        }
        search_from = after_name;
    }
    None
}

/// Parses the embedded `rgGames` array from the signed-in user's games page. A missing or
/// malformed array returns an empty list so the caller can keep owned games with playtime 0.
pub fn parse_rg_games(html: &str) -> Vec<RgGame> {
    let Some(raw) = extract_rg_games_json(html) else {
        return Vec::new();
    };
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let mut games = Vec::with_capacity(items.len());
    for item in items {
        let Some(appid) = item
            .get("appid")
            .and_then(|value| value.as_u64().or_else(|| value.as_str().and_then(|text| text.parse::<u64>().ok())))
            .and_then(|id| u32::try_from(id).ok())
        else {
            continue;
        };
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned);
        let playtime_forever = item.get("playtime_forever").and_then(|value| {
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
        games.push(RgGame { appid, name, playtime_forever, img_icon_url });
    }
    games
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

fn icon_url(appid: u32, hash: Option<&str>) -> Option<String> {
    let hash = hash?.trim();
    (!hash.is_empty()).then(|| format!("{ICON_BASE}/{appid}/{hash}.jpg"))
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
            .and_then(|game| game.name.clone())
            .or_else(|| details.map(|item| item.name.clone()))
            .or_else(|| known_titles.get(&appid).cloned())
            .unwrap_or_else(|| format!("Steam app {appid}"));
        let playtime_minutes = rg.and_then(|game| game.playtime_forever).unwrap_or(0).max(0);
        let cover_url = details
            .and_then(|item| item.header_image.clone())
            .or_else(|| icon_url(appid, rg.and_then(|game| game.img_icon_url.as_deref())));
        owned.push(OwnedGame {
            platform_game_id: appid.to_string(),
            title,
            playtime_minutes: Some(playtime_minutes),
            cover_url,
        });
    }
    owned
}

/// Owned apps that need an `appdetails` lookup: no name from `rgGames` and no local cache entry.
pub fn apps_needing_details(
    owned_apps: &[u32],
    rg_games: &[RgGame],
    known_titles: &BTreeMap<u32, String>,
) -> Vec<u32> {
    let named: BTreeSet<u32> = rg_games
        .iter()
        .filter(|game| game.name.as_deref().is_some_and(|name| !name.trim().is_empty()))
        .map(|game| game.appid)
        .collect();
    let mut seen = BTreeSet::new();
    owned_apps
        .iter()
        .copied()
        .filter(|appid| seen.insert(*appid))
        .filter(|appid| !named.contains(appid) && !known_titles.contains_key(appid))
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

    fn get(&self, url: &str, headers: &BTreeMap<String, String>, context: &str) -> Result<HttpReply> {
        self.http
            .get(url, headers)
            .map_err(|error| NexoraError::Adapter(format!("Could not load your Steam library. Check your internet and try again. {}", sanitize_message(&error.to_string()))))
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

        // 3. App details (public, no cookies) only for unknown titles, batched and capped.
        let mut appdetails = BTreeMap::new();
        let unknown = apps_needing_details(&dynamicstore.owned_apps, &rg_games, known_titles);
        let details_headers = request_headers(None, "application/json", "https://store.steampowered.com/");
        for batch in unknown.chunks(APPDETAILS_BATCH).take(APPDETAILS_MAX_REQUESTS) {
            let ids = batch.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
            let url = format!("{APPSTORES_BASE}?appids={ids}&filters=basic&l=english");
            match self.get(&url, &details_headers, "game details") {
                Ok(reply) if (200..=299).contains(&reply.status) => {
                    appdetails.extend(parse_appdetails(&reply.body));
                }
                Ok(reply) if reply.status == 429 => {
                    warnings.push("Steam asked Nexora to wait before loading game details. Some names may be missing.".into());
                    break;
                }
                Ok(_) | Err(_) => {
                    warnings.push("Game details could not be loaded from Steam. Some names may be missing.".into());
                    break;
                }
            }
        }

        let owned = merge_owned_games(&dynamicstore.owned_apps, &rg_games, &appdetails, known_titles);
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
    fn playtime_merge_keeps_every_owned_app_and_falls_back_to_zero() {
        let rg_games = vec![
            RgGame { appid: 440, name: Some("Team Fortress 2".into()), playtime_forever: Some(321), img_icon_url: Some("hash440".into()) },
            RgGame { appid: 620, name: Some("Portal 2".into()), playtime_forever: None, img_icon_url: None },
        ];
        let mut appdetails = BTreeMap::new();
        appdetails.insert(730, AppDetails { name: "Counter-Strike 2".into(), header_image: Some("https://cdn.example/730.jpg".into()) });
        let mut known = BTreeMap::new();
        known.insert(10, "Cached Title".to_string());
        let owned = merge_owned_games(&[440, 620, 730, 10, 440, 99], &rg_games, &appdetails, &known);
        assert_eq!(owned.len(), 5, "duplicates are removed and every owned app is kept");
        assert_eq!(owned[0], OwnedGame {
            platform_game_id: "440".into(),
            title: "Team Fortress 2".into(),
            playtime_minutes: Some(321),
            cover_url: Some(format!("{ICON_BASE}/440/hash440.jpg")),
        });
        assert_eq!(owned[1].playtime_minutes, Some(0));
        assert_eq!(owned[2].title, "Counter-Strike 2");
        assert_eq!(owned[2].playtime_minutes, Some(0), "a game missing from rgGames keeps playtime 0");
        assert_eq!(owned[2].cover_url.as_deref(), Some("https://cdn.example/730.jpg"));
        assert_eq!(owned[3].title, "Cached Title");
        assert_eq!(owned[3].cover_url, None);
        assert_eq!(owned[4].title, "Steam app 99");

        let unknown = apps_needing_details(&[440, 620, 730, 10, 99, 99], &rg_games, &known);
        assert_eq!(unknown, vec![730, 99], "only apps without a name or cached title need appdetails");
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
    fn fetch_makes_one_dynamicstore_one_games_and_batched_appdetails_requests() {
        let browser = FakeBrowser::new(vec![
            ("dynamicstore", ok(DYNAMICSTORE_BODY)),
            ("games", ok(GAMES_BODY)),
            ("appdetails", ok(APPDETAILS_BODY)),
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

        let seen = browser.seen.lock().unwrap();
        assert_eq!(seen.len(), 3, "no retries or extra requests");
        assert_eq!(seen[0].0, DYNAMICSTORE_URL);
        assert_eq!(seen[0].1.get("Cookie").unwrap(), &session().store_cookie_header());
        assert_eq!(seen[1].0, "https://steamcommunity.com/profiles/76561198000000001/games/?tab=all&l=english");
        assert_eq!(seen[1].1.get("Cookie").unwrap(), &session().community_cookie_header());
        assert_eq!(seen[2].0, format!("{APPSTORES_BASE}?appids=730&filters=basic&l=english"));
        assert!(!seen[2].1.contains_key("Cookie"), "public appdetails requests never carry Steam cookies");
        assert!(seen.iter().all(|(url, headers)| url.starts_with("https://") && headers.contains_key("Referer")));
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
        assert_eq!(fetched.owned[0].title, "Steam app 440", "without rgGames or appdetails the local app ID label is used");
        assert_eq!(fetched.owned[0].playtime_minutes, Some(0));
        assert_eq!(fetched.playtime_games, 0);
        assert_eq!(fetched.warnings.len(), 1);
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
        assert_eq!(game_620.cover_url, Some(format!("{ICON_BASE}/620/h620.jpg")));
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
