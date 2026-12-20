use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::{NexoraError, Result};
use crate::models::rfc3339;

const SCHEMA_VERSION: &str = "1.0";
const APP_VERSION: (u64, u64, u64) = (0, 1, 0);
const MAX_THEME_BYTES: usize = 32 * 1024;

const BUILTIN_THEMES: &[(&str, &str)] = &[
    ("nexora-obsidian", include_str!("../../../packages/themes/builtin/nexora-obsidian.json")),
    ("nexora-daybreak", include_str!("../../../packages/themes/builtin/nexora-daybreak.json")),
];

/// Token names a theme may set. Unknown names are rejected so a theme cannot redefine arbitrary
/// application CSS variables. This list is the contract for the Level 1 theme format.
const ALLOWED_TOKENS: &[&str] = &[
    "--nx-bg", "--nx-bg-elevated", "--nx-surface", "--nx-surface-raised", "--nx-surface-overlay", "--nx-sidebar",
    "--nx-border", "--nx-border-strong", "--nx-text", "--nx-text-muted", "--nx-text-faint",
    "--nx-accent", "--nx-accent-hover", "--nx-accent-ink", "--nx-secondary", "--nx-secondary-strong", "--nx-secondary-ink",
    "--nx-danger", "--nx-warning", "--nx-success", "--nx-focus", "--nx-hero-from", "--nx-hero-to",
    "--nx-radius-sm", "--nx-radius-md", "--nx-radius-lg", "--nx-radius-pill", "--nx-icon-radius",
    "--nx-sidebar-width", "--nx-topbar-height", "--nx-content-max", "--nx-space-unit",
    "--nx-card-shadow", "--nx-card-hover-shadow", "--nx-hero-overlay", "--nx-backdrop-blur", "--nx-transition-speed",
    "--nx-font-display", "--nx-font-body", "--nx-font-mono", "--nx-heading-tracking",
];

