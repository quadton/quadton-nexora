use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use rusqlite::{params, params_from_iter, types::Value as SqlValue, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::adapters::OwnedGame;
use crate::db::Database;
use crate::error::{NexoraError, Result};
use crate::models::{
    normalize_title, rfc3339, BacklogStatus, Collection, DiscoveredGame, GameDetail, GameSummary, Installation,
    LaunchMethod, LaunchProfile, LibraryFilter, Platform, PlatformPresence, Tag,
};
use crate::steam_web::{is_placeholder_title, needs_steam_cover, STEAM_FALLBACK_TITLE};
use crate::sync;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub games_created: usize,
    pub games_linked: usize,
    pub installations_upserted: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ManualGameInput {
    pub title: String,
    pub install_path: String,
    pub executable_path: Option<String>,
    pub launch_uri: Option<String>,
    #[serde(default)]
    pub developer: Option<String>,
    #[serde(default)]
    pub publisher: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
}

impl ManualGameInput {
    fn validate(&self) -> Result<()> {
        let title = self.title.trim();
        if title.is_empty() || title.chars().count() > 200 {
            return Err(NexoraError::Validation("Title must contain 1 to 200 characters".into()));
        }
        if self.install_path.trim().is_empty() || self.install_path.contains('\0') {
            return Err(NexoraError::Validation("Enter a valid installation folder".into()));
        }
        if self.executable_path.is_none() && self.launch_uri.is_none() {
            return Err(NexoraError::Validation(
                "Enter a game file or a launch link".into(),
            ));
        }
        if let Some(uri) = &self.launch_uri {
            crate::launcher::validate_launch_uri(uri)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamMetadataTarget {
    pub appid: u32,
    pub title: String,
    pub needs_name: bool,
    pub needs_cover: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamMetadataUpdate {
    pub appid: u32,
    pub title: Option<String>,
    pub cover_url: Option<String>,
}

#[derive(Clone)]
pub struct Library {
    db: Database,
}

impl Library {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// Imports adapter output. Matching order: platform identity, then normalized title.
    /// A detected installation never creates verified ownership.
    pub fn import_discovery(&self, games: &[DiscoveredGame], now: DateTime<Utc>) -> Result<ImportSummary> {
        let mut conn = self.db.lock()?;
        let tx = conn.transaction()?;
        let mut summary = ImportSummary::default();
        for game in games {
            let (_, created, installation_id) = import_one(&tx, game, now)?;
            if created {
                summary.games_created += 1;
            } else {
                summary.games_linked += 1;
            }
            if installation_id.is_some() {
                summary.installations_upserted += 1;
            }
            let game_id = game_id_for_identity(&tx, game.platform, &game.platform_game_id)?;
            sync::enqueue_library_game_tx(&tx, &game_id, now)?;
        }
        tx.commit()?;
        Ok(summary)
    }

    pub fn add_manual_game(&self, input: ManualGameInput, now: DateTime<Utc>) -> Result<String> {
        input.validate()?;
        let mut conn = self.db.lock()?;
        let tx = conn.transaction()?;
        let discovered = DiscoveredGame {
            platform: Platform::Manual,
            platform_game_id: format!("manual:{}", Uuid::new_v4()),
            title: input.title.trim().to_string(),
            description: None,
            developer: input.developer,
            publisher: input.publisher,
            release_date: None,
            genres: input.genres,
            cover_url: None,
            hero_url: None,
            accent_color: None,
            installation: Some(crate::models::DetectedInstallation {
                platform: Platform::Manual,
                install_path: input.install_path,
                executable_path: input.executable_path,
                launch_uri: input.launch_uri,
                label: "Hand-added game".into(),
            }),
        };
        let (game_id, _, _) = import_one(&tx, &discovered, now)?;
        sync::enqueue_library_game_tx(&tx, &game_id, now)?;
        tx.commit()?;
        Ok(game_id)
    }

    /// Links officially retrieved owned games to local identities and ownership records.
    /// It creates no installations: ownership and installation are separate facts.
    pub fn apply_verified_ownership(
        &self,
        platform: Platform,
        external_account_id: &str,
        display_name: &str,
        verification_method: &str,
        owned: &[OwnedGame],
        now: DateTime<Utc>,
    ) -> Result<(String, usize)> {
        if external_account_id.trim().is_empty() {
            return Err(NexoraError::Validation("Enter your account ID".into()));
        }
        let mut conn = self.db.lock()?;
        let tx = conn.transaction()?;
        let timestamp = rfc3339(now);
        let existing_account: Option<String> = tx
            .query_row(
                "SELECT id FROM platform_accounts WHERE platform = ?1 AND external_account_id = ?2",
                params![platform.as_str(), external_account_id],
                |row| row.get(0),
            )
            .optional()?;
        let account_id = existing_account.unwrap_or_else(|| Uuid::new_v4().to_string());
        tx.execute(
            "INSERT INTO platform_accounts (id, platform, external_account_id, display_name, connection_state, last_synced_at, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'connected', ?5, ?5, ?5)
             ON CONFLICT(id) DO UPDATE SET display_name = excluded.display_name, connection_state = 'connected',
               last_synced_at = excluded.last_synced_at, updated_at = excluded.updated_at",
            params![account_id, platform.as_str(), external_account_id, display_name, timestamp],
        )?;

        let mut linked = 0usize;
        for game in owned {
            if game.platform_game_id.trim().is_empty() || game.title.trim().is_empty() {
                continue;
            }
            let game_id: Option<String> = tx
                .query_row(
                    "SELECT game_id FROM game_identities WHERE platform = ?1 AND platform_game_id = ?2",
                    params![platform.as_str(), game.platform_game_id],
                    |row| row.get(0),
                )
                .optional()?;
            let game_id = match game_id {
                Some(id) => {
                    if platform == Platform::Steam {
                        if let Ok(appid) = game.platform_game_id.trim().parse::<u32>() {
                            let stored_title: Option<String> = tx
                                .query_row("SELECT canonical_title FROM games WHERE id = ?1", [&id], |row| row.get(0))
                                .optional()?;
                            let stored_is_placeholder = stored_title
                                .as_deref()
                                .is_some_and(|title| is_placeholder_title(appid, title));
                            let new_title = game.title.trim();
                            let new_is_placeholder = is_placeholder_title(appid, new_title);
                            let stored_title_changed = stored_title
                                .as_deref()
                                .map(str::trim)
                                .is_some_and(|title| title != new_title);
                            if stored_is_placeholder
                                && stored_title_changed
                                && (!new_is_placeholder || new_title == STEAM_FALLBACK_TITLE)
                            {
                                tx.execute(
                                    "UPDATE games SET canonical_title = ?1, sort_title = ?2, updated_at = ?3 WHERE id = ?4",
                                    params![new_title, normalize_title(new_title), timestamp, id],
                                )?;
                                tx.execute(
                                    "UPDATE game_identities SET title = ?1, updated_at = ?2 WHERE platform = ?3 AND platform_game_id = ?4",
                                    params![new_title, timestamp, platform.as_str(), game.platform_game_id],
                                )?;
                            }
                        }
                    }
                    id
                }
                None => {
                    // An owned game may be installed under another platform's identity.
                    // Link by normalized title; otherwise create a new canonical game.
                    // Steam apps without a real name must never merge with each other by the shared
                    // fallback title.
                    let unresolved_steam = platform == Platform::Steam
                        && game
                            .platform_game_id
                            .trim()
                            .parse::<u32>()
                            .is_ok_and(|appid| is_placeholder_title(appid, &game.title));
                    let by_title: Option<String> = if unresolved_steam {
                        None
                    } else {
                        tx.query_row(
                            "SELECT id FROM games WHERE sort_title = ?1 LIMIT 1",
                            [normalize_title(&game.title)],
                            |row| row.get(0),
                        )
                        .optional()?
                    };
                    let id = by_title.unwrap_or_else(|| Uuid::new_v4().to_string());
                    let already_exists: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM games WHERE id = ?1)", [&id], |row| row.get(0))?;
                    if !already_exists {
                        tx.execute(
                            "INSERT INTO games (id, canonical_title, sort_title, genres, cover_url, created_at, updated_at)
                             VALUES (?1, ?2, ?3, '[]', ?4, ?5, ?5)",
                            params![id, game.title.trim(), normalize_title(&game.title), game.cover_url, timestamp],
                        )?;
                    }
                    tx.execute(
                        "INSERT INTO game_identities (id, game_id, platform, platform_game_id, title, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                        params![Uuid::new_v4().to_string(), id, platform.as_str(), game.platform_game_id, game.title.trim(), timestamp],
                    )?;
                    id
                }
            };
            if let Some(cover_url) = game.cover_url.as_deref().map(str::trim).filter(|url| !url.is_empty()) {
                // Fill a missing or blank cover only; richer local metadata is never overwritten.
                tx.execute(
                    "UPDATE games SET cover_url = CASE WHEN cover_url IS NULL OR trim(cover_url) = '' THEN ?1 ELSE cover_url END WHERE id = ?2",
                    params![cover_url, game_id],
                )?;
            }
            let identity_id: String = tx.query_row(
                "SELECT id FROM game_identities WHERE platform = ?1 AND platform_game_id = ?2",
                params![platform.as_str(), game.platform_game_id],
                |row| row.get(0),
            )?;
            tx.execute(
                "INSERT INTO ownerships (id, account_id, game_identity_id, verification_method, verified_at, last_synced_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5)
                 ON CONFLICT(account_id, game_identity_id) DO UPDATE SET
                   verification_method = excluded.verification_method,
                   verified_at = excluded.verified_at, last_synced_at = excluded.last_synced_at",
                params![Uuid::new_v4().to_string(), account_id, identity_id, verification_method, timestamp],
            )?;
            if let Some(minutes) = game.playtime_minutes {
                // Official platform playtime is stored separately from detected playtime sessions.
                tx.execute(
                    "INSERT INTO platform_playtime (platform, platform_game_id, game_id, playtime_minutes, fetched_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(platform, platform_game_id) DO UPDATE SET
                       game_id = excluded.game_id, playtime_minutes = excluded.playtime_minutes, fetched_at = excluded.fetched_at",
                    params![platform.as_str(), game.platform_game_id, game_id, minutes.max(0), timestamp],
                )?;
            }
            linked += 1;
            sync::enqueue_library_game_tx(&tx, &game_id, now)?;
        }
        tx.commit()?;
        Ok((account_id, linked))
    }

    /// Steam titles already in the local library, keyed by app ID. Used as the app-details cache.
    pub fn steam_known_titles(&self) -> Result<BTreeMap<u32, String>> {
        let conn = self.db.lock()?;
        let mut stmt = conn.prepare(
            "SELECT gi.platform_game_id, g.canonical_title
             FROM game_identities gi JOIN games g ON g.id = gi.game_id
             WHERE gi.platform = 'steam'",
        )?;
        let rows = stmt
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows
            .into_iter()
            .filter_map(|(id, title)| {
                let appid = id.trim().parse::<u32>().ok()?;
                (!is_placeholder_title(appid, &title)).then_some((appid, title))
            })
            .collect())
    }

    /// Steam rows that still show a placeholder title or have no usable cover image. Used for a
    /// read-only repair pass on library load and Refresh.
    pub fn steam_metadata_targets(&self) -> Result<Vec<SteamMetadataTarget>> {
        let conn = self.db.lock()?;
        let mut stmt = conn.prepare(
            "SELECT gi.platform_game_id, g.canonical_title, g.cover_url
             FROM game_identities gi JOIN games g ON g.id = gi.game_id
             WHERE gi.platform = 'steam' ORDER BY gi.platform_game_id",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows
            .into_iter()
            .filter_map(|(id, title, cover_url)| {
                let appid = id.trim().parse::<u32>().ok()?;
                let needs_name = is_placeholder_title(appid, &title);
                let needs_cover = needs_steam_cover(appid, cover_url.as_deref());
                (needs_name || needs_cover).then_some(SteamMetadataTarget {
                    appid,
                    title,
                    needs_name,
                    needs_cover,
                })
            })
            .collect())
    }

    /// Applies repaired Steam titles and covers. Real user or local metadata is never overwritten;
    /// only placeholder titles and missing/legacy icon covers are replaced.
    pub fn apply_steam_metadata(&self, updates: &[SteamMetadataUpdate], now: DateTime<Utc>) -> Result<usize> {
        if updates.is_empty() {
            return Ok(0);
        }
        let mut conn = self.db.lock()?;
        let tx = conn.transaction()?;
        let timestamp = rfc3339(now);
        let mut changed = 0usize;
        for update in updates {
            let row: Option<(String, String, String, String, Option<String>)> = tx
                .query_row(
                    "SELECT gi.id, gi.game_id, g.canonical_title, gi.title, g.cover_url
                     FROM game_identities gi JOIN games g ON g.id = gi.game_id
                     WHERE gi.platform = 'steam' AND gi.platform_game_id = ?1",
                    [update.appid.to_string()],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
                )
                .optional()?;
            let Some((identity_id, game_id, canonical_title, identity_title, cover_url)) = row else {
                continue;
            };
            let mut game_changed = false;
            if let Some(new_title) = update.title.as_deref().map(str::trim).filter(|title| !title.is_empty()) {
                let accepted = !is_placeholder_title(update.appid, new_title) || new_title == STEAM_FALLBACK_TITLE;
                if accepted && is_placeholder_title(update.appid, &canonical_title) && canonical_title.trim() != new_title {
                    tx.execute(
                        "UPDATE games SET canonical_title = ?1, sort_title = ?2, updated_at = ?3 WHERE id = ?4",
                        params![new_title, normalize_title(new_title), timestamp, game_id],
                    )?;
                    game_changed = true;
                }
                if accepted && is_placeholder_title(update.appid, &identity_title) && identity_title.trim() != new_title {
                    tx.execute(
                        "UPDATE game_identities SET title = ?1, updated_at = ?2 WHERE id = ?3",
                        params![new_title, timestamp, identity_id],
                    )?;
                    game_changed = true;
                }
            }
            if let Some(new_cover) = update.cover_url.as_deref().map(str::trim).filter(|url| url.starts_with("https://")) {
                let current = cover_url.as_deref().map(str::trim).filter(|url| !url.is_empty());
                if needs_steam_cover(update.appid, cover_url.as_deref()) && current != Some(new_cover) {
                    tx.execute(
                        "UPDATE games SET cover_url = ?1, updated_at = ?2 WHERE id = ?3",
                        params![new_cover, timestamp, game_id],
                    )?;
                    game_changed = true;
                }
            }
            if game_changed {
                changed += 1;
                sync::enqueue_library_game_tx(&tx, &game_id, now)?;
            }
        }
        tx.commit()?;
        Ok(changed)
    }

    /// Sets the connection state of an existing platform account (for example `expired` or
    /// `revoked`). It never creates accounts and never deletes local games or playtime.
    pub fn set_platform_connection_state(&self, platform: Platform, state: &str, now: DateTime<Utc>) -> Result<()> {
        if !matches!(state, "connected" | "expired" | "local_only" | "revoked") {
            return Err(NexoraError::Validation(format!("unknown platform account state: {state}")));
        }
        let conn = self.db.lock()?;
        conn.execute(
            "UPDATE platform_accounts SET connection_state = ?1, updated_at = ?2 WHERE platform = ?3",
            params![state, rfc3339(now), platform.as_str()],
        )?;
        Ok(())
    }

    /// Official playtime reported by platform APIs, kept separate from detected sessions.
    pub fn platform_playtime(&self, game_id: &str) -> Result<Vec<crate::models::PlatformPlaytime>> {
        let conn = self.db.lock()?;
        let mut stmt = conn.prepare(
            "SELECT platform, platform_game_id, playtime_minutes, fetched_at
             FROM platform_playtime WHERE game_id = ?1 ORDER BY platform",
        )?;
        let rows = stmt
            .query_map([game_id], |row| {
                Ok(crate::models::PlatformPlaytime {
                    platform: row.get(0)?,
                    platform_game_id: row.get(1)?,
                    playtime_minutes: row.get(2)?,
                    fetched_at: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn list_games(&self, filter: &LibraryFilter) -> Result<Vec<GameSummary>> {
        let conn = self.db.lock()?;
        let mut sql = String::from(
            "SELECT g.id, g.canonical_title, g.description, g.developer, g.publisher, g.release_date,
                    g.genres, g.cover_url, g.hero_url, g.accent_color,
                    EXISTS(SELECT 1 FROM favorites f WHERE f.game_id = g.id),
                    EXISTS(SELECT 1 FROM installations i WHERE i.game_id = g.id AND i.status = 'installed'),
                    EXISTS(SELECT 1 FROM game_identities gi JOIN ownerships o ON o.game_identity_id = gi.id WHERE gi.game_id = g.id),
                    COALESCE((SELECT SUM(ps.duration_seconds) FROM play_sessions ps WHERE ps.game_id = g.id AND ps.status = 'completed'), 0),
                    (SELECT MAX(ps.ended_at) FROM play_sessions ps WHERE ps.game_id = g.id AND ps.status = 'completed'),
                    (SELECT b.status FROM backlog_entries b WHERE b.game_id = g.id),
                    g.created_at, g.updated_at
             FROM games g WHERE 1 = 1",
        );
        let mut args: Vec<SqlValue> = Vec::new();

        if let Some(query) = filter.query.as_ref().map(|q| q.trim()).filter(|q| !q.is_empty()) {
            let pattern = format!("%{}%", escape_like(&query.to_lowercase()));
            sql.push_str(
                " AND (lower(g.canonical_title) LIKE ? ESCAPE '\\' OR lower(COALESCE(g.developer, '')) LIKE ? ESCAPE '\\'
                  OR lower(COALESCE(g.publisher, '')) LIKE ? ESCAPE '\\')",
            );
            for _ in 0..3 {
                args.push(SqlValue::Text(pattern.clone()));
            }
        }
        if let Some(platform) = filter.platform {
            sql.push_str(" AND EXISTS(SELECT 1 FROM game_identities gi WHERE gi.game_id = g.id AND gi.platform = ?)");
            args.push(SqlValue::Text(platform.as_str().into()));
        }
        if let Some(genre) = filter.genre.as_ref().filter(|g| !g.trim().is_empty()) {
            sql.push_str(" AND EXISTS(SELECT 1 FROM json_each(g.genres) je WHERE lower(je.value) = ?)");
            args.push(SqlValue::Text(genre.trim().to_lowercase()));
        }
        if let Some(true) = filter.favorite {
            sql.push_str(" AND EXISTS(SELECT 1 FROM favorites f WHERE f.game_id = g.id)");
        }
        if let Some(collection_id) = &filter.collection_id {
            sql.push_str(" AND EXISTS(SELECT 1 FROM collection_items ci WHERE ci.game_id = g.id AND ci.collection_id = ?)");
            args.push(SqlValue::Text(collection_id.clone()));
        }
        if let Some(tag_id) = &filter.tag_id {
            sql.push_str(" AND EXISTS(SELECT 1 FROM game_tags gt WHERE gt.game_id = g.id AND gt.tag_id = ?)");
            args.push(SqlValue::Text(tag_id.clone()));
        }

        match filter.sort.as_deref().unwrap_or("title") {
            "recent" => sql.push_str(" ORDER BY (SELECT MAX(ps.ended_at) FROM play_sessions ps WHERE ps.game_id = g.id) DESC NULLS LAST, lower(g.canonical_title) ASC"),
            "playtime" => sql.push_str(" ORDER BY 14 DESC, lower(g.canonical_title) ASC"),
            "release" => sql.push_str(" ORDER BY g.release_date DESC NULLS LAST, lower(g.canonical_title) ASC"),
            "added" => sql.push_str(" ORDER BY g.created_at DESC, lower(g.canonical_title) ASC"),
            _ => sql.push_str(" ORDER BY g.sort_title ASC"),
        }

        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(args.iter()), map_summary)?;
        let mut games = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        attach_presence(&conn, &mut games)?;

        if let Some(required) = filter.presence.as_deref() {
            games.retain(|g| match required {
                "installed" => g.installed,
                "owned" => g.ownership_verified,
                _ => true,
            });
        }
        if let Some(platform) = filter.platform {
            games.retain(|g| g.platforms.iter().any(|p| p.platform == platform));
        }
        Ok(games)
    }

    pub fn get_game(&self, game_id: &str) -> Result<GameDetail> {
        let conn = self.db.lock()?;
        let summary = load_summary(&conn, game_id)?
            .ok_or_else(|| NexoraError::NotFound(format!("game {game_id}")))?;
        let installations = load_installations(&conn, game_id)?;
        let launch_profiles = load_launch_profiles(&conn, game_id)?;
        let mut tag_stmt = conn.prepare(
            "SELECT t.id, t.name, t.color FROM tags t JOIN game_tags gt ON gt.tag_id = t.id WHERE gt.game_id = ?1 ORDER BY t.name",
        )?;
        let tags = tag_stmt
            .query_map([game_id], |row| Ok(Tag { id: row.get(0)?, name: row.get(1)?, color: row.get(2)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut collection_stmt = conn.prepare("SELECT collection_id FROM collection_items WHERE game_id = ?1 ORDER BY collection_id")?;
        let collection_ids = collection_stmt
            .query_map([game_id], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        Ok(GameDetail { game: summary, installations, launch_profiles, tags, collection_ids })
    }

    pub fn set_favorite(&self, game_id: &str, favorite: bool, now: DateTime<Utc>) -> Result<()> {
        let mut conn = self.db.lock()?;
        let tx = conn.transaction()?;
        ensure_game_exists(&tx, game_id)?;
        if favorite {
            tx.execute("INSERT OR IGNORE INTO favorites (game_id, added_at) VALUES (?1, ?2)", params![game_id, rfc3339(now)])?;
        } else {
            tx.execute("DELETE FROM favorites WHERE game_id = ?1", [game_id])?;
        }
        let payload = sync::favorite_payload(game_id, favorite, now);
        sync::enqueue_upsert_tx(&tx, "favorite", game_id, &payload, now)?;
        tx.commit()?;
        Ok(())
    }

    pub fn create_collection(&self, name: &str, description: Option<&str>, color: Option<&str>, now: DateTime<Utc>) -> Result<Collection> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 80 {
            return Err(NexoraError::Validation("collection name must contain 1 to 80 characters".into()));
        }
        let mut conn = self.db.lock()?;
        let tx = conn.transaction()?;
        let id = Uuid::new_v4().to_string();
        let timestamp = rfc3339(now);
        tx.execute(
            "INSERT INTO collections (id, name, description, color, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![id, name, description, color, timestamp],
        )?;
        sync::enqueue_collection_tx(&tx, &id, now)?;
        tx.commit()?;
        Ok(Collection {
            id,
            name: name.to_string(),
            description: description.map(str::to_string),
            color: color.map(str::to_string),
            game_ids: Vec::new(),
            created_at: timestamp.clone(),
            updated_at: timestamp,
        })
    }

    pub fn set_collection_games(&self, collection_id: &str, game_ids: &[String], now: DateTime<Utc>) -> Result<()> {
        let mut conn = self.db.lock()?;
        let tx = conn.transaction()?;
        ensure_collection_exists(&tx, collection_id)?;
        for game_id in game_ids {
            ensure_game_exists(&tx, game_id)?;
        }
        tx.execute("DELETE FROM collection_items WHERE collection_id = ?1", [collection_id])?;
        for game_id in game_ids {
            tx.execute(
                "INSERT OR IGNORE INTO collection_items (collection_id, game_id, added_at) VALUES (?1, ?2, ?3)",
                params![collection_id, game_id, rfc3339(now)],
            )?;
        }
        tx.execute("UPDATE collections SET updated_at = ?1 WHERE id = ?2", params![rfc3339(now), collection_id])?;
        sync::enqueue_collection_tx(&tx, collection_id, now)?;
        tx.commit()?;
        Ok(())
    }

    pub fn delete_collection(&self, collection_id: &str, now: DateTime<Utc>) -> Result<()> {
        let mut conn = self.db.lock()?;
        let tx = conn.transaction()?;
        ensure_collection_exists(&tx, collection_id)?;
        let name: String = tx.query_row("SELECT name FROM collections WHERE id = ?1", [collection_id], |row| row.get(0))?;
        tx.execute("DELETE FROM collections WHERE id = ?1", [collection_id])?;
        let payload = serde_json::json!({ "id": collection_id, "name": name, "deleted": true, "updatedAt": rfc3339(now) });
        sync::enqueue_upsert_tx(&tx, "collection", collection_id, &payload, now)?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_collections(&self) -> Result<Vec<Collection>> {
        let conn = self.db.lock()?;
        let mut stmt = conn.prepare("SELECT id, name, description, color, created_at, updated_at FROM collections ORDER BY lower(name)")?;
        let rows = stmt
            .query_map([], |row| {
                Ok(Collection {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    description: row.get(2)?,
                    color: row.get(3)?,
                    game_ids: Vec::new(),
                    created_at: row.get(4)?,
                    updated_at: row.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut collections = rows;
        for collection in &mut collections {
            let mut ids = conn.prepare("SELECT game_id FROM collection_items WHERE collection_id = ?1 ORDER BY added_at")?;
            collection.game_ids = ids.query_map([&collection.id], |row| row.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
        }
        Ok(collections)
    }

    pub fn tag_game(&self, game_id: &str, name: &str, color: Option<&str>, now: DateTime<Utc>) -> Result<Tag> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 40 {
            return Err(NexoraError::Validation("tag name must contain 1 to 40 characters".into()));
        }
        let mut conn = self.db.lock()?;
        let tx = conn.transaction()?;
        ensure_game_exists(&tx, game_id)?;
        let existing: Option<(String, Option<String>)> = tx
            .query_row("SELECT id, color FROM tags WHERE lower(name) = lower(?1)", [name], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()?;
        let (tag_id, tag_color) = match existing {
            Some((id, existing_color)) => {
                if let Some(color) = color {
                    tx.execute("UPDATE tags SET color = ?1 WHERE id = ?2", params![color, id])?;
                    (id, Some(color.to_string()))
                } else {
                    (id, existing_color)
                }
            }
            None => {
                let id = Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO tags (id, name, color, created_at) VALUES (?1, ?2, ?3, ?4)",
                    params![id, name, color, rfc3339(now)],
                )?;
                (id, color.map(str::to_string))
            }
        };
        tx.execute("INSERT OR IGNORE INTO game_tags (game_id, tag_id) VALUES (?1, ?2)", params![game_id, tag_id])?;
        tx.commit()?;
        Ok(Tag { id: tag_id, name: name.to_string(), color: tag_color })
    }

    pub fn remove_tag(&self, game_id: &str, tag_id: &str) -> Result<()> {
        let conn = self.db.lock()?;
        let changed = conn.execute("DELETE FROM game_tags WHERE game_id = ?1 AND tag_id = ?2", params![game_id, tag_id])?;
        if changed == 0 {
            return Err(NexoraError::NotFound("tag link".into()));
        }
        Ok(())
    }

    pub fn list_tags(&self) -> Result<Vec<Tag>> {
        let conn = self.db.lock()?;
        let mut stmt = conn.prepare("SELECT id, name, color FROM tags ORDER BY lower(name)")?;
        let tags = stmt
            .query_map([], |row| Ok(Tag { id: row.get(0)?, name: row.get(1)?, color: row.get(2)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(tags)
    }

    pub fn save_launch_profile(
        &self,
        game_id: &str,
        installation_id: Option<&str>,
        name: &str,
        method: LaunchMethod,
        arguments: &[String],
        is_default: bool,
        now: DateTime<Utc>,
    ) -> Result<LaunchProfile> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 {
            return Err(NexoraError::Validation("profile name must contain 1 to 60 characters".into()));
        }
        if arguments.len() > 64 || arguments.iter().any(|a| a.len() > 2048 || a.contains('\0')) {
            return Err(NexoraError::Validation("launch arguments exceed safe limits".into()));
        }
        let mut conn = self.db.lock()?;
        let tx = conn.transaction()?;
        ensure_game_exists(&tx, game_id)?;
        if let Some(installation_id) = installation_id {
            let owner: Option<String> = tx
                .query_row("SELECT game_id FROM installations WHERE id = ?1", [installation_id], |row| row.get(0))
                .optional()?;
            if owner.as_deref() != Some(game_id) {
                return Err(NexoraError::Validation("installation does not belong to this game".into()));
            }
        }
        if is_default {
            tx.execute("UPDATE launch_profiles SET is_default = 0 WHERE game_id = ?1", [game_id])?;
        }
        let id = Uuid::new_v4().to_string();
        let args_json = serde_json::to_string(arguments)?;
        tx.execute(
            "INSERT INTO launch_profiles (id, game_id, installation_id, name, launch_method, arguments, is_default, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![id, game_id, installation_id, name, method.as_str(), args_json, is_default as i64, rfc3339(now)],
        )?;
        tx.commit()?;
        Ok(LaunchProfile {
            id,
            game_id: game_id.to_string(),
            installation_id: installation_id.map(str::to_string),
            name: name.to_string(),
            launch_method: method,
            arguments: arguments.to_vec(),
            is_default,
            created_at: rfc3339(now),
        })
    }

    pub fn set_primary_installation(&self, game_id: &str, installation_id: &str, now: DateTime<Utc>) -> Result<()> {
        let mut conn = self.db.lock()?;
        let tx = conn.transaction()?;
        let owner: Option<String> = tx
            .query_row("SELECT game_id FROM installations WHERE id = ?1", [installation_id], |row| row.get(0))
            .optional()?;
        if owner.as_deref() != Some(game_id) {
            return Err(NexoraError::Validation("installation does not belong to this game".into()));
        }
        tx.execute("UPDATE installations SET is_primary = 0 WHERE game_id = ?1", [game_id])?;
        tx.execute(
            "UPDATE installations SET is_primary = 1, last_seen_at = ?1 WHERE id = ?2",
            params![rfc3339(now), installation_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn platform_accounts(&self) -> Result<Vec<serde_json::Value>> {
        let conn = self.db.lock()?;
        let mut stmt = conn.prepare(
            "SELECT pa.id, pa.platform, pa.external_account_id, pa.display_name, pa.connection_state, pa.last_synced_at,
                    (SELECT COUNT(*) FROM ownerships o WHERE o.account_id = pa.id)
             FROM platform_accounts pa ORDER BY pa.platform",
        )?;
        let accounts = stmt
            .query_map([], |row| {
                Ok(serde_json::json!({
                    "id": row.get::<_, String>(0)?,
                    "platform": row.get::<_, String>(1)?,
                    "externalAccountId": row.get::<_, Option<String>>(2)?,
                    "displayName": row.get::<_, Option<String>>(3)?,
                    "connectionState": row.get::<_, String>(4)?,
                    "lastSyncedAt": row.get::<_, Option<String>>(5)?,
                    "verifiedGames": row.get::<_, i64>(6)?,
                }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(accounts)
    }
}

fn escape_like(value: &str) -> String {
    value.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

fn ensure_game_exists(conn: &Connection, game_id: &str) -> Result<()> {
    let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM games WHERE id = ?1)", [game_id], |row| row.get(0))?;
    if !exists {
        return Err(NexoraError::NotFound(format!("game {game_id}")));
    }
    Ok(())
}

fn ensure_collection_exists(conn: &Connection, collection_id: &str) -> Result<()> {
    let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM collections WHERE id = ?1)", [collection_id], |row| row.get(0))?;
    if !exists {
        return Err(NexoraError::NotFound(format!("collection {collection_id}")));
    }
    Ok(())
}

fn game_id_for_identity(conn: &Connection, platform: Platform, platform_game_id: &str) -> Result<String> {
    conn.query_row(
        "SELECT game_id FROM game_identities WHERE platform = ?1 AND platform_game_id = ?2",
        params![platform.as_str(), platform_game_id],
        |row| row.get(0),
    )
    .map_err(|e| NexoraError::Database(e))
}

/// Inserts or links one discovered game. Returns (game_id, created, installation_id).
fn import_one(conn: &Connection, game: &DiscoveredGame, now: DateTime<Utc>) -> Result<(String, bool, Option<String>)> {
    let timestamp = rfc3339(now);
    if game.platform_game_id.trim().is_empty() || game.title.trim().is_empty() {
        return Err(NexoraError::Validation("A platform returned a game without a name".into()));
    }
    let existing_game: Option<String> = conn
        .query_row(
            "SELECT game_id FROM game_identities WHERE platform = ?1 AND platform_game_id = ?2",
            params![game.platform.as_str(), game.platform_game_id],
            |row| row.get(0),
        )
        .optional()?;

    let (game_id, created) = match existing_game {
        Some(id) => (id, false),
        None => {
            let by_title: Option<String> = conn
                .query_row("SELECT id FROM games WHERE sort_title = ?1 LIMIT 1", [normalize_title(&game.title)], |row| row.get(0))
                .optional()?;
            match by_title {
                Some(id) => (id, false),
                None => {
                    let id = Uuid::new_v4().to_string();
                    conn.execute(
                        "INSERT INTO games (id, canonical_title, sort_title, description, developer, publisher, release_date, genres, cover_url, hero_url, accent_color, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)",
                        params![
                            id,
                            game.title.trim(),
                            normalize_title(&game.title),
                            game.description,
                            game.developer,
                            game.publisher,
                            game.release_date,
                            serde_json::to_string(&game.genres)?,
                            game.cover_url,
                            game.hero_url,
                            game.accent_color,
                            timestamp
                        ],
                    )?;
                    (id, true)
                }
            }
        }
    };

    if !created && game.platform == Platform::Steam {
        // A name read from the local manifest is better than a saved Steam placeholder title.
        if let Ok(appid) = game.platform_game_id.trim().parse::<u32>() {
            if !is_placeholder_title(appid, &game.title) {
                let stored_title: Option<String> = conn
                    .query_row("SELECT canonical_title FROM games WHERE id = ?1", [&game_id], |row| row.get(0))
                    .optional()?;
                if stored_title
                    .as_deref()
                    .is_some_and(|title| is_placeholder_title(appid, title))
                {
                    conn.execute(
                        "UPDATE games SET canonical_title = ?1, sort_title = ?2, updated_at = ?3 WHERE id = ?4",
                        params![game.title.trim(), normalize_title(&game.title), timestamp, game_id],
                    )?;
                }
            }
        }
    }

    if !created {
        // Fill only missing metadata; never overwrite richer data with sparse adapter output.
        conn.execute(
            "UPDATE games SET
                description = COALESCE(description, ?1),
                developer = COALESCE(developer, ?2),
                publisher = COALESCE(publisher, ?3),
                release_date = COALESCE(release_date, ?4),
                cover_url = COALESCE(cover_url, ?5),
                hero_url = COALESCE(hero_url, ?6),
                accent_color = COALESCE(accent_color, ?7),
                genres = CASE WHEN genres = '[]' AND ?8 != '[]' THEN ?8 ELSE genres END,
                updated_at = ?9
             WHERE id = ?10",
            params![
                game.description,
                game.developer,
                game.publisher,
                game.release_date,
                game.cover_url,
                game.hero_url,
                game.accent_color,
                serde_json::to_string(&game.genres)?,
                timestamp,
                game_id
            ],
        )?;
    }

    let identity_id: String = match conn
        .query_row(
            "SELECT id FROM game_identities WHERE platform = ?1 AND platform_game_id = ?2",
            params![game.platform.as_str(), game.platform_game_id],
            |row| row.get(0),
        )
        .optional()?
    {
        Some(id) => {
            conn.execute(
                "UPDATE game_identities SET title = ?1, updated_at = ?2 WHERE id = ?3",
                params![game.title.trim(), timestamp, id],
            )?;
            id
        }
        None => {
            let id = Uuid::new_v4().to_string();
            conn.execute(
                "INSERT INTO game_identities (id, game_id, platform, platform_game_id, title, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                params![id, game_id, game.platform.as_str(), game.platform_game_id, game.title.trim(), timestamp],
            )?;
            id
        }
    };

    let installation_id = if let Some(install) = &game.installation {
        let id: String = match conn
            .query_row(
                "SELECT id FROM installations WHERE platform = ?1 AND install_path = ?2",
                params![install.platform.as_str(), install.install_path],
                |row| row.get(0),
            )
            .optional()?
        {
            Some(id) => {
                conn.execute(
                    "UPDATE installations SET game_id = ?1, source_identity_id = ?2, executable_path = COALESCE(?3, executable_path),
                       launch_uri = COALESCE(?4, launch_uri), label = ?5, status = 'installed', last_seen_at = ?6
                     WHERE id = ?7",
                    params![game_id, identity_id, install.executable_path, install.launch_uri, install.label, timestamp, id],
                )?;
                id
            }
            None => {
                let id = Uuid::new_v4().to_string();
                let has_primary: bool = conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM installations WHERE game_id = ?1 AND is_primary = 1)",
                    [&game_id],
                    |row| row.get(0),
                )?;
                conn.execute(
                    "INSERT INTO installations (id, game_id, platform, source_identity_id, install_path, executable_path, launch_uri, label, is_primary, status, detected_at, last_seen_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'installed', ?10, ?10)",
                    params![
                        id, game_id, install.platform.as_str(), identity_id, install.install_path,
                        install.executable_path, install.launch_uri, install.label, (!has_primary) as i64, timestamp
                    ],
                )?;
                id
            }
        };
        Some(id)
    } else {
        None
    };

    Ok((game_id, created, installation_id))
}

fn summary_columns() -> &'static str {
    "g.id, g.canonical_title, g.description, g.developer, g.publisher, g.release_date,
     g.genres, g.cover_url, g.hero_url, g.accent_color,
     EXISTS(SELECT 1 FROM favorites f WHERE f.game_id = g.id),
     EXISTS(SELECT 1 FROM installations i WHERE i.game_id = g.id AND i.status = 'installed'),
     EXISTS(SELECT 1 FROM game_identities gi JOIN ownerships o ON o.game_identity_id = gi.id WHERE gi.game_id = g.id),
     COALESCE((SELECT SUM(ps.duration_seconds) FROM play_sessions ps WHERE ps.game_id = g.id AND ps.status = 'completed'), 0),
     (SELECT MAX(ps.ended_at) FROM play_sessions ps WHERE ps.game_id = g.id AND ps.status = 'completed'),
     (SELECT b.status FROM backlog_entries b WHERE b.game_id = g.id),
     g.created_at, g.updated_at"
}

fn map_summary(row: &Row<'_>) -> rusqlite::Result<GameSummary> {
    let genres_raw: String = row.get(6)?;
    let backlog_raw: Option<String> = row.get(15)?;
    Ok(GameSummary {
        id: row.get(0)?,
        title: row.get(1)?,
        description: row.get(2)?,
        developer: row.get(3)?,
        publisher: row.get(4)?,
        release_date: row.get(5)?,
        genres: serde_json::from_str(&genres_raw).unwrap_or_default(),
        cover_url: row.get(7)?,
        hero_url: row.get(8)?,
        accent_color: row.get(9)?,
        platforms: Vec::new(),
        favorite: row.get::<_, i64>(10)? != 0,
        installed: row.get::<_, i64>(11)? != 0,
        ownership_verified: row.get::<_, i64>(12)? != 0,
        total_playtime_seconds: row.get(13)?,
        last_played_at: row.get(14)?,
        backlog_status: backlog_raw.and_then(|s| s.parse::<BacklogStatus>().ok()),
        created_at: row.get(16)?,
        updated_at: row.get(17)?,
    })
}

fn attach_presence(conn: &Connection, games: &mut [GameSummary]) -> Result<()> {
    if games.is_empty() {
        return Ok(());
    }
    let mut lookup: BTreeMap<String, Vec<PlatformPresence>> = BTreeMap::new();
    let mut stmt = conn.prepare(
        "SELECT gi.game_id, gi.platform,
                EXISTS(SELECT 1 FROM ownerships o WHERE o.game_identity_id = gi.id),
                EXISTS(SELECT 1 FROM installations i WHERE i.game_id = gi.game_id AND i.platform = gi.platform AND i.status = 'installed')
         FROM game_identities gi ORDER BY gi.platform",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)? != 0, row.get::<_, i64>(3)? != 0))
    })?;
    for row in rows {
        let (game_id, platform, owned, installed) = row?;
        if let Ok(platform) = platform.parse::<Platform>() {
            let entry = lookup.entry(game_id).or_default();
            if let Some(existing) = entry.iter_mut().find(|p| p.platform == platform) {
                existing.ownership_verified |= owned;
                existing.installed |= installed;
            } else {
                entry.push(PlatformPresence { platform, ownership_verified: owned, installed });
            }
        }
    }
    for game in games {
        game.platforms = lookup.remove(&game.id).unwrap_or_default();
    }
    Ok(())
}

fn load_summary(conn: &Connection, game_id: &str) -> Result<Option<GameSummary>> {
    let sql = format!("SELECT {} FROM games g WHERE g.id = ?1", summary_columns());
    let summary = conn.query_row(&sql, [game_id], map_summary).optional()?;
    match summary {
        Some(mut game) => {
            let mut one = [game];
            attach_presence(conn, &mut one)?;
            game = one.into_iter().next().expect("one game");
            Ok(Some(game))
        }
        None => Ok(None),
    }
}

pub(crate) fn load_installations(conn: &Connection, game_id: &str) -> Result<Vec<Installation>> {
    let mut stmt = conn.prepare(
        "SELECT id, game_id, platform, source_identity_id, install_path, executable_path, launch_uri, label, is_primary, status, detected_at, last_seen_at
         FROM installations WHERE game_id = ?1 ORDER BY is_primary DESC, label",
    )?;
    let installations = stmt
        .query_map([game_id], |row| {
            let platform_raw: String = row.get(2)?;
            Ok(Installation {
                id: row.get(0)?,
                game_id: row.get(1)?,
                platform: platform_raw.parse().unwrap_or(Platform::Manual),
                source_identity_id: row.get(3)?,
                install_path: row.get(4)?,
                executable_path: row.get(5)?,
                launch_uri: row.get(6)?,
                label: row.get(7)?,
                is_primary: row.get::<_, i64>(8)? != 0,
                status: row.get(9)?,
                detected_at: row.get(10)?,
                last_seen_at: row.get(11)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(installations)
}

pub(crate) fn load_launch_profiles(conn: &Connection, game_id: &str) -> Result<Vec<LaunchProfile>> {
    let mut stmt = conn.prepare(
        "SELECT id, game_id, installation_id, name, launch_method, arguments, is_default, created_at
         FROM launch_profiles WHERE game_id = ?1 ORDER BY is_default DESC, lower(name)",
    )?;
    let rows = stmt
        .query_map([game_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, i64>(6)?,
                row.get::<_, String>(7)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut profiles = Vec::with_capacity(rows.len());
    for (id, game_id, installation_id, name, method, args, is_default, created_at) in rows {
        profiles.push(LaunchProfile {
            id,
            game_id,
            installation_id,
            name,
            launch_method: method.parse().map_err(|_| NexoraError::Internal("A saved launch option is not valid".into()))?,
            arguments: serde_json::from_str(&args).unwrap_or_default(),
            is_default: is_default != 0,
            created_at,
        });
    }
    Ok(profiles)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::DetectedInstallation;

    fn discovered(platform: Platform, id: &str, title: &str, install: Option<&str>) -> DiscoveredGame {
        DiscoveredGame {
            platform,
            platform_game_id: id.into(),
            title: title.into(),
            description: None,
            developer: None,
            publisher: None,
            release_date: None,
            genres: vec!["Action".into()],
            cover_url: None,
            hero_url: None,
            accent_color: None,
            installation: install.map(|path| DetectedInstallation {
                platform,
                install_path: path.into(),
                executable_path: Some(format!("{path}/game.exe")),
                launch_uri: Some(if platform == Platform::Steam { format!("steam://rungameid/{id}") } else { format!("launcher://{id}") }),
                label: "Default".into(),
            }),
        }
    }

    fn service() -> (Database, Library, DateTime<Utc>) {
        let db = Database::open_in_memory().unwrap();
        (db.clone(), Library::new(db), parse_now("2026-01-10T12:00:00Z"))
    }

    fn parse_now(value: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(value).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn installed_game_is_not_verified_ownership() {
        let (db, library, now) = service();
        let summary = library
            .import_discovery(&[discovered(Platform::Steam, "440", "Team Fortress 2", Some("/games/tf2"))], now)
            .unwrap();
        assert_eq!(summary.games_created, 1);
        let game = library.get_game(&library.list_games(&LibraryFilter::default()).unwrap()[0].id).unwrap();
        assert!(game.game.installed);
        assert!(!game.game.ownership_verified);
        assert_eq!(game.installations.len(), 1);
        // Installation alone never inserts an ownership row.
        let conn = db.lock().unwrap();
        let ownerships: i64 = conn.query_row("SELECT COUNT(*) FROM ownerships", [], |r| r.get(0)).unwrap();
        assert_eq!(ownerships, 0);
    }

    #[test]
    fn verified_ownership_without_installation_is_represented() {
        let (_, library, now) = service();
        let (_, linked) = library
            .apply_verified_ownership(
                Platform::Steam,
                "76561198000000000",
                "Player",
                "steam_web_api_get_owned_games",
                &[OwnedGame { platform_game_id: "620".into(), title: "Portal 2".into(), playtime_minutes: Some(10), cover_url: Some("https://cdn.example/620.jpg".into()) }],
                now,
            )
            .unwrap();
        assert_eq!(linked, 1);
        let games = library.list_games(&LibraryFilter::default()).unwrap();
        assert_eq!(games.len(), 1);
        assert!(games[0].ownership_verified);
        assert!(!games[0].installed);
        assert_eq!(games[0].cover_url.as_deref(), Some("https://cdn.example/620.jpg"));
        assert_eq!(library.steam_known_titles().unwrap().get(&620).map(String::as_str), Some("Portal 2"));
        assert!(library.get_game(&games[0].id).unwrap().installations.is_empty());
        library.set_platform_connection_state(Platform::Steam, "revoked", now).unwrap();
        let accounts = library.platform_accounts().unwrap();
        assert_eq!(accounts[0]["connectionState"], "revoked");
        assert!(library.set_platform_connection_state(Platform::Steam, "bogus", now).is_err());
    }

    #[test]
    fn local_scan_replaces_a_steam_placeholder_title_with_the_manifest_name() {
        let (_, library, now) = service();
        library
            .apply_verified_ownership(
                Platform::Steam,
                "76561198000000000",
                "Player",
                "steam_web_api_get_owned_games",
                &[OwnedGame {
                    platform_game_id: "440".into(),
                    title: "Steam app 440".into(),
                    playtime_minutes: Some(0),
                    cover_url: None,
                }],
                now,
            )
            .unwrap();
        assert_eq!(library.list_games(&LibraryFilter::default()).unwrap()[0].title, "Steam app 440");
        library
            .import_discovery(&[discovered(Platform::Steam, "440", "Team Fortress 2", Some("/games/tf2"))], now)
            .unwrap();
        let games = library.list_games(&LibraryFilter::default()).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].title, "Team Fortress 2");
        assert!(games[0].installed);
        assert!(library.steam_metadata_targets().unwrap().iter().all(|target| !target.needs_name));
    }

    #[test]
    fn same_title_on_two_platforms_becomes_one_unified_game_once() {
        let (_, library, now) = service();
        library
            .import_discovery(
                &[
                    discovered(Platform::Steam, "440", "Hollow Signal", Some("/steam/hollow")),
                    discovered(Platform::Epic, "epic-hollow", "Hollow Signal", Some("/epic/hollow")),
                ],
                now,
            )
            .unwrap();
        let games = library.list_games(&LibraryFilter::default()).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].platforms.len(), 2);
        assert_eq!(library.get_game(&games[0].id).unwrap().installations.len(), 2);
    }

    #[test]
    fn same_identity_rescan_is_idempotent() {
        let (_, library, now) = service();
        let input = [discovered(Platform::Steam, "440", "Team Fortress 2", Some("/games/tf2"))];
        let first = library.import_discovery(&input, now).unwrap();
        let second = library.import_discovery(&input, now).unwrap();
        assert_eq!(first.games_created, 1);
        assert_eq!(second.games_created, 0);
        assert_eq!(library.list_games(&LibraryFilter::default()).unwrap().len(), 1);
        assert_eq!(library.list_games(&LibraryFilter::default()).unwrap()[0].platforms.len(), 1);
    }

    #[test]
    fn search_filter_favorite_and_sort_work_together() {
        let (_, library, now) = service();
        library
            .import_discovery(
                &[
                    discovered(Platform::Steam, "1", "Aurora Drift", Some("/games/a")),
                    discovered(Platform::Epic, "2", "Bramble", Some("/games/b")),
                    discovered(Platform::Steam, "3", "Cinder Court", None),
                ],
                now,
            )
            .unwrap();
        let all = library.list_games(&LibraryFilter::default()).unwrap();
        assert_eq!(all.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), vec!["Aurora Drift", "Bramble", "Cinder Court"]);
        library.set_favorite(&all[1].id, true, now).unwrap();
        let favorites = library.list_games(&LibraryFilter { favorite: Some(true), ..Default::default() }).unwrap();
        assert_eq!(favorites.len(), 1);
        assert_eq!(favorites[0].title, "Bramble");
        let installed = library.list_games(&LibraryFilter { presence: Some("installed".into()), ..Default::default() }).unwrap();
        assert_eq!(installed.len(), 2);
        let searched = library.list_games(&LibraryFilter { query: Some("drift".into()), ..Default::default() }).unwrap();
        assert_eq!(searched.len(), 1);
        let sorted = library.list_games(&LibraryFilter { sort: Some("title".into()), ..Default::default() }).unwrap();
        assert_eq!(sorted[0].title, "Aurora Drift");
        // LIKE wildcards from user input are treated literally.
        assert!(library.list_games(&LibraryFilter { query: Some("%".into()), ..Default::default() }).unwrap().is_empty());
    }

    #[test]
    fn collections_and_tags_organize_without_changing_ownership() {
        let (_, library, now) = service();
        library.import_discovery(&[discovered(Platform::Steam, "1", "Aurora Drift", None)], now).unwrap();
        let game_id = library.list_games(&LibraryFilter::default()).unwrap()[0].id.clone();
        let collection = library.create_collection("Friday night", Some("Co-op picks"), Some("#C5F36A"), now).unwrap();
        library.set_collection_games(&collection.id, std::slice::from_ref(&game_id), now).unwrap();
        let tag = library.tag_game(&game_id, "Roguelike", None, now).unwrap();
        let detail = library.get_game(&game_id).unwrap();
        assert_eq!(detail.collection_ids, vec![collection.id.clone()]);
        assert_eq!(detail.tags, vec![tag.clone()]);
        assert!(!detail.game.ownership_verified);
        let in_collection = library.list_games(&LibraryFilter { collection_id: Some(collection.id), ..Default::default() }).unwrap();
        assert_eq!(in_collection.len(), 1);
    }

    #[test]
    fn launch_profile_validation_rejects_foreign_installation() {
        let (_, library, now) = service();
        library.import_discovery(&[discovered(Platform::Steam, "1", "Aurora Drift", Some("/games/a"))], now).unwrap();
        let game_id = library.list_games(&LibraryFilter::default()).unwrap()[0].id.clone();
        let err = library
            .save_launch_profile(&game_id, Some("not-an-installation"), "Bad", LaunchMethod::DirectExecutable, &[], true, now)
            .unwrap_err();
        assert!(matches!(err, NexoraError::Validation(_)));
        let profile = library
            .save_launch_profile(&game_id, None, "Windowed", LaunchMethod::PlatformUri, &["-windowed".into()], true, now)
            .unwrap();
        assert!(profile.is_default);
    }

    #[test]
    fn manual_game_never_gets_verified_ownership() {
        let (_, library, now) = service();
        let id = library
            .add_manual_game(
                ManualGameInput {
                    title: "My Local Build".into(),
                    install_path: "/tmp/build".into(),
                    executable_path: Some("/tmp/build/game".into()),
                    launch_uri: None,
                    developer: None,
                    publisher: None,
                    genres: vec![],
                },
                now,
            )
            .unwrap();
        let game = library.get_game(&id).unwrap();
        assert_eq!(game.game.platforms[0].platform, Platform::Manual);
        assert!(!game.game.ownership_verified);
        assert!(game.game.installed);
    }
}
