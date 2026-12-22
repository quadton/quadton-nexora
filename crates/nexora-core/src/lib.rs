//! Nexora core: the local-first engine behind the desktop app.
//!
//! Deep modules live behind small interfaces:
//! - [`library::Library`] unifies identities, verified ownership, installations, and organization.
//! - [`launcher::Launcher`] selects an installation/profile and launches without a shell.
//! - [`monitor::SessionTracker`] + [`playtime::PlaytimeService`] record detected playtime.
//! - [`sync::SyncEngine`] pushes a transactional outbox and pulls incremental records.
//! - [`themes::ThemeService`] validates and stores CSS-variable themes.
//! - [`extensions::ExtensionService`] runs capability-gated WebAssembly in Wasmtime.

pub mod adapters;
pub mod auth;
pub mod backlog;
pub mod db;
pub mod error;
pub mod extensions;
pub mod http;
pub mod launcher;
pub mod library;
pub mod models;
pub mod monitor;
pub mod playtime;
pub mod preferences;
pub mod secrets;
pub mod steam_web;
pub mod sync;
pub mod themes;
pub mod token_store;

use std::path::Path;
use std::sync::Arc;

use chrono::{DateTime, Utc};

use crate::adapters::{AdapterRegistry, DiscoveryContext, OwnershipCredentials};
use crate::backlog::BacklogService;
use crate::db::Database;
use crate::error::Result;
use crate::extensions::ExtensionService;
use crate::launcher::Launcher;
use crate::library::{ImportSummary, Library};
use crate::models::{rfc3339, OwnershipReport, Platform, ScanReport};
use crate::playtime::PlaytimeService;
use crate::preferences::PreferencesService;
use crate::steam_web::{repair_steam_metadata, sync_steam_web_library, SteamMetadataReport, SteamWebService, SteamWebSession, SteamWebSyncReport};
use crate::themes::ThemeService;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Application service facade used by the Tauri shell. It wires modules together but keeps
/// their interfaces available independently for tests and future callers.
#[derive(Clone)]
pub struct NexoraCore {
    pub db: Database,
    pub library: Library,
    pub backlog: BacklogService,
    pub launcher: Launcher,
    pub playtime: PlaytimeService,
    pub preferences: PreferencesService,
    pub themes: ThemeService,
    pub extensions: ExtensionService,
    pub adapters: Arc<AdapterRegistry>,
    pub discovery: DiscoveryContext,
    /// Steam web-session sync (user-triggered only; reads two pages with the signed-in session).
    pub steam_web: SteamWebService,
}

impl NexoraCore {
    pub fn open(data_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(data_dir)?;
        let db = Database::open(data_dir.join("nexora.sqlite3"))?;
        Self::from_parts(db, DiscoveryContext::from_env())
    }

    pub fn in_memory(discovery: DiscoveryContext) -> Result<Self> {
        Self::from_parts(Database::open_in_memory()?, discovery)
    }

    fn from_parts(db: Database, discovery: DiscoveryContext) -> Result<Self> {
        let now = Utc::now();
        let themes = ThemeService::new(db.clone());
        themes.install_builtins(now)?;
        let playtime = PlaytimeService::new(db.clone());
        // Crashed sessions cannot have a trustworthy end time; preserve them without crediting time.
        playtime.recover_interrupted_sessions(now)?;
        Ok(Self {
            library: Library::new(db.clone()),
            backlog: BacklogService::new(db.clone()),
            launcher: Launcher::new(db.clone()),
            extensions: ExtensionService::new(db.clone()),
            themes,
            playtime,
            preferences: PreferencesService::new(db.clone()),
            adapters: Arc::new(AdapterRegistry::production()?),
            steam_web: SteamWebService::production()?,
            db,
            discovery,
        })
    }

    pub fn scan_platform(&self, platform: Platform, now: DateTime<Utc>) -> Result<ScanReport> {
        let adapter = self.adapters.get(platform)?;
        let discovered = adapter.scan_local(&self.discovery)?;
        let installations = discovered.iter().filter(|g| g.installation.is_some()).count();
        let summary: ImportSummary = self.library.import_discovery(&discovered, now)?;
        self.db.record_activity(
            "platform_scanned",
            &serde_json::json!({
                "platform": platform.as_str(),
                "discovered": discovered.len(),
                "created": summary.games_created,
                "linked": summary.games_linked,
            }),
        )?;
        Ok(ScanReport {
            platform,
            discovered: discovered.len(),
            installations,
            scanned_roots: self.discovery.extra_roots.iter().map(|p| p.to_string_lossy().to_string()).collect(),
            warnings: Vec::new(),
        })
    }

