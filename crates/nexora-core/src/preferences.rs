use base64::Engine as _;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::db::Database;
use crate::error::{NexoraError, Result};
use crate::models::rfc3339;
use crate::sync::enqueue_upsert_tx;

const PROFILE_ENTITY_ID: &str = "profile";
/// Decoded size caps for uploaded profile images. The client resizes before upload:
/// avatar 256x256, banner 1024x512.
pub const MAX_AVATAR_BYTES: usize = 512 * 1024;
pub const MAX_BANNER_BYTES: usize = 1024 * 1024;
const IMAGE_SIZE_MESSAGE: &str = "The image is too large. Use an image up to 512 KB for a profile picture or up to 1 MB for a banner.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileImageKind {
    Avatar,
    Banner,
}

impl ProfileImageKind {
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "avatar" => Ok(Self::Avatar),
            "banner" => Ok(Self::Banner),
            other => Err(NexoraError::Validation(format!("unknown profile image kind: {other}"))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Avatar => "avatar",
            Self::Banner => "banner",
        }
    }

    pub fn max_bytes(self) -> usize {
        match self {
            Self::Avatar => MAX_AVATAR_BYTES,
            Self::Banner => MAX_BANNER_BYTES,
        }
    }
}

fn sniff_image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Builds a `data:<mime>;base64,...` URL from stored image bytes.
pub fn encode_image_data_url(bytes: &[u8], mime: &str) -> String {
    format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// Decodes and validates a PNG, JPEG, or WebP data URL from the client or from cloud sync.
pub fn decode_image_data_url(data_url: &str, max_bytes: usize) -> Result<(Vec<u8>, String)> {
    let rest = data_url
        .strip_prefix("data:")
        .ok_or_else(|| NexoraError::Validation("choose a PNG, JPEG, or WebP image".into()))?;
    let (header, payload) = rest
        .split_once(";base64,")
        .ok_or_else(|| NexoraError::Validation("choose a PNG, JPEG, or WebP image".into()))?;
    let mime = header.trim().to_ascii_lowercase();
    if !matches!(mime.as_str(), "image/png" | "image/jpeg" | "image/webp") {
        return Err(NexoraError::Validation("use a PNG, JPEG, or WebP image".into()));
    }
    if payload.is_empty() {
        return Err(NexoraError::Validation("choose a PNG, JPEG, or WebP image".into()));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload)
        .map_err(|_| NexoraError::Validation("the image data could not be read; choose another PNG, JPEG, or WebP image".into()))?;
    if bytes.len() > max_bytes {
        return Err(NexoraError::Validation(format!("invalid profile image: {IMAGE_SIZE_MESSAGE}")));
    }
    let sniffed = sniff_image_type(&bytes)
        .ok_or_else(|| NexoraError::Validation("this file is not a valid PNG, JPEG, or WebP image".into()))?;
    if sniffed != mime {
        return Err(NexoraError::Validation("the image content does not match its file type".into()));
    }
    Ok((bytes, mime))
}

fn stored_image_data_url(bytes: Option<Vec<u8>>, mime: Option<String>) -> Option<String> {
    match (bytes, mime) {
        (Some(bytes), Some(mime)) if !bytes.is_empty() => Some(encode_image_data_url(&bytes, &mime)),
        _ => None,
    }
}
const DASHBOARD_IDS: [&str; 7] = ["hero", "continue", "week", "backlog", "pulse", "recent", "favorites"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
    Private,
    Friends,
    Public,
}

impl Visibility {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Private => "private",
            Self::Friends => "friends",
            Self::Public => "public",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "private" => Some(Self::Private),
            "friends" => Some(Self::Friends),
            "public" => Some(Self::Public),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSettings {
    pub display_name: String,
    pub bio: String,
    pub avatar_color: String,
    /// Data URLs for the uploaded profile picture and banner. `None` means the avatar shows
    /// initials on `avatar_color`.
    pub avatar_data_url: Option<String>,
    pub banner_data_url: Option<String>,
    pub visibility: Visibility,
    pub share_playtime: bool,
    pub share_achievements: bool,
    pub share_activity: bool,
    pub share_collections: bool,
    pub updated_at: String,
}

impl ProfileSettings {
    fn sync_payload(&self, now: DateTime<Utc>) -> Value {
        json!({
            "displayName": self.display_name,
            "bio": self.bio,
            "avatarColor": self.avatar_color,
            "avatarImage": self.avatar_data_url,
            "bannerImage": self.banner_data_url,
            "profileVisibility": self.visibility.as_str(),
            "sharePlaytime": self.share_playtime,
            "shareAchievements": self.share_achievements,
            "shareActivity": self.share_activity,
            "shareCollections": self.share_collections,
            "updatedAt": rfc3339(now),
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProfilePatch {
    display_name: Option<String>,
    bio: Option<String>,
    avatar_color: Option<String>,
    visibility: Option<Visibility>,
    share_playtime: Option<bool>,
    share_achievements: Option<bool>,
    share_activity: Option<bool>,
    share_collections: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DashboardWidget {
    pub id: String,
    pub visible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceSettings {
    pub reduce_motion: bool,
    pub card_density: String,
    pub background: String,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self { reduce_motion: false, card_density: "comfortable".into(), background: "ambient".into() }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppearancePatch {
    reduce_motion: Option<bool>,
    card_density: Option<String>,
    background: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WishlistItem {
    pub id: String,
    pub title: String,
    pub store_url: Option<String>,
    pub target_price_cents: Option<i64>,
    pub currency: String,
    pub notes: Option<String>,
    pub release_notify: bool,
    pub added_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WishlistInput {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub store_url: Option<String>,
    #[serde(default)]
    pub target_price_cents: Option<i64>,
    #[serde(default = "default_currency")]
    pub currency: String,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub release_notify: bool,
}

fn default_currency() -> String {
    "USD".into()
}

/// Catalog entries served by the optional Nexora cloud discovery service. The desktop bundle
/// ships with no catalog rows; an empty cache is an honest offline state.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogGame {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub developer: String,
    pub publisher: String,
    pub genres: Vec<String>,
    pub release_date: String,
    pub art_key: Option<String>,
    pub accent_color: String,
    pub trending_score: i64,
    pub store_name: Option<String>,
    pub store_url: Option<String>,
}

impl CatalogGame {
    pub fn from_cloud(value: &Value) -> Option<Self> {
        let id = value.get("id").and_then(Value::as_str)?.trim().to_string();
        let title = value.get("title").and_then(Value::as_str)?.trim().to_string();
        if id.is_empty() || title.is_empty() {
            return None;
        }
        let text = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_string();
        let genres = value
            .get("genres")
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default();
        let accent = value
            .get("accentColor")
            .and_then(Value::as_str)
            .filter(|color| color.len() == 7 && color.starts_with('#') && color[1..].chars().all(|c| c.is_ascii_hexdigit()))
            .unwrap_or("#60466F")
            .to_string();
        Some(Self {
            id,
            title,
            summary: text("summary"),
            developer: text("developer"),
            publisher: text("publisher"),
            genres,
            release_date: text("releaseDate"),
            art_key: None,
            accent_color: accent,
            trending_score: value.get("trendingScore").and_then(Value::as_i64).unwrap_or(0),
            store_name: None,
            store_url: None,
        })
    }
}

/// Local preferences and list state that does not have a dedicated service yet: profile
/// settings (synced through the outbox), dashboard layout, appearance, featured game, wishlist,
/// and the cached cloud discovery catalog.
#[derive(Clone)]
pub struct PreferencesService {
    db: Database,
}

impl PreferencesService {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// Creates the profile row if it is missing, using the account display name where available.
    pub fn ensure_profile(&self, suggested_name: &str, now: DateTime<Utc>) -> Result<ProfileSettings> {
        let cleaned: String = suggested_name.trim().chars().take(60).collect();
        let name = if cleaned.is_empty() { "Player".to_string() } else { cleaned };
        let conn = self.db.lock()?;
        conn.execute(
            "INSERT OR IGNORE INTO profile_settings
               (id, display_name, bio, avatar_color, profile_visibility, share_playtime, share_achievements, share_activity, share_collections, updated_at)
             VALUES (1, ?1, '', '#60466F', 'friends', 0, 0, 0, 0, ?2)",
            params![name, rfc3339(now)],
        )?;
        load_profile(&conn)
    }

    pub fn profile(&self) -> Result<ProfileSettings> {
        let conn = self.db.lock()?;
        ensure_profile_row(&conn, Utc::now())?;
        load_profile(&conn)
    }

    /// Seeds the profile display name from the signed-in account while the profile is still the
    /// untouched default. A name the user chose is never overwritten.
    pub fn adopt_account_name(&self, suggested_name: &str, now: DateTime<Utc>) -> Result<ProfileSettings> {
        let cleaned: String = suggested_name.trim().chars().take(60).collect();
        let conn = self.db.lock()?;
        ensure_profile_row(&conn, now)?;
        if !cleaned.is_empty() && cleaned != "Player" {
            conn.execute(
                "UPDATE profile_settings SET display_name = ?1, updated_at = ?2 WHERE id = 1 AND display_name = 'Player' AND bio = ''",
                params![cleaned, rfc3339(now)],
            )?;
        }
        load_profile(&conn)
    }

    pub fn update_profile(&self, patch: &Value, now: DateTime<Utc>) -> Result<ProfileSettings> {
        let parsed: ProfilePatch = serde_json::from_value(patch.clone())
            .map_err(|e| NexoraError::Validation(format!("profile update is not valid: {e}")))?;
        let mut conn = self.db.lock()?;
        let tx = conn.transaction()?;
        ensure_profile_row(&tx, now)?;
        let mut current = load_profile(&tx)?;
        if let Some(display_name) = parsed.display_name {
            let cleaned = display_name.trim();
            if cleaned.is_empty() || cleaned.chars().count() > 60 {
                return Err(NexoraError::Validation("display name must contain 1 to 60 characters".into()));
            }
            current.display_name = cleaned.to_string();
        }
        if let Some(bio) = parsed.bio {
            if bio.chars().count() > 280 {
                return Err(NexoraError::Validation("bio must contain at most 280 characters".into()));
            }
            current.bio = bio;
        }
        if let Some(color) = parsed.avatar_color {
            if !valid_color(&color) {
                return Err(NexoraError::Validation("avatar color must be a hex color like #60466F".into()));
            }
            current.avatar_color = color;
        }
        if let Some(visibility) = parsed.visibility {
            current.visibility = visibility;
        }
        if let Some(value) = parsed.share_playtime {
            current.share_playtime = value;
        }
        if let Some(value) = parsed.share_achievements {
            current.share_achievements = value;
        }
        if let Some(value) = parsed.share_activity {
            current.share_activity = value;
        }
        if let Some(value) = parsed.share_collections {
            current.share_collections = value;
        }
        current.updated_at = rfc3339(now);
        tx.execute(
            "UPDATE profile_settings SET display_name = ?1, bio = ?2, avatar_color = ?3, profile_visibility = ?4,
               share_playtime = ?5, share_achievements = ?6, share_activity = ?7, share_collections = ?8, updated_at = ?9
             WHERE id = 1",
            params![
                current.display_name,
                current.bio,
                current.avatar_color,
                current.visibility.as_str(),
                current.share_playtime as i64,
                current.share_achievements as i64,
                current.share_activity as i64,
                current.share_collections as i64,
                current.updated_at,
            ],
        )?;
        let payload = current.sync_payload(now);
        enqueue_upsert_tx(&tx, "profile_settings", PROFILE_ENTITY_ID, &payload, now)?;
        tx.commit()?;
        Ok(current)
    }

    /// Stores a validated profile picture or banner and queues the profile for sync.
    pub fn set_profile_image(&self, kind: ProfileImageKind, data_url: &str, now: DateTime<Utc>) -> Result<ProfileSettings> {
        let (bytes, mime) = decode_image_data_url(data_url, kind.max_bytes())?;
        let mut conn = self.db.lock()?;
        let tx = conn.transaction()?;
        ensure_profile_row(&tx, now)?;
        match kind {
            ProfileImageKind::Avatar => {
                tx.execute(
                    "UPDATE profile_settings SET avatar_image = ?1, avatar_mime = ?2, updated_at = ?3 WHERE id = 1",
                    params![bytes, mime, rfc3339(now)],
                )?;
            }
            ProfileImageKind::Banner => {
                tx.execute(
                    "UPDATE profile_settings SET banner_image = ?1, banner_mime = ?2, updated_at = ?3 WHERE id = 1",
                    params![bytes, mime, rfc3339(now)],
                )?;
            }
        }
        let mut current = load_profile(&tx)?;
        current.updated_at = rfc3339(now);
        let payload = current.sync_payload(now);
        enqueue_upsert_tx(&tx, "profile_settings", PROFILE_ENTITY_ID, &payload, now)?;
        tx.commit()?;
        Ok(current)
    }

    /// Clears the profile picture or banner so the avatar color fallback applies again.
    pub fn remove_profile_image(&self, kind: ProfileImageKind, now: DateTime<Utc>) -> Result<ProfileSettings> {
        let mut conn = self.db.lock()?;
        let tx = conn.transaction()?;
        ensure_profile_row(&tx, now)?;
        match kind {
            ProfileImageKind::Avatar => {
                tx.execute(
                    "UPDATE profile_settings SET avatar_image = NULL, avatar_mime = NULL, updated_at = ?1 WHERE id = 1",
                    params![rfc3339(now)],
                )?;
            }
            ProfileImageKind::Banner => {
                tx.execute(
                    "UPDATE profile_settings SET banner_image = NULL, banner_mime = NULL, updated_at = ?1 WHERE id = 1",
                    params![rfc3339(now)],
                )?;
            }
        }
        let mut current = load_profile(&tx)?;
        current.updated_at = rfc3339(now);
        let payload = current.sync_payload(now);
        enqueue_upsert_tx(&tx, "profile_settings", PROFILE_ENTITY_ID, &payload, now)?;
        tx.commit()?;
        Ok(current)
    }

    pub fn dashboard(&self) -> Result<Vec<DashboardWidget>> {
        let conn = self.db.lock()?;
        let raw: Option<String> = conn
            .query_row("SELECT value FROM settings WHERE key = 'dashboard_layout'", [], |row| row.get(0))
            .optional()?;
        if let Some(raw) = raw {
            if let Ok(layout) = serde_json::from_str::<Vec<DashboardWidget>>(&raw) {
                if validate_dashboard(&layout).is_ok() {
                    return Ok(layout);
                }
            }
        }
        Ok(default_dashboard())
    }

    pub fn set_dashboard(&self, layout: &[DashboardWidget], now: DateTime<Utc>) -> Result<Vec<DashboardWidget>> {
        validate_dashboard(layout)?;
        let conn = self.db.lock()?;
        put_setting(&conn, "dashboard_layout", &serde_json::to_string(layout)?, now)?;
        Ok(layout.to_vec())
    }

    pub fn appearance(&self) -> Result<AppearanceSettings> {
        let conn = self.db.lock()?;
        let raw: Option<String> = conn
            .query_row("SELECT value FROM settings WHERE key = 'appearance'", [], |row| row.get(0))
            .optional()?;
        if let Some(raw) = raw {
            if let Ok(value) = serde_json::from_str::<AppearanceSettings>(&raw) {
                if valid_appearance(&value) {
                    return Ok(value);
                }
            }
        }
        Ok(AppearanceSettings::default())
    }

    pub fn set_appearance(&self, patch: &Value, now: DateTime<Utc>) -> Result<AppearanceSettings> {
        let parsed: AppearancePatch = serde_json::from_value(patch.clone())
            .map_err(|e| NexoraError::Validation(format!("appearance update is not valid: {e}")))?;
        let mut current = self.appearance()?;
        if let Some(value) = parsed.reduce_motion {
            current.reduce_motion = value;
        }
        if let Some(value) = parsed.card_density {
            current.card_density = value;
        }
        if let Some(value) = parsed.background {
            current.background = value;
        }
        if !valid_appearance(&current) {
            return Err(NexoraError::Validation("appearance values are not supported".into()));
        }
        let conn = self.db.lock()?;
        put_setting(&conn, "appearance", &serde_json::to_string(&current)?, now)?;
        Ok(current)
    }

    pub fn featured_game(&self) -> Result<Option<String>> {
        let conn = self.db.lock()?;
        let raw: Option<String> = conn
            .query_row("SELECT value FROM settings WHERE key = 'featured_game_id'", [], |row| row.get(0))
            .optional()?;
        Ok(raw.and_then(|value| serde_json::from_str::<String>(&value).ok()).filter(|id| !id.trim().is_empty()))
    }

    pub fn set_featured_game(&self, game_id: &str, now: DateTime<Utc>) -> Result<()> {
        let game_id = game_id.trim();
        if game_id.is_empty() {
            return Err(NexoraError::Validation("gameId is required".into()));
        }
        let conn = self.db.lock()?;
        let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM games WHERE id = ?1)", [game_id], |row| row.get(0))?;
        if !exists {
            return Err(NexoraError::NotFound(format!("game {game_id}")));
        }
        put_setting(&conn, "featured_game_id", &serde_json::to_string(game_id)?, now)
    }

    pub fn wishlist(&self) -> Result<Vec<WishlistItem>> {
        let conn = self.db.lock()?;
        let mut stmt = conn.prepare(
            "SELECT game_id, title, store_url, target_price_cents, currency, notes, release_notify, added_at
             FROM wishlist ORDER BY added_at DESC, lower(title) ASC",
        )?;
        let items = stmt
            .query_map([], |row| {
                Ok(WishlistItem {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    store_url: row.get(2)?,
                    target_price_cents: row.get(3)?,
                    currency: row.get(4)?,
                    notes: row.get(5)?,
                    release_notify: row.get::<_, i64>(6)? != 0,
                    added_at: row.get(7)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(items)
    }

    pub fn add_wishlist(&self, input: WishlistInput, now: DateTime<Utc>) -> Result<()> {
        let id = input.id.trim();
        if id.is_empty() || id.chars().count() > 128 {
            return Err(NexoraError::Validation("wishlist item id must contain 1 to 128 characters".into()));
        }
        let title = input.title.trim();
        if title.is_empty() || title.chars().count() > 160 {
            return Err(NexoraError::Validation("wishlist title must contain 1 to 160 characters".into()));
        }
        if let Some(cents) = input.target_price_cents {
            if !(0..=99_999_999).contains(&cents) {
                return Err(NexoraError::Validation("target price must be zero or greater".into()));
            }
        }
        let store_url = input.store_url.as_deref().map(str::trim).filter(|value| !value.is_empty());
        if let Some(url) = store_url {
            if !url.starts_with("https://") || url.len() > 600 || url.chars().any(char::is_whitespace) {
                return Err(NexoraError::Validation("store URL must be an https link".into()));
            }
        }
        let currency = input.currency.trim().to_uppercase();
        if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_alphabetic()) {
            return Err(NexoraError::Validation("currency must be a three-letter code".into()));
        }
        let notes = input.notes.as_deref().map(str::trim).filter(|value| !value.is_empty());
        if notes.is_some_and(|value| value.chars().count() > 500) {
            return Err(NexoraError::Validation("wishlist notes must contain at most 500 characters".into()));
        }
        let conn = self.db.lock()?;
        conn.execute(
            "INSERT INTO wishlist (game_id, title, store_url, target_price_cents, currency, notes, release_notify, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(game_id) DO UPDATE SET
               title = excluded.title, store_url = excluded.store_url, target_price_cents = excluded.target_price_cents,
               currency = excluded.currency, notes = excluded.notes, release_notify = excluded.release_notify",
            params![id, title, store_url, input.target_price_cents, currency, notes, input.release_notify as i64, rfc3339(now)],
        )?;
        Ok(())
    }

    pub fn remove_wishlist(&self, game_id: &str) -> Result<()> {
        let conn = self.db.lock()?;
        conn.execute("DELETE FROM wishlist WHERE game_id = ?1", [game_id.trim()])?;
        Ok(())
    }

    pub fn catalog(&self) -> Result<Vec<CatalogGame>> {
        let conn = self.db.lock()?;
        let raw: Option<String> = conn
            .query_row("SELECT value FROM settings WHERE key = 'catalog_cache'", [], |row| row.get(0))
            .optional()?;
        match raw {
            Some(raw) => Ok(serde_json::from_str(&raw).unwrap_or_default()),
            None => Ok(Vec::new()),
        }
    }

    pub fn set_catalog_cache(&self, games: &[CatalogGame], now: DateTime<Utc>) -> Result<()> {
        let conn = self.db.lock()?;
        put_setting(&conn, "catalog_cache", &serde_json::to_string(games)?, now)
    }
}

fn valid_color(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn valid_appearance(value: &AppearanceSettings) -> bool {
    matches!(value.card_density.as_str(), "comfortable" | "compact")
        && matches!(value.background.as_str(), "ambient" | "plum" | "graphite" | "none")
}

fn default_dashboard() -> Vec<DashboardWidget> {
    DASHBOARD_IDS
        .iter()
        .map(|id| DashboardWidget { id: (*id).to_string(), visible: true })
        .collect()
}

fn validate_dashboard(layout: &[DashboardWidget]) -> Result<()> {
    if layout.is_empty() || layout.len() > DASHBOARD_IDS.len() {
        return Err(NexoraError::Validation("dashboard layout has an invalid length".into()));
    }
    let mut seen = std::collections::BTreeSet::new();
    for widget in layout {
        if !DASHBOARD_IDS.contains(&widget.id.as_str()) {
            return Err(NexoraError::Validation(format!("unknown dashboard widget: {}", widget.id)));
        }
        if !seen.insert(widget.id.as_str()) {
            return Err(NexoraError::Validation(format!("duplicate dashboard widget: {}", widget.id)));
        }
    }
    Ok(())
}

fn put_setting(conn: &Connection, key: &str, value: &str, now: DateTime<Utc>) -> Result<()> {
    conn.execute(
        "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![key, value, rfc3339(now)],
    )?;
    Ok(())
}

fn ensure_profile_row(conn: &Connection, now: DateTime<Utc>) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO profile_settings
           (id, display_name, bio, avatar_color, profile_visibility, share_playtime, share_achievements, share_activity, share_collections, updated_at)
         VALUES (1, 'Player', '', '#60466F', 'friends', 0, 0, 0, 0, ?1)",
        [rfc3339(now)],
    )?;
    Ok(())
}

fn load_profile(conn: &Connection) -> Result<ProfileSettings> {
    let row = conn.query_row(
        "SELECT display_name, bio, avatar_color, profile_visibility, share_playtime, share_achievements,
                share_activity, share_collections, updated_at, avatar_image, avatar_mime, banner_image, banner_mime
         FROM profile_settings WHERE id = 1",
        [],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)? != 0,
                row.get::<_, i64>(5)? != 0,
                row.get::<_, i64>(6)? != 0,
                row.get::<_, i64>(7)? != 0,
                row.get::<_, String>(8)?,
                row.get::<_, Option<Vec<u8>>>(9)?,
                row.get::<_, Option<String>>(10)?,
                row.get::<_, Option<Vec<u8>>>(11)?,
                row.get::<_, Option<String>>(12)?,
            ))
        },
    )?;
    let visibility = Visibility::parse(&row.3).unwrap_or(Visibility::Friends);
    Ok(ProfileSettings {
        display_name: row.0,
        bio: row.1,
        avatar_color: row.2,
        avatar_data_url: stored_image_data_url(row.9, row.10),
        banner_data_url: stored_image_data_url(row.11, row.12),
        visibility,
        share_playtime: row.4,
        share_achievements: row.5,
        share_activity: row.6,
        share_collections: row.7,
        updated_at: row.8,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DiscoveredGame, Platform};

    fn service() -> (Database, PreferencesService, DateTime<Utc>) {
        let db = Database::open_in_memory().unwrap();
        (db.clone(), PreferencesService::new(db), DateTime::parse_from_rfc3339("2026-04-01T10:00:00Z").unwrap().with_timezone(&Utc))
    }

    #[test]
    fn profile_defaults_to_private_friendly_values_and_syncs_updates() {
        let (db, prefs, t) = service();
        let initial = prefs.ensure_profile("Pilot", t).unwrap();
        assert_eq!(initial.display_name, "Pilot");
        assert_eq!(initial.visibility, Visibility::Friends);
        assert!(!initial.share_playtime);
        assert_eq!(initial.avatar_color, "#60466F");

        assert!(initial.avatar_data_url.is_none());

        let updated = prefs
            .update_profile(&json!({"bio": "Backlog archaeologist", "avatarColor": "#C5F36A", "visibility": "public", "sharePlaytime": true}), t)
            .unwrap();
        assert_eq!(updated.bio, "Backlog archaeologist");
        assert_eq!(updated.avatar_color, "#C5F36A");
        assert_eq!(updated.visibility, Visibility::Public);
        assert!(updated.share_playtime);

        let conn = db.lock().unwrap();
        let (entity_type, payload): (String, String) = conn
            .query_row("SELECT entity_type, payload FROM sync_queue", [], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap();
        assert_eq!(entity_type, "profile_settings");
        let payload: Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(payload["profileVisibility"], "public");
        assert_eq!(payload["displayName"], "Pilot");
        assert_eq!(payload["updatedAt"], "2026-04-01T10:00:00.000Z");
    }

    fn png_bytes() -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.extend_from_slice(&[0u8; 40]);
        bytes
    }

    fn webp_bytes() -> Vec<u8> {
        let mut bytes = b"RIFF".to_vec();
        bytes.extend_from_slice(&[0, 0, 0, 0]);
        bytes.extend_from_slice(b"WEBP");
        bytes.extend_from_slice(b"VP8 ");
        bytes.extend_from_slice(&[0u8; 8]);
        bytes
    }

    #[test]
    fn profile_images_are_validated_stored_and_synced() {
        let (db, prefs, t) = service();
        let initial = prefs.ensure_profile("Pilot", t).unwrap();
        assert!(initial.avatar_data_url.is_none() && initial.banner_data_url.is_none());

        let avatar = encode_image_data_url(&png_bytes(), "image/png");
        let updated = prefs.set_profile_image(ProfileImageKind::Avatar, &avatar, t).unwrap();
        assert_eq!(updated.avatar_data_url.as_deref(), Some(avatar.as_str()));
        assert!(updated.banner_data_url.is_none());
        assert_eq!(updated.avatar_color, "#60466F", "avatar color stays the fallback");

        // The profile reloads the image from SQLite as a data URL, so it works offline.
        assert_eq!(prefs.profile().unwrap().avatar_data_url.as_deref(), Some(avatar.as_str()));
        {
            let conn = db.lock().unwrap();
            let payload: String = conn
                .query_row("SELECT payload FROM sync_queue WHERE entity_type = 'profile_settings'", [], |row| row.get(0))
                .unwrap();
            let payload: Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(payload["avatarImage"], avatar);
            assert!(payload["bannerImage"].is_null());
        }

        let banner = encode_image_data_url(&webp_bytes(), "image/webp");
        let updated = prefs.set_profile_image(ProfileImageKind::Banner, &banner, t).unwrap();
        assert_eq!(updated.banner_data_url.as_deref(), Some(banner.as_str()));
        assert_eq!(updated.avatar_data_url.as_deref(), Some(avatar.as_str()));

        let cleared = prefs.remove_profile_image(ProfileImageKind::Avatar, t).unwrap();
        assert!(cleared.avatar_data_url.is_none());
        assert_eq!(cleared.banner_data_url.as_deref(), Some(banner.as_str()));
        {
            let conn = db.lock().unwrap();
            let payload: String = conn
                .query_row("SELECT payload FROM sync_queue WHERE entity_type = 'profile_settings'", [], |row| row.get(0))
                .unwrap();
            let payload: Value = serde_json::from_str(&payload).unwrap();
            assert!(payload["avatarImage"].is_null(), "removing the picture clears it in the sync payload");
            assert_eq!(payload["bannerImage"], banner);
        }

        // Wrong type, mismatched content, garbage base64, and oversized images are refused.
        assert!(prefs.set_profile_image(ProfileImageKind::Avatar, "data:image/gif;base64,R0lGODlh", t).is_err());
        assert!(prefs.set_profile_image(ProfileImageKind::Avatar, &encode_image_data_url(&webp_bytes(), "image/png"), t).is_err());
        assert!(prefs.set_profile_image(ProfileImageKind::Avatar, "data:image/png;base64,***", t).is_err());
        assert!(prefs.set_profile_image(ProfileImageKind::Avatar, "not-an-image", t).is_err());
        let mut huge = b"\x89PNG\r\n\x1a\n".to_vec();
        huge.extend(std::iter::repeat(0u8).take(MAX_AVATAR_BYTES));
        let error = prefs.set_profile_image(ProfileImageKind::Avatar, &encode_image_data_url(&huge, "image/png"), t).unwrap_err();
        assert!(error.to_string().contains("too large"), "{error}");
        // The banner cap is larger than the avatar cap.
        assert!(prefs.set_profile_image(ProfileImageKind::Banner, &encode_image_data_url(&huge, "image/png"), t).is_ok());
        assert!(ProfileImageKind::parse("cover").is_err());
    }

    #[test]
    fn account_name_seeds_only_an_untouched_default_profile() {
        let (_, prefs, t) = service();
        assert_eq!(prefs.adopt_account_name("Pilot", t).unwrap().display_name, "Pilot");
        prefs.adopt_account_name("Another", t).unwrap();
        assert_eq!(prefs.profile().unwrap().display_name, "Pilot", "a chosen display name is kept");
    }

    #[test]
    fn invalid_profile_updates_are_rejected() {
        let (_, prefs, t) = service();
        assert!(prefs.update_profile(&json!({"displayName": "   "}), t).is_err());
        assert!(prefs.update_profile(&json!({"avatarColor": "purple"}), t).is_err());
        assert!(prefs.update_profile(&json!({"bio": "x".repeat(281)}), t).is_err());
        assert!(prefs.update_profile(&json!({"visibility": "everyone"}), t).is_err());
    }

    #[test]
    fn dashboard_layout_defaults_and_rejects_duplicates() {
        let (_, prefs, t) = service();
        assert_eq!(prefs.dashboard().unwrap().len(), 7);
        let layout = vec![
            DashboardWidget { id: "hero".into(), visible: true },
            DashboardWidget { id: "week".into(), visible: false },
        ];
        prefs.set_dashboard(&layout, t).unwrap();
        assert_eq!(prefs.dashboard().unwrap(), layout);
        let duplicate = vec![
            DashboardWidget { id: "hero".into(), visible: true },
            DashboardWidget { id: "hero".into(), visible: false },
        ];
        assert!(prefs.set_dashboard(&duplicate, t).is_err());
        assert!(prefs.set_dashboard(&[DashboardWidget { id: "unknown".into(), visible: true }], t).is_err());
    }

    #[test]
    fn appearance_updates_are_validated() {
        let (_, prefs, t) = service();
        assert_eq!(prefs.appearance().unwrap(), AppearanceSettings::default());
        let next = prefs.set_appearance(&json!({"reduceMotion": true, "cardDensity": "compact", "background": "plum"}), t).unwrap();
        assert!(next.reduce_motion);
        assert_eq!(next.card_density, "compact");
        assert_eq!(next.background, "plum");
        assert!(prefs.set_appearance(&json!({"cardDensity": "tiny"}), t).is_err());
        assert!(prefs.set_appearance(&json!({"background": "neon"}), t).is_err());
    }

    #[test]
    fn featured_game_must_exist() {
        let (db, prefs, t) = service();
        let library = crate::library::Library::new(db);
        library
            .import_discovery(
                &[DiscoveredGame {
                    platform: Platform::Steam,
                    platform_game_id: "10".into(),
                    title: "Fixture".into(),
                    description: None,
                    developer: None,
                    publisher: None,
                    release_date: None,
                    genres: vec![],
                    cover_url: None,
                    hero_url: None,
                    accent_color: None,
                    installation: None,
                }],
                t,
            )
            .unwrap();
        let id = library.list_games(&Default::default()).unwrap()[0].id.clone();
        prefs.set_featured_game(&id, t).unwrap();
        assert_eq!(prefs.featured_game().unwrap().as_deref(), Some(id.as_str()));
        assert!(prefs.set_featured_game("missing", t).is_err());
    }

    #[test]
    fn wishlist_add_update_remove_validates_urls_and_prices() {
        let (_, prefs, t) = service();
        prefs
            .add_wishlist(
                WishlistInput {
                    id: "hollow-signal".into(),
                    title: "Hollow Signal".into(),
                    store_url: Some("https://store.example/hollow-signal".into()),
                    target_price_cents: Some(2499),
                    currency: "usd".into(),
                    notes: Some("Wait for a sale".into()),
                    release_notify: true,
                },
                t,
            )
            .unwrap();
        prefs
            .add_wishlist(
                WishlistInput {
                    id: "hollow-signal".into(),
                    title: "Hollow Signal".into(),
                    store_url: None,
                    target_price_cents: Some(1999),
                    currency: "EUR".into(),
                    notes: None,
                    release_notify: false,
                },
                t + chrono::Duration::seconds(5),
            )
            .unwrap();
        let items = prefs.wishlist().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].currency, "EUR");
        assert_eq!(items[0].target_price_cents, Some(1999));
        assert_eq!(items[0].added_at, "2026-04-01T10:00:00.000Z", "adding again keeps the original addedAt");

        let bad_url = WishlistInput { id: "x".into(), title: "X".into(), store_url: Some("http://shop.example/x".into()), target_price_cents: None, currency: "USD".into(), notes: None, release_notify: false };
        assert!(prefs.add_wishlist(bad_url, t).is_err());
        let bad_price = WishlistInput { id: "x".into(), title: "X".into(), store_url: None, target_price_cents: Some(-1), currency: "USD".into(), notes: None, release_notify: false };
        assert!(prefs.add_wishlist(bad_price, t).is_err());

        prefs.remove_wishlist("hollow-signal").unwrap();
        assert!(prefs.wishlist().unwrap().is_empty());
    }

    #[test]
    fn cloud_catalog_rows_map_to_view_shape_and_artifacts_are_not_invented() {
        let from_cloud = CatalogGame::from_cloud(&json!({
            "id": "mosslight", "title": "Mosslight", "summary": "Grow.", "developer": "Studio", "publisher": null,
            "genres": ["Puzzle"], "releaseDate": "2026-05-01", "accentColor": "#98C379", "trendingScore": 80,
            "coverUrl": "https://cdn.example/cover.jpg"
        }))
        .unwrap();
        assert_eq!(from_cloud.title, "Mosslight");
        assert_eq!(from_cloud.developer, "Studio");
        assert_eq!(from_cloud.publisher, "");
        assert_eq!(from_cloud.release_date, "2026-05-01");
        assert!(from_cloud.art_key.is_none());
        assert!(CatalogGame::from_cloud(&json!({"id": "", "title": "Bad"})).is_none());

        let (_, prefs, t) = service();
        assert!(prefs.catalog().unwrap().is_empty());
        prefs.set_catalog_cache(&[from_cloud], t).unwrap();
        assert_eq!(prefs.catalog().unwrap().len(), 1);
    }
}
