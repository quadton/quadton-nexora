use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::{NexoraError, Result};
use crate::models::{
    parse_dt, rfc3339, DailyPlaytime, PlaySession, PlaytimeReport, PlaytimeSummary, TopGamePlaytime,
};

/// Records detected play sessions and aggregates them. Times are "detected playtime" from a
/// process watcher: the start is when the process was first observed, so short startup delays
/// and the graceful shutdown window can be included.
#[derive(Clone)]
pub struct PlaytimeService {
    db: Database,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlaySessionEvent {
    pub kind: String,
    pub game_id: String,
    pub session_id: String,
    pub duration_seconds: Option<i64>,
}

impl PlaytimeService {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// Starts a session unless this game already has an active one. Multiple processes for the
    /// same game therefore never create simultaneous sessions.
    pub fn start_session(
        &self,
        game_id: &str,
        installation_id: Option<&str>,
        started_at: DateTime<Utc>,
        source: &str,
    ) -> Result<Option<String>> {
        let conn = self.db.lock()?;
        start_session_conn(&conn, game_id, installation_id, started_at, source)
    }

    pub fn finish_session(&self, session_id: &str, ended_at: DateTime<Utc>) -> Result<Option<i64>> {
        let conn = self.db.lock()?;
        finish_session_conn(&conn, session_id, ended_at)
    }

    /// Ends an active session for a game if one exists.
    pub fn finish_active_for_game(&self, game_id: &str, ended_at: DateTime<Utc>) -> Result<Option<i64>> {
        let conn = self.db.lock()?;
        let session_id: Option<String> = conn
            .query_row("SELECT id FROM play_sessions WHERE game_id = ?1 AND status = 'active'", [game_id], |row| row.get(0))
            .optional()?;
        match session_id {
            Some(id) => finish_session_conn(&conn, &id, ended_at),
            None => Ok(None),
        }
    }

    /// Called once at startup. A session left active by a crash has an unknown end time, so it is
    /// preserved as `interrupted` with zero credited seconds instead of guessing duration.
    pub fn recover_interrupted_sessions(&self, now: DateTime<Utc>) -> Result<usize> {
        let conn = self.db.lock()?;
        let changed = conn.execute(
            "UPDATE play_sessions SET status = 'interrupted', ended_at = ?1, duration_seconds = 0 WHERE status = 'active'",
            [rfc3339(now)],
        )?;
        Ok(changed)
    }

    pub fn active_game_ids(&self) -> Result<Vec<(String, String, String)>> {
        let conn = self.db.lock()?;
        let mut stmt = conn.prepare("SELECT id, game_id, started_at FROM play_sessions WHERE status = 'active'")?;
        let active = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(active)
    }

    pub fn report(&self, now: DateTime<Utc>) -> Result<PlaytimeReport> {
        let conn = self.db.lock()?;
        let total: i64 = conn.query_row(
            "SELECT COALESCE(SUM(duration_seconds), 0) FROM play_sessions WHERE status = 'completed'",
            [],
            |r| r.get(0),
        )?;
        let tracked_sessions: i64 = conn.query_row(
            "SELECT COUNT(*) FROM play_sessions WHERE status = 'completed'",
            [],
            |r| r.get(0),
        )?;
        let longest_session_seconds: i64 = conn.query_row(
            "SELECT COALESCE(MAX(duration_seconds), 0) FROM play_sessions WHERE status = 'completed'",
            [],
            |r| r.get(0),
        )?;
        let average_session_seconds = if tracked_sessions > 0 { total / tracked_sessions } else { 0 };

        let today = now.date_naive();
        let today_seconds = seconds_since(&conn, today)?;
        let week_start = today - Duration::days(today.weekday().num_days_from_monday() as i64);
        let month_start = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);
        let week_seconds = seconds_since(&conn, week_start)?;
        let month_seconds = seconds_since(&conn, month_start)?;

        let daily_from = today - Duration::days(29);
        let mut daily_map: BTreeMap<String, i64> = BTreeMap::new();
        {
            let mut stmt = conn.prepare("SELECT day, seconds FROM playtime_daily WHERE day >= ?1 AND day <= ?2")?;
            let rows = stmt.query_map([daily_from.to_string(), today.to_string()], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })?;
            for row in rows {
                let (day, seconds) = row?;
                daily_map.insert(day, seconds);
            }
        }
        let mut daily = Vec::with_capacity(30);
        for offset in (0..30).rev() {
            let day = (today - Duration::days(offset)).to_string();
            daily.push(DailyPlaytime { seconds: *daily_map.get(&day).unwrap_or(&0), day });
        }