    /// Verifies ownership through the adapter's official API. Credentials are used for this call
    /// only and never stored in SQLite, logs, sync payloads, or activity events.
    pub fn sync_platform_ownership(
        &self,
        platform: Platform,
        credentials: &OwnershipCredentials,
        display_name: &str,
        now: DateTime<Utc>,
    ) -> Result<OwnershipReport> {
        let adapter = self.adapters.get(platform)?;
        let owned = adapter.fetch_owned(credentials)?;
        let method = match platform {
            Platform::Steam => "steam_web_api_get_owned_games",
            _ => "official_api",
        };
        let (_, newly_linked) = self.library.apply_verified_ownership(
            platform,
            &credentials.account_id,
            display_name,
            method,
            &owned,
            now,
        )?;
        if platform == Platform::Steam {
            // The public store lookup fills real names for apps the Web API left unnamed and a
            // header cover for any game that still has none. Best effort: offline keeps the safe
            // fallback title, and every owned game already has a CDN cover URL from the adapter.
            let _ = repair_steam_metadata(&self.library, &self.steam_web, now);
        }
        Ok(OwnershipReport { platform, verified_owned: owned.len(), newly_linked })
    }

    /// Reads owned Steam games with the signed-in web session and saves them in the local library.
    /// Call this only from an explicit user action (Connect or Refresh).
    pub fn sync_steam_web_session(
        &self,
        session: &SteamWebSession,
        now: DateTime<Utc>,
    ) -> Result<SteamWebSyncReport> {
        sync_steam_web_library(&self.library, &self.db, &self.steam_web, session, now)
    }

    /// One read-only public lookup for saved Steam rows with a placeholder title or no artwork.
    /// Runs at most once per library load and only uses Steam's public store data (no cookies).
    pub fn repair_steam_metadata(&self, now: DateTime<Utc>) -> Result<SteamMetadataReport> {
        repair_steam_metadata(&self.library, &self.steam_web, now)
    }
}

