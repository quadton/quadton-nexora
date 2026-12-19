use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};

use crate::error::Result;
use crate::models::rfc3339;
use crate::playtime::{PlaySessionEvent, PlaytimeService};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningProcess {
    pub pid: u32,
    pub name: String,
    pub executable_path: Option<String>,
}

/// Process observation is isolated behind a seam. Production uses `sysinfo`; tests inject a fake.
pub trait ProcessProbe: Send + Sync {
    fn running(&self) -> Result<Vec<RunningProcess>>;
}

pub struct SystemProcessProbe;

impl ProcessProbe for SystemProcessProbe {
    fn running(&self) -> Result<Vec<RunningProcess>> {
        use sysinfo::{ProcessesToUpdate, System};
        let mut system = System::new();
        system.refresh_processes(ProcessesToUpdate::All, true);
        Ok(system
            .processes()
            .iter()
            .map(|(pid, process)| RunningProcess {
                pid: pid.as_u32(),
                name: process.name().to_string_lossy().to_string(),
                executable_path: process.exe().map(|p| p.to_string_lossy().to_string()),
            })
            .collect())
    }
}

#[derive(Debug, Clone)]
struct Watch {
    game_id: String,
    installation_id: Option<String>,
    names: Vec<String>,
    install_path: Option<String>,
    active_pids: BTreeSet<u32>,
    session_id: Option<String>,
    /// Consecutive polls with no matching process. Two misses absorb short startup gaps.
    misses: u32,
    expires_at: DateTime<Utc>,
}

const MISSES_BEFORE_END: u32 = 2;

/// Event-aware session tracker.
///
/// No background scan runs while nothing is watched. After a launch the tracker observes the
/// process table at a modest interval (15 seconds in the desktop app), only while a watch exists.
/// The resulting durations are labeled detected playtime, not exact active gameplay time.
pub struct SessionTracker {
    playtime: PlaytimeService,
    probe: Arc<dyn ProcessProbe>,
    watches: BTreeMap<String, Watch>,
}

impl SessionTracker {
    pub fn new(playtime: PlaytimeService, probe: Arc<dyn ProcessProbe>) -> Self {
        Self { playtime, probe, watches: BTreeMap::new() }
    }

    pub fn watch_game(
        &mut self,
        game_id: &str,
        installation_id: Option<&str>,
        names: Vec<String>,
        install_path: Option<&str>,
        now: DateTime<Utc>,
        ttl: Duration,
    ) {
        if names.is_empty() && install_path.is_none() {
            tracing::warn!(game_id, "launch watch skipped: no executable name or installation path available");
            return;
        }
        let normalized_names: Vec<String> = names.into_iter().map(|n| n.to_lowercase()).collect();
        self.watches.insert(
            game_id.to_string(),
            Watch {
                game_id: game_id.to_string(),
                installation_id: installation_id.map(str::to_string),
                names: normalized_names,
                install_path: install_path.map(|p| normalize_path(p)),
                active_pids: BTreeSet::new(),
                session_id: None,
                misses: 0,
                expires_at: now + ttl,
            },
        );
    }

    pub fn unwatch_game(&mut self, game_id: &str, now: DateTime<Utc>) -> Result<Option<i64>> {
        self.watches.remove(game_id);
        self.playtime.finish_active_for_game(game_id, now)
    }

    pub fn watched_games(&self) -> usize {
        self.watches.len()
    }

    pub fn has_pending_work(&self) -> bool {
        self.watches.values().any(|w| w.session_id.is_some()) || !self.watches.is_empty()
    }