const COLOR_TOKENS: &[&str] = &[
    "--nx-bg", "--nx-bg-elevated", "--nx-surface", "--nx-surface-raised", "--nx-surface-overlay", "--nx-sidebar",
    "--nx-border", "--nx-border-strong", "--nx-text", "--nx-text-muted", "--nx-text-faint",
    "--nx-accent", "--nx-accent-hover", "--nx-accent-ink", "--nx-secondary", "--nx-secondary-strong", "--nx-secondary-ink",
    "--nx-danger", "--nx-warning", "--nx-success", "--nx-focus", "--nx-hero-from", "--nx-hero-to",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ThemeCompatibility {
    pub min_app_version: String,
    pub color_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ThemePreview {
    pub background: String,
    pub surface: String,
    pub accent: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ThemeManifest {
    pub schema_version: String,
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    #[serde(default)]
    pub description: String,
    pub compatibility: ThemeCompatibility,
    pub preview: ThemePreview,
    pub tokens: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ThemeView {
    #[serde(flatten)]
    pub manifest: ThemeManifest,
    pub source: String,
    pub active: bool,
    pub installed_at: String,
}

fn parse_semver(value: &str) -> Option<(u64, u64, u64)> {
    let core = value.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    let Some(first) = chars.next() else { return false };
    let len_ok = (2..=48).contains(&id.len());
    len_ok
        && (first.is_ascii_lowercase() || first.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn valid_hex_color(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn valid_css_value(token: &str, value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() || value.len() > 200 {
        return false;
    }
    let lower = value.to_lowercase();
    // Theme CSS is inserted through CSSOM custom properties, never as stylesheet text. These
    // checks add defense in depth against URL fetches, script schemes, and declaration breakout.
    let forbidden = ["url(", "expression(", "@import", "javascript:", "behavior:", "-moz-binding", "\\", "<", ">"];
    if forbidden.iter().any(|needle| lower.contains(needle)) || value.contains([';', '{', '}']) {
        return false;
    }
    if COLOR_TOKENS.contains(&token) {
        return (value.starts_with('#') && value[1..].chars().all(|c| c.is_ascii_hexdigit()) && (value.len() == 4 || value.len() == 7 || value.len() == 9))
            || (value.ends_with(')') && (lower.starts_with("rgb(") || lower.starts_with("rgba(") || lower.starts_with("hsl(") || lower.starts_with("hsla(") || lower.starts_with("linear-gradient(") || lower.starts_with("radial-gradient(")));
    }
    if token.starts_with("--nx-font-") {
        return value.chars().all(|c| c.is_ascii_alphanumeric() || " ,-'\"_".contains(c));
    }
    // Dimensions, shadows, gradients, and timing values use a restrained character set.
    value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || " .,#%()+-*/_".contains(c))
}

/// Validates a theme before it can be stored or activated. Returns an actionable message.
pub fn validate_theme(manifest: &ThemeManifest) -> Result<()> {
    if manifest.schema_version != SCHEMA_VERSION {
        return Err(NexoraError::Validation(format!(
            "Theme file version must be {SCHEMA_VERSION}"
        )));
    }
    if !valid_id(&manifest.id) {
        return Err(NexoraError::Validation("Theme ID must be 2-48 lowercase letters, numbers, or hyphens".into()));
    }
    if manifest.name.trim().is_empty() || manifest.name.chars().count() > 60 {
        return Err(NexoraError::Validation("Theme name must contain 1 to 60 characters".into()));
    }
    if manifest.author.trim().is_empty() || manifest.author.chars().count() > 60 {
        return Err(NexoraError::Validation("Theme author must contain 1 to 60 characters".into()));
    }
    if manifest.description.chars().count() > 280 {
        return Err(NexoraError::Validation("Theme description must be at most 280 characters".into()));
    }
    if parse_semver(&manifest.version).is_none() {
        return Err(NexoraError::Validation("Theme version must be a number like 1.0.0".into()));
    }
    let Some(min_app) = parse_semver(&manifest.compatibility.min_app_version) else {
        return Err(NexoraError::Validation("Minimum app version must be a number like 1.0.0".into()));
    };
    if min_app > APP_VERSION {
        return Err(NexoraError::Validation(format!(
            "This theme needs Nexora {} or newer. This app is {}.{}.{}.",
            manifest.compatibility.min_app_version, APP_VERSION.0, APP_VERSION.1, APP_VERSION.2
        )));
    }
    if !matches!(manifest.compatibility.color_mode.as_str(), "dark" | "light") {
        return Err(NexoraError::Validation("Color mode must be dark or light".into()));
    }
    for (name, color) in [
        ("background", &manifest.preview.background),
        ("surface", &manifest.preview.surface),
        ("accent", &manifest.preview.accent),
        ("text", &manifest.preview.text),
    ] {
        if !valid_hex_color(color) {
            return Err(NexoraError::Validation(format!("Preview color {name} must be a six-digit hex color like #1A2B3C")));
        }
    }
    if manifest.tokens.is_empty() || manifest.tokens.len() > 80 {
        return Err(NexoraError::Validation("Theme must define 1 to 80 style settings".into()));
    }
    for (token, value) in &manifest.tokens {
        if !ALLOWED_TOKENS.contains(&token.as_str()) {
            return Err(NexoraError::Validation(format!("Style setting '{token}' is not allowed")));
        }
        if !valid_css_value(token, value) {
            return Err(NexoraError::Validation(format!("Style setting '{token}' has an unsafe or invalid value")));
        }
    }
    Ok(())
}

pub fn parse_theme(json: &str) -> Result<ThemeManifest> {
    if json.len() > MAX_THEME_BYTES {
        return Err(NexoraError::Validation("Theme file is larger than 32 KB".into()));
    }
    let manifest: ThemeManifest = serde_json::from_str(json)
        .map_err(|e| NexoraError::Validation(format!("Theme file could not be read. {e}")))?;
    validate_theme(&manifest)?;
    Ok(manifest)
}

#[derive(Clone)]
pub struct ThemeService {
    db: Database,
}

impl ThemeService {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// Seeds or updates the two first-party themes without overwriting the active selection.
    pub fn install_builtins(&self, now: DateTime<Utc>) -> Result<()> {
        let mut conn = self.db.lock()?;
        let tx = conn.transaction()?;
        let timestamp = rfc3339(now);
        for (_, json) in BUILTIN_THEMES {
            let manifest = parse_theme(json)?;
            tx.execute(
                "INSERT INTO themes (id, name, version, manifest_json, source, installed_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 'builtin', ?5, ?5)
                 ON CONFLICT(id) DO UPDATE SET name = excluded.name, version = excluded.version,
                   manifest_json = excluded.manifest_json, source = 'builtin', updated_at = excluded.updated_at",
                params![manifest.id, manifest.name, manifest.version, json, timestamp],
            )?;
        }
        let has_theme: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM settings WHERE key = 'active_theme')", [], |r| r.get(0))?;
        if !has_theme {
            tx.execute(
                "INSERT INTO settings (key, value, updated_at) VALUES ('active_theme', 'nexora-obsidian', ?1)",
                [&timestamp],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list_themes(&self) -> Result<Vec<ThemeView>> {
        let active = self.active_id()?;
        let conn = self.db.lock()?;
        let mut stmt = conn.prepare("SELECT manifest_json, source, installed_at FROM themes ORDER BY source, lower(name)")?;
        let rows = stmt
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut themes = Vec::with_capacity(rows.len());
        for (json, source, installed_at) in rows {
            let manifest: ThemeManifest = serde_json::from_str(&json)
                .map_err(|e| NexoraError::Internal(format!("A saved theme is damaged. {e}")))?;
            let is_active = manifest.id == active;
            themes.push(ThemeView { manifest, source, active: is_active, installed_at });
        }
        // Active theme first, then built-ins, then community themes.
        themes.sort_by_key(|t| (!t.active, t.source != "builtin", t.manifest.name.to_lowercase()));
        Ok(themes)
    }

    pub fn active_id(&self) -> Result<String> {
        Ok(self.db.get_setting("active_theme")?.unwrap_or_else(|| "nexora-obsidian".into()))
    }

    pub fn active_theme(&self) -> Result<ThemeManifest> {
        let id = self.active_id()?;
        let conn = self.db.lock()?;
        let json: String = conn
            .query_row("SELECT manifest_json FROM themes WHERE id = ?1", [&id], |row| row.get(0))
            .optional()?
            .ok_or_else(|| NexoraError::NotFound(format!("Theme '{id}'")))?;
        let manifest: ThemeManifest = serde_json::from_str(&json)?;
        validate_theme(&manifest)?;
        Ok(manifest)
    }

    /// Installs or updates a locally supplied community theme. The theme is not activated.
    pub fn install(&self, json: &str, now: DateTime<Utc>) -> Result<ThemeView> {
        let manifest = parse_theme(json)?;
        let mut conn = self.db.lock()?;
        let tx = conn.transaction()?;
        let timestamp = rfc3339(now);
        tx.execute(
            "INSERT INTO themes (id, name, version, manifest_json, source, installed_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'community', ?5, ?5)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, version = excluded.version,
               manifest_json = excluded.manifest_json, updated_at = excluded.updated_at
             WHERE themes.source != 'builtin'",
            params![manifest.id, manifest.name, manifest.version, json, timestamp],
        )?;
        // A built-in id cannot be replaced by a community package.
        let stored_source: String = tx.query_row("SELECT source FROM themes WHERE id = ?1", [&manifest.id], |r| r.get(0))?;
        if stored_source == "builtin" {
            return Err(NexoraError::Conflict("Built-in themes cannot be replaced".into()));
        }
        tx.commit()?;
        drop(conn);
        let active = self.active_id()? == manifest.id;
        Ok(ThemeView { manifest, source: "community".into(), active, installed_at: timestamp })
    }

    pub fn activate(&self, theme_id: &str) -> Result<()> {
        let conn = self.db.lock()?;
        let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM themes WHERE id = ?1)", [theme_id], |r| r.get(0))?;
        if !exists {
            return Err(NexoraError::NotFound(format!("Theme '{theme_id}'")));
        }
        drop(conn);
        self.db.set_setting("active_theme", theme_id)
    }

    pub fn remove(&self, theme_id: &str) -> Result<()> {
        let conn = self.db.lock()?;
        let source: Option<String> = conn
            .query_row("SELECT source FROM themes WHERE id = ?1", [theme_id], |row| row.get(0))
            .optional()?;
        let Some(source) = source else {
            return Err(NexoraError::NotFound(format!("Theme '{theme_id}'")));
        };
        if source == "builtin" {
            return Err(NexoraError::PermissionDenied("Built-in themes cannot be removed".into()));
        }
        drop(conn);
        if self.active_id()? == theme_id {
            return Err(NexoraError::Conflict("Activate another theme before removing this one".into()));
        }
        self.db.lock()?.execute("DELETE FROM themes WHERE id = ?1", [theme_id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-06-01T10:00:00Z").unwrap().with_timezone(&Utc)
    }

    fn setup() -> (ThemeService, DateTime<Utc>) {
        let db = Database::open_in_memory().unwrap();
        let service = ThemeService::new(db);
        service.install_builtins(now()).unwrap();
        (service, now())
    }

    fn community_theme(id: &str, token_value: &str) -> String {
        json!({
            "schemaVersion": "1.0", "id": id, "name": "Plum Dusk", "version": "1.2.0", "author": "Community",
            "description": "A quiet plum variant", "compatibility": {"minAppVersion": "0.1.0", "colorMode": "dark"},
            "preview": {"background": "#141419", "surface": "#1D1B26", "accent": "#C5F36A", "text": "#F5F2F8"},
            "tokens": {"--nx-bg": "#141419", "--nx-secondary": token_value}
        }).to_string()
    }

    #[test]
    fn builtins_are_valid_and_obsidian_is_default() {
        let (service, _) = setup();
        let themes = service.list_themes().unwrap();
        assert_eq!(themes.len(), 2);
        assert!(themes[0].active);
        assert_eq!(service.active_theme().unwrap().id, "nexora-obsidian");
        for theme in &themes {
            assert_eq!(theme.source, "builtin");
            assert!(validate_theme(&theme.manifest).is_ok());
        }
    }

    #[test]
    fn install_activate_and_remove_community_theme() {
        let (service, now) = setup();
        let view = service.install(&community_theme("plum-dusk", "#60466F"), now).unwrap();
        assert!(!view.active);
        assert_eq!(view.source, "community");
        service.activate("plum-dusk").unwrap();
        assert_eq!(service.active_theme().unwrap().name, "Plum Dusk");
        let err = service.remove("plum-dusk").unwrap_err();
        assert!(matches!(err, NexoraError::Conflict(_)));
        service.activate("nexora-obsidian").unwrap();
        service.remove("plum-dusk").unwrap();
        assert_eq!(service.list_themes().unwrap().len(), 2);
    }

    #[test]
    fn theme_cannot_override_builtin_id_or_unknown_tokens() {
        let (service, now) = setup();
        assert!(matches!(service.install(&community_theme("nexora-obsidian", "#60466F"), now), Err(NexoraError::Conflict(_))));
        let mut manifest: serde_json::Value = serde_json::from_str(&community_theme("evil-theme", "#60466F")).unwrap();
        manifest["tokens"]["--nx-app-region"] = json!("fixed");
        assert!(parse_theme(&manifest.to_string()).is_err());
    }

    #[test]
    fn unsafe_css_values_are_rejected() {
        for payload in [
            "url(https://tracker.example/x.png)",
            "red; background: url(x)",
            "expression(alert(1))",
            "javascript:alert(1)",
            "@import 'x'",
        ] {
            let json = community_theme("bad-theme", payload);
            assert!(parse_theme(&json).is_err(), "payload should be rejected: {payload}");
        }
    }

    #[test]
    fn incompatible_or_malformed_manifests_are_rejected() {
        let mut value: serde_json::Value = serde_json::from_str(&community_theme("future-theme", "#60466F")).unwrap();
        value["compatibility"]["minAppVersion"] = json!("9.0.0");
        assert!(parse_theme(&value.to_string()).is_err());
        let mut value: serde_json::Value = serde_json::from_str(&community_theme("Bad ID", "#60466F")).unwrap();
        assert!(parse_theme(&value.to_string()).is_err());
        value = serde_json::from_str(&community_theme("valid-id", "#60466F")).unwrap();
        value["preview"]["accent"] = json!("not-a-color");
        assert!(parse_theme(&value.to_string()).is_err());
        assert!(parse_theme(&"x".repeat(40_000)).is_err());
    }
}