pub fn now_rfc3339() -> String {
    rfc3339(Utc::now())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    #[test]
    fn core_bootstrap_seeds_themes_and_recovers_crashed_sessions() {
        let core = NexoraCore::in_memory(DiscoveryContext {
            home_dir: PathBuf::from("/nonexistent"),
            env: BTreeMap::new(),
            extra_roots: vec![],
        })
        .unwrap();
        assert_eq!(core.themes.active_theme().unwrap().id, "nexora-obsidian");
        assert_eq!(core.adapters.descriptors().len(), 11);
        assert!(core.playtime.active_game_ids().unwrap().is_empty());
    }

    #[test]
    fn local_only_platform_scans_work_without_marking_ownership() {
        let core = NexoraCore::in_memory(DiscoveryContext {
            home_dir: PathBuf::from("/nonexistent"),
            env: BTreeMap::new(),
            extra_roots: vec![],
        })
        .unwrap();
        for platform in [
            Platform::Ea,
            Platform::Ubisoft,
            Platform::Battlenet,
            Platform::Rockstar,
            Platform::Amazon,
            Platform::Itch,
            Platform::Xbox,
        ] {
            let report = core.scan_platform(platform, Utc::now()).unwrap();
            assert_eq!(report.installations, 0);
            let descriptor = core.adapters.get(platform).unwrap().descriptor();
            assert_eq!(descriptor.integration_status, "local_only");
            assert_eq!(descriptor.capabilities.ownership_verification.level, crate::models::CapabilityLevel::Unavailable);
        }
        assert!(core.library.platform_accounts().unwrap().is_empty());
    }

    #[test]
    fn local_scan_imports_installed_games_without_any_steam_key() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("steamapps/common/Team Fortress 2")).unwrap();
        std::fs::write(root.join("steamapps/libraryfolders.vdf"), format!("\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} }}", root.to_string_lossy())).unwrap();
        std::fs::write(
            root.join("steamapps/appmanifest_440.acf"),
            r#""AppState" { "appid" "440" "name" "Team Fortress 2" "installdir" "Team Fortress 2" }"#,
        )
        .unwrap();
        std::fs::write(root.join("steamapps/common/Team Fortress 2/tf_2.exe"), "fake").unwrap();
        let core = NexoraCore::in_memory(DiscoveryContext {
            home_dir: root.join("home"),
            env: BTreeMap::new(),
            extra_roots: vec![root.to_path_buf()],
        })
        .unwrap();
        let report = core.scan_platform(Platform::Steam, Utc::now()).unwrap();
        assert_eq!(report.installations, 1);
        let games = core.library.list_games(&Default::default()).unwrap();
        assert_eq!(games.len(), 1);
        assert!(games[0].installed);
        assert!(!games[0].ownership_verified, "installing a game never verifies ownership");
        assert!(core.library.platform_accounts().unwrap().is_empty(), "no key means no Steam account row");
        // Later, an optional key can still link owned games to the same installed title.
        core.library
            .apply_verified_ownership(
                Platform::Steam,
                "76561198000000001",
                "Steam account",
                "steam_web_api_get_owned_games",
                &[crate::adapters::OwnedGame {
                    platform_game_id: "440".into(),
                    title: "Team Fortress 2".into(),
                    playtime_minutes: Some(42),
                    cover_url: None,
                }],
                Utc::now(),
            )
            .unwrap();
        let games = core.library.list_games(&Default::default()).unwrap();
        assert_eq!(games.len(), 1, "owned data links to the installed game instead of duplicating it");
        assert!(games[0].installed);
        assert!(games[0].ownership_verified);
    }

    #[test]
    fn steam_key_ownership_sync_fills_missing_names_and_cover_art() {
        struct SteamApiHttp {
            payload: serde_json::Value,
        }
        impl crate::http::HttpClient for SteamApiHttp {
            fn get_json(
                &self,
                _url: &str,
                _headers: &std::collections::BTreeMap<String, String>,
            ) -> Result<serde_json::Value> {
                Ok(self.payload.clone())
            }
            fn post_json(
                &self,
                _url: &str,
                _headers: &std::collections::BTreeMap<String, String>,
                _body: &serde_json::Value,
            ) -> Result<serde_json::Value> {
                unreachable!("Steam ownership uses GET")
            }
        }
        struct StoreBrowseBrowser;
        impl crate::steam_web::BrowserHttp for StoreBrowseBrowser {
            fn get(
                &self,
                url: &str,
                _headers: &std::collections::BTreeMap<String, String>,
            ) -> Result<crate::steam_web::HttpReply> {
                let body = if url.starts_with(crate::steam_web::APPSTORES_BROWSE_BASE) {
                    r#"{"response":{"store_items":[{"appid":578080,"success":1,"name":"PUBG: BATTLEGROUNDS"}]}}"#.to_string()
                } else {
                    String::new()
                };
                Ok(crate::steam_web::HttpReply { status: 200, location: None, body })
            }
        }
        let mut core = NexoraCore::in_memory(DiscoveryContext {
            home_dir: PathBuf::from("/nonexistent"),
            env: BTreeMap::new(),
            extra_roots: vec![],
        })
        .unwrap();
        let http: Arc<dyn crate::http::HttpClient> = Arc::new(SteamApiHttp {
            payload: serde_json::json!({"response":{"games":[
                {"appid":440,"name":"Team Fortress 2","playtime_forever":12},
                {"appid":578080,"playtime_forever":3}
            ]}}),
        });
        core.adapters = Arc::new(AdapterRegistry::with_http(http));
        core.steam_web = SteamWebService::with_http(Arc::new(StoreBrowseBrowser));
        let report = core
            .sync_platform_ownership(
                Platform::Steam,
                &OwnershipCredentials { account_id: "76561198000000000".into(), api_key: "test-key".into() },
                "Steam account",
                Utc::now(),
            )
            .unwrap();
        assert_eq!(report.verified_owned, 2);
        let games = core.library.list_games(&Default::default()).unwrap();
        assert_eq!(games.len(), 2);
        let tf2 = games.iter().find(|game| game.title == "Team Fortress 2").unwrap();
        assert_eq!(tf2.cover_url.as_deref(), Some(crate::steam_web::steam_cdn_header_url(440).as_str()));
        let pubg = games.iter().find(|game| game.title == "PUBG: BATTLEGROUNDS").unwrap();
        assert_eq!(pubg.cover_url.as_deref(), Some(crate::steam_web::steam_cdn_header_url(578080).as_str()));
        assert!(games.iter().all(|game| !game.title.contains("578080")), "no raw app IDs in titles");
    }

    #[test]
    fn official_playtime_is_stored_separately_from_detected_sessions() {
        let core = NexoraCore::in_memory(DiscoveryContext {
            home_dir: PathBuf::from("/nonexistent"),
            env: BTreeMap::new(),
            extra_roots: vec![],
        })
        .unwrap();
        let now = Utc::now();
        core.library
            .apply_verified_ownership(
                Platform::Steam,
                "76561198000000001",
                "Steam account",
                "steam_web_api_get_owned_games",
                &[crate::adapters::OwnedGame {
                    platform_game_id: "440".into(),
                    title: "Team Fortress 2".into(),
                    playtime_minutes: Some(321),
                    cover_url: None,
                }],
                now,
            )
            .unwrap();
        let game = core.library.list_games(&Default::default()).unwrap().remove(0);
        assert_eq!(game.total_playtime_seconds, 0, "official playtime is not detected playtime");
        let official = core.library.platform_playtime(&game.id).unwrap();
        assert_eq!(official.len(), 1);
        assert_eq!(official[0].platform, "steam");
        assert_eq!(official[0].playtime_minutes, 321);
        assert!(core.playtime.report(now).unwrap().recent_sessions.is_empty());
    }
}