    /// One observation cycle. Returns session events in watch order.
    pub fn poll(&mut self, now: DateTime<Utc>) -> Result<Vec<PlaySessionEvent>> {
        if !self.has_pending_work() {
            return Ok(Vec::new());
        }
        let processes = self.probe.running()?;
        let mut events = Vec::new();
        let mut finished_games = Vec::new();

        for (game_id, watch) in self.watches.iter_mut() {
            if watch.expires_at <= now && watch.session_id.is_none() {
                finished_games.push(game_id.clone());
                continue;
            }
            let matched: BTreeSet<u32> = processes
                .iter()
                .filter(|process| process_matches(watch, process))
                .map(|process| process.pid)
                .collect();

            if matched.is_empty() {
                watch.misses += 1;
                if watch.session_id.is_some() && watch.misses >= MISSES_BEFORE_END {
                    if let Some(session_id) = watch.session_id.take() {
                        // End at the previous poll boundary (now minus one interval is unknown here),
                        // using the current poll time keeps the accounting conservative and simple.
                        let duration = self.playtime.finish_session(&session_id, now)?;
                        events.push(PlaySessionEvent {
                            kind: "ended".into(),
                            game_id: game_id.clone(),
                            session_id,
                            duration_seconds: duration,
                        });
                    }
                    watch.active_pids.clear();
                    finished_games.push(game_id.clone());
                } else if watch.session_id.is_none() && watch.expires_at <= now {
                    finished_games.push(game_id.clone());
                }
                continue;
            }

            watch.misses = 0;
            watch.active_pids = matched;
            // Keep the watch alive while the process is visible.
            watch.expires_at = now + Duration::minutes(120);
            if watch.session_id.is_none() {
                if let Some(session_id) = self.playtime.start_session(
                    &watch.game_id,
                    watch.installation_id.as_deref(),
                    now,
                    "process_monitor",
                )? {
                    watch.session_id = Some(session_id.clone());
                    events.push(PlaySessionEvent {
                        kind: "started".into(),
                        game_id: game_id.clone(),
                        session_id,
                        duration_seconds: None,
                    });
                }
            }
        }

        for game_id in finished_games {
            if self.watches.get(&game_id).is_some_and(|w| w.session_id.is_none()) {
                self.watches.remove(&game_id);
            }
        }
        Ok(events)
    }

    /// Used by tests and on startup to attach a pre-existing active session to a watch.
    pub fn restore_active_sessions(&mut self, now: DateTime<Utc>) -> Result<usize> {
        let active = self.playtime.active_game_ids()?;
        let mut restored = 0;
        for (session_id, game_id, started_at_raw) in active {
            if let Some(watch) = self.watches.get_mut(&game_id) {
                watch.session_id = Some(session_id);
                watch.expires_at = now + Duration::hours(2);
                let _ = started_at_raw;
                restored += 1;
            }
        }
        Ok(restored)
    }

    pub fn debug_state(&self) -> Vec<serde_json::Value> {
        self.watches
            .values()
            .map(|w| {
                serde_json::json!({
                    "gameId": w.game_id,
                    "sessionId": w.session_id,
                    "pids": w.active_pids,
                    "expiresAt": rfc3339(w.expires_at),
                })
            })
            .collect()
    }
}

