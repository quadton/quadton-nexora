use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::Database;
use crate::error::{NexoraError, Result};
use crate::models::{rfc3339, BacklogItem, BacklogOverview, BacklogStats, BacklogStatus};
use crate::sync;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BacklogHistoryEntry {
    pub id: String,
    pub game_id: String,
    pub from_status: Option<String>,
    pub to_status: String,
    pub changed_at: String,
}

#[derive(Clone)]
pub struct BacklogService {
    db: Database,
}

impl BacklogService {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// Sets a backlog status explicitly. Playtime never changes backlog state automatically:
    /// a game the user stopped playing is not marked completed.
    pub fn set_status(
        &self,
        game_id: &str,
        status: BacklogStatus,
        notes: Option<&str>,
        progress_percent: Option<i64>,
        now: DateTime<Utc>,
    ) -> Result<()> {
        let mut conn = self.db.lock()?;
        let tx = conn.transaction()?;
        ensure_game(&tx, game_id)?;
        let progress = progress_percent.unwrap_or(match status {
            BacklogStatus::HundredPercent => 100,
            _ => -1,
        });
        if !(0..=100).contains(&progress) && progress != -1 {
            return Err(NexoraError::Validation("progress must be between 0 and 100".into()));
        }
        let timestamp = rfc3339(now);
        let existing: Option<(String, i64, Option<String>, Option<String>, Option<String>)> = tx
            .query_row(
                "SELECT status, progress_percent, notes, started_at, completed_at FROM backlog_entries WHERE game_id = ?1",
                [game_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
            )
            .optional()?;

        let (old_status, started_at, completed_at, final_progress, final_notes) = match existing {
            Some((old, old_progress, old_notes, old_started, old_completed)) => {
                let started = if status == BacklogStatus::Playing {
                    old_started.or_else(|| Some(timestamp.clone()))
                } else {
                    old_started
                };
                let completed = match status {
                    BacklogStatus::Completed | BacklogStatus::HundredPercent => {
                        old_completed.or_else(|| Some(timestamp.clone()))
                    }
                    BacklogStatus::Abandoned => old_completed,
                    _ => None,
                };
                let progress = if progress >= 0 {
                    progress
                } else if status == BacklogStatus::HundredPercent {
                    100
                } else {
                    old_progress
                };
                let notes = notes.map(str::to_string).or(old_notes);
                (Some(old), started, completed, progress, notes)
            }
            None => {
                let started = (status == BacklogStatus::Playing).then(|| timestamp.clone());
                let completed = matches!(status, BacklogStatus::Completed | BacklogStatus::HundredPercent)
                    .then(|| timestamp.clone());
                (None, started, completed, progress.max(0), notes.map(str::to_string))
            }
        };

        if let Some(previous) = &old_status {
            tx.execute(
                "UPDATE backlog_entries SET status = ?1, progress_percent = ?2, notes = ?3,
                   started_at = ?4, completed_at = ?5, updated_at = ?6
                 WHERE game_id = ?7",
                params![status.as_str(), final_progress, final_notes, started_at, completed_at, timestamp, game_id],
            )?;
            if previous != status.as_str() {
                insert_history(&tx, game_id, Some(previous), status, &timestamp)?;
            }
        } else {
            tx.execute(
                "INSERT INTO backlog_entries (game_id, status, progress_percent, notes, started_at, completed_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![game_id, status.as_str(), final_progress, final_notes, started_at, completed_at, timestamp],
            )?;
            insert_history(&tx, game_id, None, status, &timestamp)?;
        }
        tx.execute(
            "UPDATE games SET updated_at = ?1 WHERE id = ?2 AND updated_at < ?1",
            params![timestamp, game_id],
        )?;
        sync::enqueue_backlog_tx(&tx, game_id, now)?;
        tx.commit()?;
        Ok(())
    }

    pub fn remove(&self, game_id: &str, now: DateTime<Utc>) -> Result<()> {
        let mut conn = self.db.lock()?;
        let tx = conn.transaction()?;
        let existing: Option<String> = tx
            .query_row("SELECT status FROM backlog_entries WHERE game_id = ?1", [game_id], |row| row.get(0))
            .optional()?;
        let Some(previous) = existing else {
            return Err(NexoraError::NotFound("backlog entry".into()));
        };
        let timestamp = rfc3339(now);
        tx.execute("DELETE FROM backlog_entries WHERE game_id = ?1", [game_id])?;
        tx.execute(
            "INSERT INTO backlog_history (id, game_id, from_status, to_status, changed_at) VALUES (?1, ?2, ?3, 'removed', ?4)",
            params![Uuid::new_v4().to_string(), game_id, previous, timestamp],
        )?;
        let payload = serde_json::json!({ "gameId": game_id, "deleted": true, "updatedAt": timestamp });
        sync::enqueue_upsert_tx(&tx, "backlog", game_id, &payload, now)?;
        tx.commit()?;
        Ok(())
    }

    pub fn set_progress(&self, game_id: &str, progress_percent: i64, notes: Option<&str>, now: DateTime<Utc>) -> Result<()> {
        if !(0..=100).contains(&progress_percent) {
            return Err(NexoraError::Validation("progress must be between 0 and 100".into()));
        }
        let mut conn = self.db.lock()?;
        let tx = conn.transaction()?;
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM backlog_entries WHERE game_id = ?1)",
            [game_id],
            |row| row.get(0),
        )?;
        if !exists {
            return Err(NexoraError::NotFound("backlog entry".into()));
        }
        tx.execute(
            "UPDATE backlog_entries SET progress_percent = ?1, notes = COALESCE(?2, notes), updated_at = ?3 WHERE game_id = ?4",
            params![progress_percent, notes, rfc3339(now), game_id],
        )?;
        sync::enqueue_backlog_tx(&tx, game_id, now)?;
        tx.commit()?;
        Ok(())
    }

    pub fn overview(&self) -> Result<BacklogOverview> {
        let conn = self.db.lock()?;
        let mut stmt = conn.prepare(
            "SELECT b.game_id, g.canonical_title, g.cover_url, g.accent_color, b.status, b.progress_percent,
                    b.notes, b.started_at, b.completed_at, b.updated_at,
                    COALESCE((SELECT SUM(ps.duration_seconds) FROM play_sessions ps WHERE ps.game_id = b.game_id AND ps.status = 'completed'), 0)
             FROM backlog_entries b JOIN games g ON g.id = b.game_id
             ORDER BY CASE b.status WHEN 'playing' THEN 0 WHEN 'want_to_play' THEN 1 WHEN 'paused' THEN 2
                       WHEN 'completed' THEN 3 WHEN 'hundred_percent' THEN 4 ELSE 5 END,
                      b.updated_at DESC",
        )?;
        let raw = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?, row.get::<_, String>(4)?, row.get::<_, i64>(5)?,
                    row.get::<_, Option<String>>(6)?, row.get::<_, Option<String>>(7)?,
                    row.get::<_, Option<String>>(8)?, row.get::<_, String>(9)?, row.get::<_, i64>(10)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut items = Vec::with_capacity(raw.len());
        let mut by_status: BTreeMap<String, i64> = BacklogStatus::ALL.iter().map(|s| (s.as_str().to_string(), 0)).collect();
        for (game_id, title, cover_url, accent_color, status_raw, progress, notes, started, completed, updated, playtime) in raw {
            let status: BacklogStatus = status_raw.parse()?;
            *by_status.entry(status.as_str().to_string()).or_default() += 1;
            items.push(BacklogItem {
                game_id,
                title,
                cover_url,
                accent_color,
                status,
                progress_percent: progress,
                notes,
                started_at: started,
                completed_at: completed,
                updated_at: updated,
                total_playtime_seconds: playtime,
            });
        }
        let total = items.len() as i64;
        let finished = items.iter().filter(|i| i.status.is_finished()).count() as i64;
        let active = items.iter().filter(|i| matches!(i.status, BacklogStatus::Playing | BacklogStatus::WantToPlay | BacklogStatus::Paused)).count() as i64;
        Ok(BacklogOverview { items, stats: BacklogStats { total, active, finished, by_status } })
    }

    pub fn history(&self, game_id: &str) -> Result<Vec<BacklogHistoryEntry>> {
        let conn = self.db.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, game_id, from_status, to_status, changed_at FROM backlog_history WHERE game_id = ?1 ORDER BY changed_at DESC, rowid DESC",
        )?;
        let history = stmt
            .query_map([game_id], |row| {
                Ok(BacklogHistoryEntry {
                    id: row.get(0)?,
                    game_id: row.get(1)?,
                    from_status: row.get(2)?,
                    to_status: row.get(3)?,
                    changed_at: row.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(history)
    }
}

fn ensure_game(conn: &Connection, game_id: &str) -> Result<()> {
    let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM games WHERE id = ?1)", [game_id], |row| row.get(0))?;
    if !exists {
        return Err(NexoraError::NotFound(format!("game {game_id}")));
    }
    Ok(())
}

fn insert_history(
    conn: &Connection,
    game_id: &str,
    from: Option<&str>,
    to: BacklogStatus,
    timestamp: &str,
) -> Result<()> {
    conn.execute(
        "INSERT INTO backlog_history (id, game_id, from_status, to_status, changed_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![Uuid::new_v4().to_string(), game_id, from, to.as_str(), timestamp],
    )?;
    Ok(())
}

/// Applies a remote backlog record pulled from the cloud. Used by the sync engine.
pub(crate) fn apply_remote_backlog(conn: &Connection, payload: &serde_json::Value) -> Result<()> {
    let Some(game_id) = payload.get("gameId").and_then(|v| v.as_str()) else {
        return Err(NexoraError::Validation("backlog record is missing gameId".into()));
    };
    // A remote record for a game that is not in this device's library yet is ignored:
    // the library_game record will bring the game, and the record can be applied on the next pull.
    let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM games WHERE id = ?1)", [game_id], |row| row.get(0))?;
    if !exists {
        return Ok(());
    }
    let updated_at = payload.get("updatedAt").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    if payload.get("deleted").and_then(|v| v.as_bool()).unwrap_or(false) {
        conn.execute("DELETE FROM backlog_entries WHERE game_id = ?1", [game_id])?;
        return Ok(());
    }
    let status: BacklogStatus = payload
        .get("status")
        .and_then(|v| v.as_str())
        .ok_or_else(|| NexoraError::Validation("backlog record is missing status".into()))?
        .parse()?;
    let progress = payload.get("progressPercent").and_then(|v| v.as_i64()).unwrap_or(0).clamp(0, 100);
    let notes = payload.get("notes").and_then(|v| v.as_str());
    let started_at = payload.get("startedAt").and_then(|v| v.as_str());
    let completed_at = payload.get("completedAt").and_then(|v| v.as_str());
    conn.execute(
        "INSERT INTO backlog_entries (game_id, status, progress_percent, notes, started_at, completed_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(game_id) DO UPDATE SET status = excluded.status, progress_percent = excluded.progress_percent,
           notes = excluded.notes, started_at = excluded.started_at, completed_at = excluded.completed_at,
           updated_at = excluded.updated_at",
        params![game_id, status.as_str(), progress, notes, started_at, completed_at, updated_at],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Library;
    use crate::models::{DiscoveredGame, LibraryFilter, Platform};

    fn setup() -> (Database, Library, BacklogService, String, DateTime<Utc>) {
        let db = Database::open_in_memory().unwrap();
        let library = Library::new(db.clone());
        let backlog = BacklogService::new(db.clone());
        let now = DateTime::parse_from_rfc3339("2026-02-01T10:00:00Z").unwrap().with_timezone(&Utc);
        let input = DiscoveredGame {
            platform: Platform::Steam,
            platform_game_id: "10".into(),
            title: "Cinder Court".into(),
            description: None,
            developer: None,
            publisher: None,
            release_date: None,
            genres: vec![],
            cover_url: None,
            hero_url: None,
            accent_color: None,
            installation: None,
        };
        library.import_discovery(&[input], now).unwrap();
        let id = library.list_games(&LibraryFilter::default()).unwrap()[0].id.clone();
        (db, library, backlog, id, now)
    }

    #[test]
    fn status_transitions_track_start_and_completion_dates() {
        let (_, _, backlog, id, now) = setup();
        backlog.set_status(&id, BacklogStatus::WantToPlay, None, None, now).unwrap();
        let later = now + chrono::Duration::days(1);
        backlog.set_status(&id, BacklogStatus::Playing, None, None, later).unwrap();
        let item = backlog.overview().unwrap().items.remove(0);
        assert_eq!(item.status, BacklogStatus::Playing);
        assert_eq!(item.started_at.as_deref(), Some("2026-02-02T10:00:00.000Z"));
        assert!(item.completed_at.is_none());

        let done = later + chrono::Duration::days(3);
        backlog.set_status(&id, BacklogStatus::Completed, None, None, done).unwrap();
        let item = backlog.overview().unwrap().items.remove(0);
        assert_eq!(item.completed_at.as_deref(), Some("2026-02-05T10:00:00.000Z"));
        assert_eq!(item.progress_percent, 0, "completed is not the same as 100 percent");
        assert_eq!(backlog.history(&id).unwrap().len(), 3);
    }

    #[test]
    fn hundred_percent_sets_progress_and_moving_back_clears_completion() {
        let (_, _, backlog, id, now) = setup();
        backlog.set_status(&id, BacklogStatus::Playing, None, Some(40), now).unwrap();
        let later = now + chrono::Duration::hours(5);
        backlog.set_status(&id, BacklogStatus::HundredPercent, None, None, later).unwrap();
        let item = backlog.overview().unwrap().items.remove(0);
        assert_eq!(item.progress_percent, 100);
        assert!(item.completed_at.is_some());
        let again = later + chrono::Duration::hours(1);
        backlog.set_status(&id, BacklogStatus::Paused, None, None, again).unwrap();
        let item = backlog.overview().unwrap().items.remove(0);
        assert!(item.completed_at.is_none());
        assert_eq!(item.progress_percent, 100);
    }

    #[test]
    fn progress_update_requires_an_entry_and_valid_range() {
        let (_, _, backlog, id, now) = setup();
        assert!(backlog.set_progress(&id, 50, None, now).is_err());
        backlog.set_status(&id, BacklogStatus::Playing, Some("Take my time"), None, now).unwrap();
        backlog.set_progress(&id, 150, None, now).unwrap_err();
        backlog.set_progress(&id, 70, Some("Act three"), now).unwrap();
        let overview = backlog.overview().unwrap();
        assert_eq!(overview.items[0].progress_percent, 70);
        assert_eq!(overview.items[0].notes.as_deref(), Some("Act three"));
        assert_eq!(overview.stats.active, 1);
        assert_eq!(overview.stats.finished, 0);
    }

    #[test]
    fn remove_is_recorded_in_history() {
        let (_, _, backlog, id, now) = setup();
        backlog.set_status(&id, BacklogStatus::Abandoned, None, None, now).unwrap();
        let ab = backlog.overview().unwrap().items.remove(0);
        assert_eq!(ab.status, BacklogStatus::Abandoned);
        assert!(ab.completed_at.is_none(), "abandoned is not a completion");
        backlog.remove(&id, now).unwrap();
        assert!(backlog.overview().unwrap().items.is_empty());
        assert_eq!(backlog.history(&id).unwrap()[0].to_status, "removed");
        assert!(backlog.remove(&id, now).is_err());
    }
}
