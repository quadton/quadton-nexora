use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{NexoraError, Result};
use crate::models::{rfc3339, CachedAccount};

const MIGRATIONS: &[(i64, &str, &str)] = &[
    (
        1,
        "initial",
        include_str!("../migrations/0001_initial.sql"),
    ),
    (
        2,
        "platform_playtime",
        include_str!("../migrations/0002_platform_playtime.sql"),
    ),
    (
        3,
        "profile_images",
        include_str!("../migrations/0003_profile_images.sql"),
    ),
];

/// The single local SQLite seam. Every repository and service borrows this handle.
#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        let db = Self { conn: Arc::new(Mutex::new(conn)) };
        db.configure(true)?;
        db.migrate()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self { conn: Arc::new(Mutex::new(conn)) };
        db.configure(false)?;
        db.migrate()?;
        Ok(db)
    }

    fn configure(&self, file_backed: bool) -> Result<()> {
        let conn = self.lock()?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(Duration::from_secs(5))?;
        if file_backed {
            // WAL keeps reads responsive while sessions and sync writes are flushed.
            conn.pragma_update(None, "journal_mode", "WAL")?;
            conn.pragma_update(None, "synchronous", "NORMAL")?;
        }
        Ok(())
    }

    pub(crate) fn lock(&self) -> Result<MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| NexoraError::Internal("database lock poisoned".into()))
    }

    pub fn schema_version(&self) -> Result<i64> {
        let conn = self.lock()?;
        let exists: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'schema_migrations')",
            [],
            |row| row.get(0),
        )?;
        if !exists {
            return Ok(0);
        }
        Ok(conn.query_row("SELECT COALESCE(MAX(version), 0) FROM schema_migrations", [], |row| row.get(0))?)
    }

    pub fn migrate(&self) -> Result<()> {
        let mut conn = self.lock()?;
        let table_exists: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'schema_migrations')",
            [],
            |row| row.get(0),
        )?;
        for (version, name, sql) in MIGRATIONS {
            if table_exists {
                let applied: bool = conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = ?1)",
                    [version],
                    |row| row.get(0),
                )?;
                if applied {
                    continue;
                }
            }
            let tx = conn.transaction()?;
            tx.execute_batch(sql)
                .map_err(|e| NexoraError::Migration(format!("migration {version} ({name}): {e}")))?;
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
                params![version, name, rfc3339(Utc::now())],
            )?;
            tx.commit()?;
        }
        Ok(())
    }

    /// Creates a consistent SQLite snapshot with `VACUUM INTO`. The target must not exist.
    pub fn backup_to(&self, target: &Path) -> Result<()> {
        if target.exists() {
            return Err(NexoraError::Conflict(format!(
                "backup target already exists: {}",
                target.display()
            )));
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = self.lock()?;
        conn.execute("VACUUM INTO ?1", [target.to_string_lossy().as_ref()])?;
        Ok(())
    }

    pub fn integrity_check(&self) -> Result<bool> {
        let conn = self.lock()?;
        let result: String = conn.query_row("PRAGMA quick_check", [], |row| row.get(0))?;
        Ok(result == "ok")
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let conn = self.lock()?;
        Ok(conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| row.get(0))
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, value, rfc3339(Utc::now())],
        )?;
        Ok(())
    }

    pub fn get_account_cache(&self) -> Result<Option<CachedAccount>> {
        let conn = self.lock()?;
        Ok(conn
            .query_row(
                "SELECT user_id, email, display_name, cached_at FROM account_cache WHERE id = 1",
                [],
                |row| {
                    Ok(CachedAccount {
                        user_id: row.get(0)?,
                        email: row.get(1)?,
                        display_name: row.get(2)?,
                        cached_at: row.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn cache_account(&self, account: &CachedAccount) -> Result<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO account_cache (id, user_id, email, display_name, cached_at)
             VALUES (1, ?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET
               user_id = excluded.user_id, email = excluded.email,
               display_name = excluded.display_name, cached_at = excluded.cached_at",
            params![account.user_id, account.email, account.display_name, account.cached_at],
        )?;
        Ok(())
    }

    pub fn clear_account_cache(&self) -> Result<()> {
        self.lock()?.execute("DELETE FROM account_cache", [])?;
        Ok(())
    }

    pub fn record_activity(&self, kind: &str, payload: &serde_json::Value) -> Result<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO activity_events (id, kind, payload, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![
                uuid::Uuid::new_v4().to_string(),
                kind,
                serde_json::to_string(payload)?,
                rfc3339(Utc::now())
            ],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_apply_once_and_report_version() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.schema_version().unwrap(), 3);
        db.migrate().unwrap();
        assert_eq!(db.schema_version().unwrap(), 3);
        assert!(db.integrity_check().unwrap());
    }

    #[test]
    fn ownership_and_installation_tables_are_independent() {
        let db = Database::open_in_memory().unwrap();
        let conn = db.lock().unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN
                 ('ownerships','installations','play_sessions','sync_queue','extensions')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 5);
    }

    #[test]
    fn backup_creates_an_independent_snapshot() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("theme", "nexora-obsidian").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("backup.sqlite");
        db.backup_to(&target).unwrap();
        let restored = Database::open(&target).unwrap();
        assert_eq!(restored.get_setting("theme").unwrap().as_deref(), Some("nexora-obsidian"));
        assert!(db.backup_to(&target).is_err(), "existing backup must not be overwritten");
    }
}
