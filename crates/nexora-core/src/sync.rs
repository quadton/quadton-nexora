use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::auth::CloudContext;
use crate::backlog::apply_remote_backlog;
use crate::db::Database;
use crate::error::{NexoraError, Result};
use crate::models::{normalize_title, parse_dt, rfc3339, Platform};
use crate::sync::private::{apply_remote_collection, apply_remote_favorite, apply_remote_library_game, apply_remote_profile};

pub(crate) const MAX_QUEUE_BATCH: usize = 100;
const MAX_PUSH_ROUNDS: usize = 4;
const MAX_PULL_PAGES: usize = 20;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    pub pending: i64,
    pub failed: i64,
    pub last_pull_cursor: i64,
    pub last_sync_at: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PushReport {
    pub applied: usize,
    pub conflicts_resolved_locally: usize,
    pub conflicts_accepted_remote: usize,
    /// Items the server permanently refused because they violate the sync contract.
    pub rejected: usize,
    pub remaining: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PullReport {
    pub applied: usize,
    pub cursor: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct QueueRow {
    id: i64,
    entity_type: String,
    entity_id: String,
    operation: String,
    payload: Value,
    base_version: i64,
    attempts: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PushItem {
    entity_type: String,
    entity_id: String,
    operation: String,
    base_version: i64,
    payload: Value,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PushResult {
    entity_type: String,
    entity_id: String,
    status: String,
    #[serde(default)]
    version: Option<i64>,
    #[serde(default)]
    record: Option<Value>,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PullRecord {
    seq: i64,
    entity_type: String,
    entity_id: String,
    version: i64,
    #[serde(default)]
    deleted: bool,
    payload: Value,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PullResponse {
    records: Vec<PullRecord>,
    next_cursor: i64,
    #[serde(default)]
    has_more: bool,
}

/// The sync engine only talks to the cloud through `CloudContext`, which owns HTTPS and tokens.
pub struct SyncEngine {
    db: Database,
    cloud: Arc<CloudContext>,
}

impl SyncEngine {
    pub fn new(db: Database, cloud: Arc<CloudContext>) -> Self {
        Self { db, cloud }
    }

    pub fn status(&self) -> Result<SyncStatus> {
        let conn = self.db.lock()?;
        let pending: i64 = conn.query_row("SELECT COUNT(*) FROM sync_queue", [], |r| r.get(0))?;
        let failed: i64 = conn.query_row("SELECT COUNT(*) FROM sync_queue WHERE attempts > 0", [], |r| r.get(0))?;
        Ok(SyncStatus {
            pending,
            failed,
            last_pull_cursor: state_value(&conn, "pull_cursor")?.and_then(|v| v.parse().ok()).unwrap_or(0),
            last_sync_at: state_value(&conn, "last_sync_at")?,
            last_error: state_value(&conn, "last_error")?,
        })
    }

    /// Pushes pending mutations in bounded batches. Conflicts are resolved with a deterministic
    /// last-writer-wins rule by `payload.updatedAt`; a client newer than the server retries against
    /// the server's version, otherwise the server record is applied locally. Equal timestamps let
    /// the server win. Failed items stay queued with exponential backoff.
    pub fn push(&self, now: DateTime<Utc>) -> Result<PushReport> {
        let headers = self.cloud.authorized_headers()?;
        let url = format!("{}/api/v1/sync/push", self.cloud.base_url());
        let mut report = PushReport { applied: 0, conflicts_resolved_locally: 0, conflicts_accepted_remote: 0, rejected: 0, remaining: 0 };

        for _round in 0..MAX_PUSH_ROUNDS {
            let rows = {
                let conn = self.db.lock()?;
                load_due_queue(&conn, now, MAX_QUEUE_BATCH)?
            };
            if rows.is_empty() {
                break;
            }
            let items: Vec<PushItem> = rows
                .iter()
                .map(|r| PushItem {
                    entity_type: r.entity_type.clone(),
                    entity_id: r.entity_id.clone(),
                    operation: r.operation.clone(),
                    base_version: r.base_version,
                    payload: r.payload.clone(),
                })
                .collect();
            let response = match self.cloud_post(&url, &headers, &json!({ "items": items })) {
                Ok(response) => response,
                Err(error) => {
                    self.record_queue_failure(&rows, &error.to_string(), now)?;
                    return Err(error);
                }
            };
            let results: Vec<PushResult> = serde_json::from_value(
                response.get("results").cloned().unwrap_or(Value::Null),
            )
            .map_err(|e| NexoraError::Sync(format!("unexpected push response: {e}")))?;
            let mut changed = false;
            for row in &rows {
                let Some(result) = results
                    .iter()
                    .find(|r| r.entity_type == row.entity_type && r.entity_id == row.entity_id)
                else {
                    self.mark_item_retry(row.id, &row.entity_type, &row.entity_id, "server omitted this item from the results", row.attempts, now)?;
                    continue;
                };
                match result.status.as_str() {
                    "applied" => {
                        self.finish_item(row, result.version.unwrap_or(row.base_version + 1))?;
                        report.applied += 1;
                        changed = true;
                    }
                    "conflict" => {
                        changed = true;
                        let server = result
                            .record
                            .clone()
                            .ok_or_else(|| NexoraError::Sync("conflict response is missing the server record".into()))?;
                        let server_version = server.get("version").and_then(Value::as_i64).unwrap_or(0);
                        let server_payload = server.get("payload").cloned().unwrap_or(Value::Null);
                        let client_time = row.payload.get("updatedAt").and_then(Value::as_str).unwrap_or_default();
                        let server_time = server_payload.get("updatedAt").and_then(Value::as_str).unwrap_or_default();
                        let client_newer = !client_time.is_empty()
                            && parse_dt(client_time) > parse_dt(server_time)
                            && server_time != "";
                        let conn = self.db.lock()?;
                        if client_newer {
                            // Rebase our newer local mutation on the server version and retry next round.
                            conn.execute(
                                "UPDATE sync_queue SET base_version = ?1, next_attempt_at = NULL, last_error = NULL WHERE id = ?2",
                                params![server_version, row.id],
                            )?;
                            report.conflicts_resolved_locally += 1;
                        } else {
                            apply_remote_payload(
                                &conn,
                                &row.entity_type,
                                &row.entity_id,
                                server.get("deleted").and_then(Value::as_bool).unwrap_or(false) || server_payload.get("deleted").and_then(Value::as_bool).unwrap_or(false),
                                &server_payload,
                            )?;
                            conn.execute("DELETE FROM sync_queue WHERE id = ?1", [row.id])?;
                            set_state(&conn, &version_key(&row.entity_type, &row.entity_id), &server_version.to_string())?;
                            report.conflicts_accepted_remote += 1;
                        }
                    }
                    "rejected" => {
                        // The payload violates the versioned sync contract. Retrying it forever
                        // would block the queue; drop it and leave a durable diagnostic instead.
                        let error = result.error.clone().unwrap_or_else(|| "server rejected the record".into());
                        let conn = self.db.lock()?;
                        conn.execute("DELETE FROM sync_queue WHERE id = ?1", [row.id])?;
                        set_state(&conn, "last_error", &format!("{} / {} rejected: {}", row.entity_type, row.entity_id, error))?;
                        report.rejected += 1;
                        changed = true;
                    }
                    other => {
                        let error = result.error.clone().unwrap_or_else(|| format!("server returned status {other}"));
                        self.mark_item_retry(row.id, &row.entity_type, &row.entity_id, &error, row.attempts, now)?;
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        {
            let conn = self.db.lock()?;
            report.remaining = conn.query_row("SELECT COUNT(*) FROM sync_queue", [], |r| r.get(0))?;
            set_state(&conn, "last_sync_at", &rfc3339(now))?;
            set_state(&conn, "last_error", "")?;
        }
        Ok(report)
    }

    pub fn pull(&self, now: DateTime<Utc>) -> Result<PullReport> {
        let url = format!("{}/api/v1/sync/pull", self.cloud.base_url());
        let mut cursor = self.status()?.last_pull_cursor;
        let mut applied = 0usize;
        for _ in 0..MAX_PULL_PAGES {
            let headers = self.cloud.authorized_headers()?;
            let response = self.cloud_get(&format!("{url}?after={cursor}&limit=200"), &headers)?;
            let page: PullResponse = serde_json::from_value(response)
                .map_err(|e| NexoraError::Sync(format!("unexpected pull response: {e}")))?;
            if page.records.is_empty() {
                cursor = cursor.max(page.next_cursor);
                break;
            }
            let conn = self.db.lock()?;
            for record in &page.records {
                if record.seq > cursor {
                    cursor = record.seq;
                }
                apply_remote_payload(&conn, &record.entity_type, &record.entity_id, record.deleted, &record.payload)?;
                // Store the server version so the next local edit can use optimistic concurrency.
                set_state(&conn, &version_key(&record.entity_type, &record.entity_id), &record.version.to_string())?;
                applied += 1;
            }
            set_state(&conn, "pull_cursor", &cursor.to_string())?;
            set_state(&conn, "last_sync_at", &rfc3339(now))?;
            set_state(&conn, "last_error", "")?;
            if !page.has_more {
                break;
            }
        }
        Ok(PullReport { applied, cursor })
    }

    fn mark_item_retry(&self, id: i64, entity_type: &str, entity_id: &str, error: &str, attempts: i64, now: DateTime<Utc>) -> Result<()> {
        let conn = self.db.lock()?;
        let next = now + retry_delay(attempts + 1);
        conn.execute(
            "UPDATE sync_queue SET attempts = attempts + 1, next_attempt_at = ?1, last_error = ?2 WHERE id = ?3",
            params![rfc3339(next), error.chars().take(500).collect::<String>(), id],
        )?;
        set_state(&conn, "last_error", &format!("{entity_type}/{entity_id}: {error}"))?;
        Ok(())
    }

    fn record_queue_failure(&self, rows: &[QueueRow], error: &str, now: DateTime<Utc>) -> Result<()> {
        for row in rows {
            self.mark_item_retry(row.id, &row.entity_type, &row.entity_id, error, row.attempts, now)?;
        }
        Ok(())
    }

    fn finish_item(&self, row: &QueueRow, version: i64) -> Result<()> {
        let conn = self.db.lock()?;
        conn.execute("DELETE FROM sync_queue WHERE id = ?1", [row.id])?;
        set_state(&conn, &version_key(&row.entity_type, &row.entity_id), &version.to_string())?;
        Ok(())
    }

    fn cloud_post(&self, url: &str, headers: &std::collections::BTreeMap<String, String>, body: &Value) -> Result<Value> {
        // CloudContext's HTTP client is private; use the token store and a fresh request via a dedicated method.
        self.cloud.post(url, headers, body)
    }

    fn cloud_get(&self, url: &str, headers: &std::collections::BTreeMap<String, String>) -> Result<Value> {
        self.cloud.get(url, headers)
    }
}

fn load_due_queue(conn: &Connection, now: DateTime<Utc>, limit: usize) -> Result<Vec<QueueRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, entity_type, entity_id, operation, payload, base_version, attempts
         FROM sync_queue WHERE next_attempt_at IS NULL OR next_attempt_at <= ?1 ORDER BY id LIMIT ?2",
    )?;
    let rows = stmt
        .query_map(params![rfc3339(now), limit as i64], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, i64>(6)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut items = Vec::with_capacity(rows.len());
    for (id, entity_type, entity_id, operation, payload, base_version, attempts) in rows {
        items.push(QueueRow {
            id,
            entity_type,
            entity_id,
            operation,
            payload: serde_json::from_str(&payload)?,
            base_version,
            attempts,
        });
    }
    Ok(items)
}

fn retry_delay(attempts: i64) -> Duration {
    let exponent = attempts.clamp(1, 8) as u32;
    let seconds = (30i64 * 2i64.pow(exponent - 1)).min(3600);
    Duration::seconds(seconds)
}

fn version_key(entity_type: &str, entity_id: &str) -> String {
    format!("version:{entity_type}:{entity_id}")
}

pub(crate) fn state_value(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn.query_row("SELECT value FROM sync_state WHERE key = ?1", [key], |row| row.get(0)).optional()?)
}

pub(crate) fn set_state(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

/// Queues the newest local state for one entity. A second change before sync replaces the payload
/// and keeps the entity's base version, so the queue never contains stale duplicate mutations.
pub(crate) fn enqueue_upsert_tx(conn: &Connection, entity_type: &str, entity_id: &str, payload: &Value, now: DateTime<Utc>) -> Result<()> {
    let base_version: i64 = state_value(conn, &version_key(entity_type, entity_id))?
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    conn.execute(
        "INSERT INTO sync_queue (entity_type, entity_id, operation, payload, base_version, attempts, next_attempt_at, last_error, created_at)
         VALUES (?1, ?2, 'upsert', ?3, ?4, 0, NULL, NULL, ?5)
         ON CONFLICT(entity_type, entity_id) DO UPDATE SET
           operation = 'upsert', payload = excluded.payload, attempts = 0, next_attempt_at = NULL, last_error = NULL",
        params![entity_type, entity_id, serde_json::to_string(payload)?, base_version, rfc3339(now)],
    )?;
    Ok(())
}

pub(crate) fn enqueue_library_game_tx(conn: &Connection, game_id: &str, now: DateTime<Utc>) -> Result<()> {
    if let Some(payload) = build_library_game_payload(conn, game_id)? {
        enqueue_upsert_tx(conn, "library_game", game_id, &payload, now)?;
    }
    Ok(())
}

pub(crate) fn enqueue_backlog_tx(conn: &Connection, game_id: &str, now: DateTime<Utc>) -> Result<()> {
    if let Some(payload) = build_backlog_payload(conn, game_id)? {
        enqueue_upsert_tx(conn, "backlog", game_id, &payload, now)?;
    }
    Ok(())
}

pub(crate) fn enqueue_collection_tx(conn: &Connection, collection_id: &str, now: DateTime<Utc>) -> Result<()> {
    if let Some(payload) = build_collection_payload(conn, collection_id)? {
        enqueue_upsert_tx(conn, "collection", collection_id, &payload, now)?;
    }
    Ok(())
}

pub(crate) fn favorite_payload(game_id: &str, favorited: bool, now: DateTime<Utc>) -> Value {
    json!({ "gameId": game_id, "favorited": favorited, "updatedAt": rfc3339(now) })
}

pub(crate) fn build_backlog_payload(conn: &Connection, game_id: &str) -> Result<Option<Value>> {
    let row = conn
        .query_row(
            "SELECT status, progress_percent, notes, started_at, completed_at, updated_at FROM backlog_entries WHERE game_id = ?1",
            [game_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?, row.get::<_, Option<String>>(4)?, row.get::<_, String>(5)?,
                ))
            },
        )
        .optional()?;
    Ok(row.map(|(status, progress, notes, started, completed, updated)| {
        json!({
            "gameId": game_id, "status": status, "progressPercent": progress, "notes": notes,
            "startedAt": started, "completedAt": completed, "updatedAt": updated, "deleted": false
        })
    }))
}

pub(crate) fn build_collection_payload(conn: &Connection, collection_id: &str) -> Result<Option<Value>> {
    let row = conn
        .query_row(
            "SELECT name, description, color, created_at, updated_at FROM collections WHERE id = ?1",
            [collection_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?, row.get::<_, Option<String>>(2)?, row.get::<_, String>(3)?, row.get::<_, String>(4)?)),
        )
        .optional()?;
    let Some((name, description, color, created_at, updated_at)) = row else {
        return Ok(None);
    };
    let mut stmt = conn.prepare("SELECT game_id FROM collection_items WHERE collection_id = ?1 ORDER BY added_at")?;
    let game_ids = stmt.query_map([collection_id], |row| row.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Some(json!({
        "id": collection_id, "name": name, "description": description, "color": color,
        "gameIds": game_ids, "createdAt": created_at, "updatedAt": updated_at, "deleted": false
    })))
}

/// Device-independent library record. Installations, executable paths, launch profiles, and local
/// playtime are deliberately absent and must never be synchronized between devices.
pub(crate) fn build_library_game_payload(conn: &Connection, game_id: &str) -> Result<Option<Value>> {
    let row = conn
        .query_row(
            "SELECT canonical_title, description, developer, publisher, release_date, genres, cover_url, hero_url, accent_color, updated_at
             FROM games WHERE id = ?1",
            [game_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?, row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?, row.get::<_, Option<String>>(4)?, row.get::<_, String>(5)?,
                    row.get::<_, Option<String>>(6)?, row.get::<_, Option<String>>(7)?, row.get::<_, Option<String>>(8)?,
                    row.get::<_, String>(9)?,
                ))
            },
        )
        .optional()?;
    let Some((title, description, developer, publisher, release_date, genres, cover_url, hero_url, accent_color, updated_at)) = row else {
        return Ok(None);
    };
    let mut identity_stmt = conn.prepare(
        "SELECT gi.id, gi.platform, gi.platform_game_id, gi.title,
                EXISTS(SELECT 1 FROM ownerships o WHERE o.game_identity_id = gi.id),
                (SELECT o.verification_method FROM ownerships o WHERE o.game_identity_id = gi.id ORDER BY o.verified_at DESC LIMIT 1)
         FROM game_identities gi WHERE gi.game_id = ?1 ORDER BY gi.platform",
    )?;
    let identities = identity_stmt
        .query_map([game_id], |row| {
            Ok(json!({
                "id": row.get::<_, String>(0)?, "platform": row.get::<_, String>(1)?,
                "platformGameId": row.get::<_, String>(2)?, "title": row.get::<_, String>(3)?,
                "ownershipVerified": row.get::<_, i64>(4)? != 0,
                "verificationMethod": row.get::<_, Option<String>>(5)?,
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    // The existing cloud contract lists these platforms only. Local-install-only stores stay
    // device-local, so their identities are left out of the outbound record instead of causing
    // the server to reject the whole game record.
    let identities = identities
        .into_iter()
        .filter(|identity| {
            matches!(
                identity.get("platform").and_then(Value::as_str),
                Some("steam" | "epic" | "gog" | "xbox" | "ubisoft" | "ea" | "battlenet" | "manual")
            )
        })
        .collect::<Vec<_>>();
    Ok(Some(json!({
        "game": {
            "id": game_id, "canonicalTitle": title, "description": description, "developer": developer,
            "publisher": publisher, "releaseDate": release_date,
            "genres": serde_json::from_str::<Vec<String>>(&genres).unwrap_or_default(),
            "coverUrl": cover_url, "heroUrl": hero_url, "accentColor": accent_color
        },
        "identities": identities,
        "updatedAt": updated_at,
        "deleted": false
    })))
}

fn apply_remote_payload(conn: &Connection, entity_type: &str, entity_id: &str, deleted: bool, payload: &Value) -> Result<()> {
    match entity_type {
        "library_game" => {
            if !deleted {
                apply_remote_library_game(conn, payload)?;
            }
        }
        "backlog" => apply_remote_backlog(conn, payload)?,
        "favorite" => apply_remote_favorite(conn, entity_id, payload)?,
        "collection" => apply_remote_collection(conn, entity_id, payload)?,
        "profile_settings" => apply_remote_profile(conn, payload)?,
        other => tracing::warn!(entity_type = other, "ignoring unknown sync entity type"),
    }
    Ok(())
}

mod private {
    use super::*;

    pub(super) fn apply_remote_favorite(conn: &Connection, entity_id: &str, payload: &Value) -> Result<()> {
        let game_id = payload.get("gameId").and_then(Value::as_str).unwrap_or(entity_id);
        let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM games WHERE id = ?1)", [game_id], |row| row.get(0))?;
        if !exists {
            return Ok(());
        }
        let favorited = payload.get("favorited").and_then(Value::as_bool).unwrap_or(false);
        if favorited {
            let at = payload.get("updatedAt").and_then(Value::as_str).unwrap_or_default();
            conn.execute("INSERT OR REPLACE INTO favorites (game_id, added_at) VALUES (?1, ?2)", params![game_id, at])?;
        } else {
            conn.execute("DELETE FROM favorites WHERE game_id = ?1", [game_id])?;
        }
        Ok(())
    }

    pub(super) fn apply_remote_collection(conn: &Connection, entity_id: &str, payload: &Value) -> Result<()> {
        let deleted = payload.get("deleted").and_then(Value::as_bool).unwrap_or(false);
        if deleted {
            conn.execute("DELETE FROM collections WHERE id = ?1", [entity_id])?;
            return Ok(());
        }
        let Some(name) = payload.get("name").and_then(Value::as_str) else {
            return Err(NexoraError::Validation("collection record is missing name".into()));
        };
        let description = payload.get("description").and_then(Value::as_str);
        let color = payload.get("color").and_then(Value::as_str);
        let created_at = payload.get("createdAt").and_then(Value::as_str).unwrap_or_default();
        let updated_at = payload.get("updatedAt").and_then(Value::as_str).unwrap_or_default();
        conn.execute(
            "INSERT INTO collections (id, name, description, color, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, description = excluded.description,
               color = excluded.color, updated_at = excluded.updated_at",
            params![entity_id, name, description, color, created_at, updated_at],
        )?;
        conn.execute("DELETE FROM collection_items WHERE collection_id = ?1", [entity_id])?;
        if let Some(game_ids) = payload.get("gameIds").and_then(Value::as_array) {
            for game_id in game_ids.iter().filter_map(Value::as_str) {
                let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM games WHERE id = ?1)", [game_id], |row| row.get(0))?;
                if exists {
                    conn.execute(
                        "INSERT OR IGNORE INTO collection_items (collection_id, game_id, added_at) VALUES (?1, ?2, ?3)",
                        params![entity_id, game_id, updated_at],
                    )?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn apply_remote_library_game(conn: &Connection, payload: &Value) -> Result<()> {
        let Some(game) = payload.get("game") else {
            return Err(NexoraError::Validation("library_game record is missing game".into()));
        };
        let game_id = game.get("id").and_then(Value::as_str).ok_or_else(|| NexoraError::Validation("library game is missing id".into()))?;
        let title = game.get("canonicalTitle").and_then(Value::as_str).unwrap_or("Untitled");
        let updated_at = payload.get("updatedAt").and_then(Value::as_str).unwrap_or_default();
        let existing_updated: Option<String> = conn
            .query_row("SELECT updated_at FROM games WHERE id = ?1", [game_id], |row| row.get(0))
            .optional()?;
        let should_write = existing_updated.as_deref().map(|old| parse_dt(updated_at) >= parse_dt(old)).unwrap_or(true);
        if should_write {
            let genres = game.get("genres").cloned().unwrap_or_else(|| json!([]));
            let genres_json = serde_json::to_string(&genres)?;
            conn.execute(
                "INSERT INTO games (id, canonical_title, sort_title, description, developer, publisher, release_date, genres, cover_url, hero_url, accent_color, metadata_source, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'cloud_sync', ?12, ?12)
                 ON CONFLICT(id) DO UPDATE SET
                   canonical_title = excluded.canonical_title, sort_title = excluded.sort_title,
                   description = COALESCE(excluded.description, games.description),
                   developer = COALESCE(excluded.developer, games.developer),
                   publisher = COALESCE(excluded.publisher, games.publisher),
                   release_date = COALESCE(excluded.release_date, games.release_date),
                   genres = CASE WHEN excluded.genres != '[]' THEN excluded.genres ELSE games.genres END,
                   cover_url = COALESCE(excluded.cover_url, games.cover_url),
                   hero_url = COALESCE(excluded.hero_url, games.hero_url),
                   accent_color = COALESCE(excluded.accent_color, games.accent_color),
                   updated_at = excluded.updated_at",
                params![
                    game_id, title, normalize_title(title),
                    game.get("description").and_then(Value::as_str),
                    game.get("developer").and_then(Value::as_str),
                    game.get("publisher").and_then(Value::as_str),
                    game.get("releaseDate").and_then(Value::as_str),
                    genres_json,
                    game.get("coverUrl").and_then(Value::as_str),
                    game.get("heroUrl").and_then(Value::as_str),
                    game.get("accentColor").and_then(Value::as_str),
                    updated_at
                ],
            )?;
        }
        if let Some(identities) = payload.get("identities").and_then(Value::as_array) {
            for identity in identities {
                let Some(platform_raw) = identity.get("platform").and_then(Value::as_str) else { continue };
                let Ok(platform) = platform_raw.parse::<Platform>() else { continue };
                let Some(external_id) = identity.get("platformGameId").and_then(Value::as_str) else { continue };
                let identity_title = identity.get("title").and_then(Value::as_str).unwrap_or(title);
                // Never steal an identity that already belongs to another canonical game.
                let owner: Option<(String, String)> = conn
                    .query_row(
                        "SELECT id, game_id FROM game_identities WHERE platform = ?1 AND platform_game_id = ?2",
                        params![platform.as_str(), external_id],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .optional()?;
                let identity_id = match owner {
                    Some((identity_id, owner_game_id)) if owner_game_id == game_id => identity_id,
                    Some(_) => continue,
                    None => {
                        let id = uuid::Uuid::new_v4().to_string();
                        conn.execute(
                            "INSERT INTO game_identities (id, game_id, platform, platform_game_id, title, created_at, updated_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                            params![id, game_id, platform.as_str(), external_id, identity_title, updated_at],
                        )?;
                        id
                    }
                };
                if identity.get("ownershipVerified").and_then(Value::as_bool).unwrap_or(false) {
                    let method = identity.get("verificationMethod").and_then(Value::as_str).unwrap_or("cloud_sync");
                    let account_id = format!("cloud:{}", platform.as_str());
                    conn.execute(
                        "INSERT OR IGNORE INTO platform_accounts (id, platform, external_account_id, display_name, connection_state, created_at, updated_at)
                         VALUES (?1, ?2, NULL, 'Synced account', 'local_only', ?3, ?3)",
                        params![account_id, platform.as_str(), updated_at],
                    )?;
                    conn.execute(
                        "INSERT OR IGNORE INTO ownerships (id, account_id, game_identity_id, verification_method, verified_at, last_synced_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                        params![uuid::Uuid::new_v4().to_string(), account_id, identity_id, method, updated_at],
                    )?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn apply_remote_profile(conn: &Connection, payload: &Value) -> Result<()> {
        let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM profile_settings WHERE id = 1)", [], |row| row.get(0))?;
        let updated_at = payload.get("updatedAt").and_then(Value::as_str).unwrap_or_default();
        if !exists {
            conn.execute(
                "INSERT INTO profile_settings (id, display_name, bio, avatar_color, profile_visibility, share_playtime, share_achievements, share_activity, share_collections, updated_at)
                 VALUES (1, 'Player', '', '#60466F', 'friends', 0, 0, 0, 0, ?1)",
                [updated_at],
            )?;
        }
        conn.execute(
            "UPDATE profile_settings SET
               display_name = COALESCE(?1, display_name), bio = COALESCE(?2, bio), avatar_color = COALESCE(?3, avatar_color),
               profile_visibility = COALESCE(?4, profile_visibility),
               share_playtime = COALESCE(?5, share_playtime), share_achievements = COALESCE(?6, share_achievements),
               share_activity = COALESCE(?7, share_activity), share_collections = COALESCE(?8, share_collections),
               updated_at = ?9
             WHERE id = 1",
            params![
                payload.get("displayName").and_then(Value::as_str),
                payload.get("bio").and_then(Value::as_str),
                payload.get("avatarColor").and_then(Value::as_str),
                payload.get("profileVisibility").and_then(Value::as_str),
                payload.get("sharePlaytime").and_then(Value::as_bool),
                payload.get("shareAchievements").and_then(Value::as_bool),
                payload.get("shareActivity").and_then(Value::as_bool),
                payload.get("shareCollections").and_then(Value::as_bool),
                updated_at
            ],
        )?;
        apply_remote_image(conn, payload, "avatarImage", "avatar_image", "avatar_mime", crate::preferences::MAX_AVATAR_BYTES)?;
        apply_remote_image(conn, payload, "bannerImage", "banner_image", "banner_mime", crate::preferences::MAX_BANNER_BYTES)?;
        Ok(())
    }

    /// Profile images arrive as data URLs inside the profile_settings record. Invalid or
    /// oversized images are ignored with a warning so one bad record cannot block sync.
    fn apply_remote_image(
        conn: &Connection,
        payload: &Value,
        field: &str,
        bytes_column: &str,
        mime_column: &str,
        max_bytes: usize,
    ) -> Result<()> {
        let Some(value) = payload.get(field) else {
            return Ok(());
        };
        if value.is_null() {
            conn.execute(
                &format!("UPDATE profile_settings SET {bytes_column} = NULL, {mime_column} = NULL WHERE id = 1"),
                [],
            )?;
            return Ok(());
        }
        let Some(data_url) = value.as_str() else {
            tracing::warn!(field, "ignoring remote profile image that is not a string");
            return Ok(());
        };
        match crate::preferences::decode_image_data_url(data_url, max_bytes) {
            Ok((bytes, mime)) => {
                conn.execute(
                    &format!("UPDATE profile_settings SET {bytes_column} = ?1, {mime_column} = ?2 WHERE id = 1"),
                    params![bytes, mime],
                )?;
            }
            Err(error) => tracing::warn!(field, %error, "ignoring invalid remote profile image"),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::CloudContext;
    use crate::http::HttpClient;
    use crate::library::Library;
    use crate::models::DiscoveredGame;
    use crate::token_store::{AuthTokens, MemoryTokenStore, TokenStore};
    use std::collections::{BTreeMap, VecDeque};
    use std::sync::Mutex;

    struct FakeHttp {
        responses: Mutex<VecDeque<Result<Value>>>,
        calls: Mutex<Vec<(String, Value)>>,
    }

    impl FakeHttp {
        fn new(responses: Vec<Result<Value>>) -> Arc<Self> {
            Arc::new(Self { responses: Mutex::new(responses.into()), calls: Mutex::new(vec![]) })
        }
    }

    impl HttpClient for FakeHttp {
        fn get_json(&self, url: &str, _headers: &BTreeMap<String, String>) -> Result<Value> {
            self.calls.lock().unwrap().push((url.to_string(), Value::Null));
            self.responses.lock().unwrap().pop_front().unwrap_or_else(|| Err(NexoraError::Sync("no fake response".into())))
        }
        fn post_json(&self, url: &str, _headers: &BTreeMap<String, String>, body: &Value) -> Result<Value> {
            self.calls.lock().unwrap().push((url.to_string(), body.clone()));
            self.responses.lock().unwrap().pop_front().unwrap_or_else(|| Err(NexoraError::Sync("no fake response".into())))
        }
    }

    fn t(value: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(value).unwrap().with_timezone(&Utc)
    }

    fn setup(responses: Vec<Result<Value>>) -> (Database, Library, SyncEngine, Arc<FakeHttp>, String, DateTime<Utc>) {
        let db = Database::open_in_memory().unwrap();
        let library = Library::new(db.clone());
        let now = t("2026-05-01T10:00:00Z");
        library
            .import_discovery(
                &[DiscoveredGame {
                    platform: Platform::Steam,
                    platform_game_id: "99".into(),
                    title: "Cloudwalker".into(),
                    description: Some("A test game".into()),
                    developer: Some("Quadton".into()),
                    publisher: None,
                    release_date: None,
                    genres: vec!["Adventure".into()],
                    cover_url: None,
                    hero_url: None,
                    accent_color: None,
                    installation: Some(crate::models::DetectedInstallation {
                        platform: Platform::Steam,
                        install_path: "/secret/local/path".into(),
                        executable_path: Some("/secret/local/path/game.exe".into()),
                        launch_uri: Some("steam://rungameid/99".into()),
                        label: "Local".into(),
                    }),
                }],
                now,
            )
            .unwrap();
        let game_id = library.list_games(&Default::default()).unwrap()[0].id.clone();
        let store = Arc::new(MemoryTokenStore::default());
        store
            .save(&AuthTokens {
                access_token: "access".into(),
                refresh_token: "refresh".into(),
                token_type: "bearer".into(),
                expires_in: 900,
                expires_at: 4_000_000_000,
                user_id: "u1".into(),
                device_id: "d1".into(),
            })
            .unwrap();
        let http = FakeHttp::new(responses);
        let cloud = Arc::new(CloudContext::new("https://nexora.test", http.clone(), store).unwrap());
        (db.clone(), library, SyncEngine::new(db, cloud), http, game_id, now)
    }

    fn push_response(items: &[(&str, &str, &str, Option<i64>, Option<Value>)]) -> Value {
        json!({ "results": items.iter().map(|(ty, id, status, version, record)| {
            let mut v = json!({ "entityType": ty, "entityId": id, "status": status });
            if let Some(version) = version { v["version"] = json!(version); }
            if let Some(record) = record { v["record"] = record.clone(); }
            v
        }).collect::<Vec<_>>() })
    }

    #[test]
    fn library_payload_keeps_local_only_store_identities_off_the_cloud_contract() {
        let db = Database::open_in_memory().unwrap();
        let library = Library::new(db.clone());
        library
            .import_discovery(
                &[DiscoveredGame {
                    platform: Platform::Rockstar,
                    platform_game_id: "rockstar:grand-theft-auto-v".into(),
                    title: "Grand Theft Auto V".into(),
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
                t("2026-05-01T10:00:00Z"),
            )
            .unwrap();
        let game_id = library.list_games(&Default::default()).unwrap()[0].id.clone();
        let conn = db.lock().unwrap();
        let payload = build_library_game_payload(&conn, &game_id).unwrap().unwrap();
        assert_eq!(payload["game"]["canonicalTitle"], "Grand Theft Auto V");
        assert_eq!(payload["identities"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn library_payload_excludes_device_specific_installations() {
        let (db, _, _, _, game_id, _) = setup(vec![]);
        let conn = db.lock().unwrap();
        let payload = build_library_game_payload(&conn, &game_id).unwrap().unwrap();
        let text = payload.to_string();
        assert!(!text.contains("/secret/local/path"));
        assert!(!text.contains("installPath"));
        assert!(!text.contains("executablePath"));
        assert_eq!(payload["game"]["canonicalTitle"], "Cloudwalker");
        assert_eq!(payload["identities"][0]["platform"], "steam");
    }

    #[test]
    fn push_applies_library_and_clears_queue() {
        let (_db, library, engine, http, game_id, now) = setup(vec![]);
        http.responses
            .lock()
            .unwrap()
            .push_back(Ok(push_response(&[("library_game", &game_id, "applied", Some(1), None)])));
        // Import queued one library_game record.
        assert_eq!(engine.status().unwrap().pending, 1);
        let report = engine.push(now).unwrap();
        assert_eq!(report.applied, 1);
        assert_eq!(report.remaining, 0);
        {
            let calls = http.calls.lock().unwrap();
            assert_eq!(calls[0].0, "https://nexora.test/api/v1/sync/push");
            assert_eq!(calls[0].1["items"][0]["entityType"], "library_game");
        }
        // Version is remembered and the next edit starts from that base version.
        library.set_favorite(&game_id, true, now).unwrap();
        assert_eq!(engine.status().unwrap().pending, 1);
        let conn = engine.db.lock().unwrap();
        let base: i64 = conn.query_row("SELECT base_version FROM sync_queue WHERE entity_type = 'favorite'", [], |r| r.get(0)).unwrap();
        assert_eq!(base, 0);
    }

    #[test]
    fn conflict_with_newer_server_record_accepts_server_and_drops_local_mutation() {
        let (db, _, engine, http, game_id, now) = setup(vec![]);
        http.responses.lock().unwrap().push_back(Ok(push_response(&[(
            "library_game",
            &game_id,
            "conflict",
            Some(2),
            Some(json!({
                "entityType": "library_game", "entityId": game_id, "version": 2, "deleted": false,
                "payload": {"game": {"id": game_id, "canonicalTitle": "Cloudwalker", "genres": []}, "identities": [], "updatedAt": "2026-05-02T10:00:00.000Z"}
            })),
        )])));
        let report = engine.push(now).unwrap();
        assert_eq!(report.conflicts_accepted_remote, 1);
        assert_eq!(report.applied, 0);
        assert_eq!(engine.status().unwrap().pending, 0);
        let conn = db.lock().unwrap();
        let version = state_value(&conn, &version_key("library_game", &game_id)).unwrap().unwrap();
        assert_eq!(version, "2");
    }

    #[test]
    fn network_failure_keeps_queue_and_sets_backoff() {
        let (db, _, engine, _http, _game_id, now) = setup(vec![Err(NexoraError::Sync("offline".into()))]);
        let error = engine.push(now).unwrap_err();
        assert!(matches!(error, NexoraError::Sync(_)));
        let status = engine.status().unwrap();
        assert_eq!(status.pending, 1);
        assert_eq!(status.failed, 1);
        assert!(status.last_error.unwrap().contains("offline"));
        {
            let conn = db.lock().unwrap();
            let (attempts, next): (i64, Option<String>) = conn
                .query_row("SELECT attempts, next_attempt_at FROM sync_queue LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap();
            assert_eq!(attempts, 1);
            assert!(parse_dt(&next.unwrap()) > now);
        }
        // Not due yet, so a second push makes no network call and leaves one item pending.
        let report = engine.push(now + Duration::seconds(1)).unwrap();
        assert_eq!(report.remaining, 1);
        let calls = _http.calls.lock().unwrap();
        assert_eq!(calls.len(), 1, "backoff must suppress a second request");
    }

    #[test]
    fn pull_applies_library_game_then_backlog_without_creating_installations() {
        let (db, _, engine, _http, _, now) = setup(vec![
            Ok(json!({
                "records": [
                    {"seq": 1, "entityType": "library_game", "entityId": "remote-game", "version": 1, "deleted": false,
                     "payload": {"game": {"id": "remote-game", "canonicalTitle": "Starless Vale", "genres": ["RPG"]},
                                 "identities": [{"platform": "steam", "platformGameId": "500", "title": "Starless Vale", "ownershipVerified": true, "verificationMethod": "steam_web_api_get_owned_games"}],
                                 "updatedAt": "2026-05-01T09:00:00.000Z"}},
                    {"seq": 2, "entityType": "backlog", "entityId": "remote-game", "version": 1, "deleted": false,
                     "payload": {"gameId": "remote-game", "status": "want_to_play", "progressPercent": 0, "notes": null,
                                 "startedAt": null, "completedAt": null, "updatedAt": "2026-05-01T09:05:00.000Z"}},
                    {"seq": 3, "entityType": "favorite", "entityId": "remote-game", "version": 1, "deleted": false,
                     "payload": {"gameId": "remote-game", "favorited": true, "updatedAt": "2026-05-01T09:06:00.000Z"}}
                ],
                "nextCursor": 3, "hasMore": false
            })),
        ]);
        let report = engine.pull(now).unwrap();
        assert_eq!(report.applied, 3);
        assert_eq!(report.cursor, 3);
        let (installations, status, verified): (i64, String, bool) = {
            let conn = db.lock().unwrap();
            let installations = conn.query_row("SELECT COUNT(*) FROM installations WHERE game_id = 'remote-game'", [], |r| r.get(0)).unwrap();
            let status = conn.query_row("SELECT status FROM backlog_entries WHERE game_id = 'remote-game'", [], |r| r.get(0)).unwrap();
            let verified = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM ownerships o JOIN game_identities gi ON gi.id = o.game_identity_id WHERE gi.game_id = 'remote-game')",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            (installations, status, verified)
        };
        assert_eq!(installations, 0, "cloud library sync must not invent local installs");
        assert_eq!(status, "want_to_play");
        assert!(verified);
        assert_eq!(engine.status().unwrap().last_pull_cursor, 3);
    }

    #[test]
    fn pull_applies_profile_images_and_ignores_invalid_ones() {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend_from_slice(&[0u8; 32]);
        let mut webp = b"RIFF".to_vec();
        webp.extend_from_slice(&[0, 0, 0, 0]);
        webp.extend_from_slice(b"WEBP");
        webp.extend_from_slice(b"VP8 ");
        webp.extend_from_slice(&[0u8; 8]);
        let avatar_url = crate::preferences::encode_image_data_url(&png, "image/png");
        let banner_url = crate::preferences::encode_image_data_url(&webp, "image/webp");
        let (db, _library, engine, _http, _game_id, now) = setup(vec![Ok(json!({
            "records": [
                {"seq": 1, "entityType": "profile_settings", "entityId": "profile", "version": 1, "deleted": false,
                 "payload": {"displayName": "Pilot", "bio": "Hi", "avatarColor": "#60466F", "avatarImage": avatar_url, "bannerImage": null, "updatedAt": "2026-05-01T09:00:00.000Z"}},
                {"seq": 2, "entityType": "profile_settings", "entityId": "profile", "version": 2, "deleted": false,
                 "payload": {"displayName": "Pilot", "bio": "Hi", "avatarColor": "#60466F", "avatarImage": "data:image/gif;base64,AAAA", "bannerImage": banner_url, "updatedAt": "2026-05-01T09:05:00.000Z"}}
            ],
            "nextCursor": 2, "hasMore": false
        }))]);
        let report = engine.pull(now).unwrap();
        assert_eq!(report.applied, 2);
        let profile = crate::preferences::PreferencesService::new(db.clone()).profile().unwrap();
        assert_eq!(profile.display_name, "Pilot");
        assert_eq!(profile.avatar_data_url.as_deref(), Some(avatar_url.as_str()), "an invalid remote avatar is ignored, not cleared");
        assert_eq!(profile.banner_data_url.as_deref(), Some(banner_url.as_str()));
        assert_eq!(profile.avatar_color, "#60466F");
    }

    #[test]
    fn retry_backoff_is_bounded_and_increasing() {
        assert_eq!(retry_delay(1), Duration::seconds(30));
        assert_eq!(retry_delay(2), Duration::seconds(60));
        assert_eq!(retry_delay(3), Duration::seconds(120));
        assert_eq!(retry_delay(50), Duration::seconds(3600));
    }
}