        let mut top_stmt = conn.prepare(
            "SELECT g.id, g.canonical_title, g.cover_url, COALESCE(SUM(ps.duration_seconds), 0) AS secs, COUNT(*)
             FROM play_sessions ps JOIN games g ON g.id = ps.game_id
             WHERE ps.status = 'completed'
             GROUP BY g.id ORDER BY secs DESC, g.canonical_title ASC LIMIT 8",
        )?;
        let top_games = top_stmt
            .query_map([], |row| {
                Ok(TopGamePlaytime {
                    game_id: row.get(0)?,
                    title: row.get(1)?,
                    cover_url: row.get(2)?,
                    seconds: row.get(3)?,
                    sessions: row.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut recent_stmt = conn.prepare(
            "SELECT ps.id, ps.game_id, g.canonical_title, ps.installation_id, ps.started_at, ps.ended_at,
                    COALESCE(ps.duration_seconds, 0), ps.detection_source, ps.status
             FROM play_sessions ps JOIN games g ON g.id = ps.game_id
             ORDER BY ps.started_at DESC LIMIT 12",
        )?;
        let recent_sessions = recent_stmt
            .query_map([], |row| {
                Ok(PlaySession {
                    id: row.get(0)?,
                    game_id: row.get(1)?,
                    game_title: row.get(2)?,
                    installation_id: row.get(3)?,
                    started_at: row.get(4)?,
                    ended_at: row.get(5)?,
                    duration_seconds: row.get(6)?,
                    detection_source: row.get(7)?,
                    status: row.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        Ok(PlaytimeReport {
            summary: PlaytimeSummary {
                total_seconds: total,
                today_seconds,
                week_seconds,
                month_seconds,
                tracked_sessions,
                average_session_seconds,
                longest_session_seconds,
            },
            daily,
            top_games,
            recent_sessions,
        })
    }
}

fn seconds_since(conn: &Connection, start_day: NaiveDate) -> Result<i64> {
    let start = Utc.from_utc_datetime(&start_day.and_hms_opt(0, 0, 0).expect("midnight is valid"));
    let seconds: i64 = conn.query_row(
        "SELECT COALESCE(SUM(duration_seconds), 0) FROM play_sessions WHERE status = 'completed' AND started_at >= ?1",
        [rfc3339(start)],
        |row| row.get(0),
    )?;
    // Sessions started just before midnight can still contribute to today's daily bucket.
    // The summary is session-start based for a stable, index-friendly definition.
    Ok(seconds)
}

fn start_session_conn(
    conn: &Connection,
    game_id: &str,
    installation_id: Option<&str>,
    started_at: DateTime<Utc>,
    source: &str,
) -> Result<Option<String>> {
    let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM games WHERE id = ?1)", [game_id], |row| row.get(0))?;
    if !exists {
        return Err(NexoraError::NotFound(format!("game {game_id}")));
    }
    let active: Option<String> = conn
        .query_row("SELECT id FROM play_sessions WHERE game_id = ?1 AND status = 'active'", [game_id], |row| row.get(0))
        .optional()?;
    if active.is_some() {
        return Ok(None);
    }
    let id = uuid::Uuid::new_v4().to_string();
    let timestamp = rfc3339(started_at);
    conn.execute(
        "INSERT INTO play_sessions (id, game_id, installation_id, started_at, detection_source, status, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'active', ?4)",
        params![id, game_id, installation_id, timestamp, source],
    )?;
    conn.execute(
        "INSERT INTO activity_events (id, kind, payload, created_at) VALUES (?1, 'session_started', ?2, ?3)",
        params![uuid::Uuid::new_v4().to_string(), serde_json::json!({"gameId": game_id, "sessionId": id}).to_string(), timestamp],
    )?;
    Ok(Some(id))
}

fn finish_session_conn(conn: &Connection, session_id: &str, ended_at: DateTime<Utc>) -> Result<Option<i64>> {
    let row: Option<(String, String, String)> = conn
        .query_row(
            "SELECT game_id, started_at, status FROM play_sessions WHERE id = ?1",
            [session_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((game_id, started_at_raw, status)) = row else {
        return Ok(None);
    };
    if status != "active" {
        return Ok(None);
    }
    let started = parse_dt(&started_at_raw);
    let duration = (ended_at - started).num_seconds().max(0);
    let ended = rfc3339(ended_at);
    conn.execute(
        "UPDATE play_sessions SET ended_at = ?1, duration_seconds = ?2, status = 'completed' WHERE id = ?3 AND status = 'active'",
        params![ended, duration, session_id],
    )?;
    // Attribute the whole session to the UTC day on which it started. This keeps daily buckets
    // equal to the sum of sessions and avoids splitting a process-derived duration artificially.
    let day = started.date_naive().to_string();
    conn.execute(
        "INSERT INTO playtime_daily (game_id, day, seconds) VALUES (?1, ?2, ?3)
         ON CONFLICT(game_id, day) DO UPDATE SET seconds = seconds + excluded.seconds",
        params![game_id, day, duration],
    )?;
    conn.execute(
        "INSERT INTO activity_events (id, kind, payload, created_at) VALUES (?1, 'session_ended', ?2, ?3)",
        params![
            uuid::Uuid::new_v4().to_string(),
            serde_json::json!({"gameId": game_id, "sessionId": session_id, "durationSeconds": duration}).to_string(),
            ended
        ],
    )?;
    Ok(Some(duration))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Library;
    use crate::models::{DiscoveredGame, Platform};

    fn at(value: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(value).unwrap().with_timezone(&Utc)
    }

    fn setup() -> (Database, PlaytimeService, String, String, DateTime<Utc>) {
        let db = Database::open_in_memory().unwrap();
        let library = Library::new(db.clone());
        let now = at("2026-03-18T12:00:00Z");
        let make = |id: &str, title: &str| DiscoveredGame {
            platform: Platform::Steam,
            platform_game_id: id.into(),
            title: title.into(),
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
        library.import_discovery(&[make("1", "Aurora Drift"), make("2", "Bramble")], now).unwrap();
        let games = library.list_games(&Default::default()).unwrap();
        let a = games.iter().find(|g| g.title == "Aurora Drift").unwrap().id.clone();
        let b = games.iter().find(|g| g.title == "Bramble").unwrap().id.clone();
        (db.clone(), PlaytimeService::new(db), a, b, at("2026-03-18T12:00:00Z"))
    }

    #[test]
    fn one_active_session_per_game() {
        let (_, service, game, _, t) = setup();
        let first = service.start_session(&game, None, t, "process_monitor").unwrap();
        let second = service.start_session(&game, None, t + Duration::seconds(5), "process_monitor").unwrap();
        assert!(first.is_some());
        assert!(second.is_none());
        assert_eq!(service.active_game_ids().unwrap().len(), 1);
    }

    #[test]
    fn finishing_records_duration_daily_playtime_and_activity() {
        let (db, service, game, _, t) = setup();
        let session = service.start_session(&game, None, t, "process_monitor").unwrap().unwrap();
        let duration = service.finish_session(&session, t + Duration::seconds(3720)).unwrap();
        assert_eq!(duration, Some(3720));
        assert_eq!(service.finish_session(&session, t + Duration::seconds(4000)).unwrap(), None, "a session ends only once");
        let report = service.report(t + Duration::hours(2)).unwrap();
        assert_eq!(report.summary.total_seconds, 3720);
        assert_eq!(report.summary.tracked_sessions, 1);
        assert_eq!(report.summary.longest_session_seconds, 3720);
        let today = report.daily.iter().find(|d| d.day == "2026-03-18").unwrap();
        assert_eq!(today.seconds, 3720);
        let conn = db.lock().unwrap();
        let activity: i64 = conn.query_row("SELECT COUNT(*) FROM activity_events WHERE kind='session_ended'", [], |r| r.get(0)).unwrap();
        assert_eq!(activity, 1);
    }

    #[test]
    fn report_aggregates_today_week_month_and_top_games() {
        let (_, service, a, b, base) = setup();
        // Wednesday 2026-03-18. Week starts Monday 2026-03-16; month starts 2026-03-01.
        let s1 = service.start_session(&a, None, at("2026-03-18T09:00:00Z"), "process_monitor").unwrap().unwrap();
        service.finish_session(&s1, at("2026-03-18T10:00:00Z")).unwrap();
        let s2 = service.start_session(&b, None, at("2026-03-17T09:00:00Z"), "process_monitor").unwrap().unwrap();
        service.finish_session(&s2, at("2026-03-17T09:30:00Z")).unwrap();
        let s3 = service.start_session(&a, None, at("2026-03-05T09:00:00Z"), "process_monitor").unwrap().unwrap();
        service.finish_session(&s3, at("2026-03-05T11:00:00Z")).unwrap();
        let s4 = service.start_session(&b, None, at("2026-02-20T09:00:00Z"), "process_monitor").unwrap().unwrap();
        service.finish_session(&s4, at("2026-02-20T09:10:00Z")).unwrap();

        let report = service.report(base).unwrap();
        assert_eq!(report.summary.total_seconds, 3600 + 1800 + 7200 + 600);
        assert_eq!(report.summary.today_seconds, 3600);
        assert_eq!(report.summary.week_seconds, 5400);
        assert_eq!(report.summary.month_seconds, 12_600);
        assert_eq!(report.summary.tracked_sessions, 4);
        assert_eq!(report.summary.longest_session_seconds, 7200);
        assert_eq!(report.top_games[0].game_id, a);
        assert_eq!(report.top_games[0].seconds, 10_800);
        assert_eq!(report.daily.len(), 30);
        assert_eq!(report.daily.last().unwrap().day, "2026-03-18");
        assert_eq!(report.daily.last().unwrap().seconds, 3600);
        assert_eq!(report.recent_sessions.len(), 4);
    }

    #[test]
    fn crash_recovery_preserves_session_but_credits_no_unknown_time() {
        let (_, service, game, _, t) = setup();
        let session = service.start_session(&game, None, t, "process_monitor").unwrap().unwrap();
        let recovered = service.recover_interrupted_sessions(t + Duration::hours(3)).unwrap();
        assert_eq!(recovered, 1);
        let report = service.report(t + Duration::hours(3)).unwrap();
        assert_eq!(report.summary.total_seconds, 0);
        assert_eq!(report.recent_sessions[0].status, "interrupted");
        assert_eq!(report.recent_sessions[0].id, session);
        assert!(service.active_game_ids().unwrap().is_empty());
    }
}