fn normalize_path(path: &str) -> String {
    // Windows process and installation paths can use the verbatim prefix (`\\?\C:\...`).
    let path = if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(plain) = path.strip_prefix(r"\\?\") {
        plain.to_string()
    } else {
        path.to_string()
    };
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

fn process_matches(watch: &Watch, process: &RunningProcess) -> bool {
    let name = process.name.to_lowercase();
    let stem = name.strip_suffix(".exe").unwrap_or(&name);
    let name_match = watch
        .names
        .iter()
        .any(|candidate| candidate == &name || candidate == stem || candidate.strip_suffix(".exe") == Some(stem));
    if name_match {
        return true;
    }
    // Keep the main process only. A child helper is counted as part of the same session.
    watch
        .install_path
        .as_deref()
        .zip(process.executable_path.as_deref())
        .is_some_and(|(root, exe)| normalize_path(exe).starts_with(root))
}

/// The desktop app polls this often only while a launch is being watched.
pub const TRACKER_INTERVAL_SECONDS: u64 = 15;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::library::Library;
    use crate::models::{DiscoveredGame, Platform};
    use std::sync::Mutex;

    struct FakeProbe {
        processes: Mutex<Vec<RunningProcess>>,
        calls: Mutex<usize>,
    }

    impl FakeProbe {
        fn new(processes: Vec<RunningProcess>) -> Arc<Self> {
            Arc::new(Self { processes: Mutex::new(processes), calls: Mutex::new(0) })
        }
        fn set(&self, processes: Vec<RunningProcess>) {
            *self.processes.lock().unwrap() = processes;
        }
    }

    impl ProcessProbe for FakeProbe {
        fn running(&self) -> Result<Vec<RunningProcess>> {
            *self.calls.lock().unwrap() += 1;
            Ok(self.processes.lock().unwrap().clone())
        }
    }

    fn proc(pid: u32, name: &str, path: &str) -> RunningProcess {
        RunningProcess { pid, name: name.into(), executable_path: Some(path.into()) }
    }

    fn setup(probe: Arc<FakeProbe>) -> (SessionTracker, PlaytimeService, String, DateTime<Utc>) {
        let db = Database::open_in_memory().unwrap();
        let library = Library::new(db.clone());
        let t = DateTime::parse_from_rfc3339("2026-04-01T10:00:00Z").unwrap().with_timezone(&Utc);
        library
            .import_discovery(
                &[DiscoveredGame {
                    platform: Platform::Steam,
                    platform_game_id: "1".into(),
                    title: "Aurora Drift".into(),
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
        let game_id = library.list_games(&Default::default()).unwrap()[0].id.clone();
        let playtime = PlaytimeService::new(db);
        (SessionTracker::new(playtime.clone(), probe), playtime, game_id, t)
    }

    #[test]
    fn no_probe_runs_when_nothing_is_watched() {
        let probe = FakeProbe::new(vec![]);
        let (mut tracker, _, _, t) = setup(probe.clone());
        assert!(!tracker.has_pending_work());
        assert!(tracker.poll(t).unwrap().is_empty());
        assert_eq!(*probe.calls.lock().unwrap(), 0);
    }

    #[test]
    fn multiple_processes_form_one_session_and_two_misses_end_it() {
        let probe = FakeProbe::new(vec![]);
        let (mut tracker, playtime, game, t) = setup(probe.clone());
        tracker.watch_game(&game, None, vec!["aurora.exe".into()], None, t, Duration::hours(2));
        probe.set(vec![proc(10, "aurora.exe", "/games/aurora.exe"), proc(11, "aurora_helper.exe", "/games/aurora_helper.exe")]);
        // The helper does not match by name, but it also must not create a second session.
        let events = tracker.poll(t + Duration::seconds(15)).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "started");
        assert_eq!(playtime.active_game_ids().unwrap().len(), 1);

        probe.set(vec![proc(10, "aurora.exe", "/games/aurora.exe")]);
        assert!(tracker.poll(t + Duration::seconds(30)).unwrap().is_empty(), "still running");
        probe.set(vec![]);
        assert!(tracker.poll(t + Duration::seconds(600)).unwrap().is_empty(), "first miss is grace");
        assert_eq!(playtime.active_game_ids().unwrap().len(), 1);
        let events = tracker.poll(t + Duration::seconds(615)).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "ended");
        assert_eq!(events[0].duration_seconds, Some(600));
        assert_eq!(tracker.watched_games(), 0);
        let report = playtime.report(t + Duration::minutes(20)).unwrap();
        assert_eq!(report.summary.total_seconds, 600);
        assert_eq!(report.summary.tracked_sessions, 1);
    }

    #[test]
    fn windows_verbatim_and_backslash_paths_are_normalized() {
        assert_eq!(normalize_path(r"\\?\C:\Games\Aurora"), "c:/games/aurora");
        assert_eq!(normalize_path(r"C:\Games\Aurora\"), "c:/games/aurora");
        assert_eq!(normalize_path(r"\\?\UNC\server\share\Game"), "//server/share/game");
    }

    #[test]
    fn process_is_matched_by_install_path_as_fallback() {
        let probe = FakeProbe::new(vec![]);
        let (mut tracker, playtime, game, t) = setup(probe.clone());
        tracker.watch_game(&game, None, vec![], Some("/games/aurora"), t, Duration::hours(1));
        probe.set(vec![proc(5, "launcher-child.exe", "/games/aurora/bin/child.exe")]);
        let events = tracker.poll(t + Duration::seconds(15)).unwrap();
        assert_eq!(events[0].kind, "started");
        assert_eq!(playtime.active_game_ids().unwrap().len(), 1);
    }

    #[test]
    fn expired_watch_is_removed_without_starting_a_session() {
        let probe = FakeProbe::new(vec![]);
        let (mut tracker, playtime, game, t) = setup(probe.clone());
        tracker.watch_game(&game, None, vec!["aurora".into()], None, t, Duration::minutes(1));
        assert!(tracker.poll(t + Duration::minutes(2)).unwrap().is_empty());
        assert_eq!(tracker.watched_games(), 0);
        assert_eq!(*probe.calls.lock().unwrap(), 1);
        assert!(playtime.report(t + Duration::minutes(3)).unwrap().recent_sessions.is_empty());
    }

    #[test]
    fn unwatch_finishes_running_session() {
        let probe = FakeProbe::new(vec![]);
        let (mut tracker, playtime, game, t) = setup(probe.clone());
        tracker.watch_game(&game, None, vec!["aurora.exe".into()], None, t, Duration::hours(1));
        probe.set(vec![proc(1, "aurora.exe", "/games/aurora.exe")]);
        tracker.poll(t).unwrap();
        let ended = tracker.unwatch_game(&game, t + Duration::seconds(120)).unwrap();
        assert_eq!(ended, Some(120));
        assert!(playtime.active_game_ids().unwrap().is_empty());
        assert!(matches!(SessionTracker::poll(&mut tracker, t), Ok(_)));
    }
}
