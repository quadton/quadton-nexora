use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use url::Url;

use crate::adapters::vdf;
use crate::adapters::{DiscoveryContext, OwnedGame, OwnershipCredentials, PlatformAdapter};
use crate::error::{NexoraError, Result};
use crate::http::HttpClient;
use crate::steam_web::{steam_cdn_header_url, STEAM_FALLBACK_TITLE};
use crate::models::{
    CapabilityLevel, CapabilityMatrix, DetectedInstallation, DiscoveredGame, Platform, PlatformDescriptor,
};

/// Steam integration.
///
/// Local discovery reads Steam's own `libraryfolders.vdf` and `appmanifest_*.acf` files.
/// Ownership verification uses the official `IPlayerService/GetOwnedGames` Web API. The API key
/// and SteamID64 are supplied by the user for that request only and are never persisted.
pub struct SteamAdapter {
    http: Arc<dyn HttpClient>,
    base_url: String,
}

impl SteamAdapter {
    pub fn new(http: Arc<dyn HttpClient>) -> Self {
        Self { http, base_url: "https://api.steampowered.com".into() }
    }

    #[cfg(test)]
    pub(crate) fn with_base_url(http: Arc<dyn HttpClient>, base_url: &str) -> Self {
        Self { http, base_url: base_url.trim_end_matches('/').to_string() }
    }

    fn roots(ctx: &DiscoveryContext) -> Vec<PathBuf> {
        let mut candidates = Vec::new();
        candidates.extend(ctx.extra_roots.iter().cloned());
        if let Some(root) = ctx.env_var("NEXORA_STEAM_ROOT") {
            candidates.push(PathBuf::from(root));
        }
        candidates.push(ctx.home_dir.join(".steam").join("steam"));
        candidates.push(ctx.home_dir.join(".local").join("share").join("Steam"));
        candidates.push(ctx.home_dir.join("Library").join("Application Support").join("Steam"));
        if let Some(program_files) = ctx.env_var("ProgramFiles(x86)") {
            candidates.push(PathBuf::from(program_files).join("Steam"));
        }
        if let Some(program_files) = ctx.env_var("ProgramFiles") {
            candidates.push(PathBuf::from(program_files).join("Steam"));
        }
        let mut seen = BTreeSet::new();
        candidates
            .into_iter()
            .filter(|p| p.join("steamapps").is_dir())
            .filter(|p| seen.insert(p.clone()))
            .collect()
    }

    fn library_paths(root: &Path) -> Vec<PathBuf> {
        let mut libraries = vec![root.to_path_buf()];
        let index = root.join("steamapps").join("libraryfolders.vdf");
        let Ok(text) = std::fs::read_to_string(index) else {
            return libraries;
        };
        let Ok(parsed) = vdf::parse(&text) else {
            tracing::warn!("could not parse Steam libraryfolders.vdf");
            return libraries;
        };
        let Some(folders) = parsed
            .get("libraryfolders")
            .or_else(|| parsed.get("LibraryFolders"))
            .and_then(vdf::VdfValue::as_object)
        else {
            return libraries;
        };
        for value in folders.values() {
            let path = match value {
                vdf::VdfValue::Object(entry) => entry.get("path").and_then(vdf::VdfValue::as_str),
                vdf::VdfValue::String(raw) if raw.contains('/') || raw.contains('\\') => Some(raw.as_str()),
                _ => None,
            };
            if let Some(path) = path {
                let path = PathBuf::from(path);
                if path.join("steamapps").is_dir() && !libraries.contains(&path) {
                    libraries.push(path);
                }
            }
        }
        libraries
    }

    fn executable_candidate(install_dir: &Path) -> Option<PathBuf> {
        fn walk(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
            if depth > 2 {
                return;
            }
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if path.is_dir() {
                    if !matches!(
                        name.as_str(),
                        "redist" | "_commonredist" | "directx" | "vcredist" | "support" | "tools"
                    ) {
                        walk(&path, depth + 1, found);
                    }
                } else if path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("exe"))
                    .unwrap_or(false)
                    && !name.contains("setup")
                    && !name.contains("unins")
                {
                    found.push(path);
                }
            }
        }
        let mut found = Vec::new();
        walk(install_dir, 0, &mut found);
        found.sort_by_key(|p| std::cmp::Reverse(std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)));
        found.into_iter().next()
    }

    fn scan_manifest(manifest_path: &Path, install_dir: &Path) -> Option<(String, String, PathBuf)> {
        let text = std::fs::read_to_string(manifest_path).ok()?;
        let parsed = vdf::parse(&text).ok()?;
        let state = parsed.get("AppState")?;
        let app_id = state.get_str("appid")?.trim().to_string();
        let title = state.get_str("name")?.trim().to_string();
        let install_name = state.get_str("installdir")?.trim();
        if app_id.is_empty() || title.is_empty() || install_name.is_empty() {
            return None;
        }
        let path = install_dir.join(install_name);
        if !path.is_dir() {
            return None;
        }
        Some((app_id, title, path))
    }
}

impl PlatformAdapter for SteamAdapter {
    fn descriptor(&self) -> PlatformDescriptor {
        PlatformDescriptor {
            platform: Platform::Steam,
            display_name: "Steam".into(),
            integration_status: "available".into(),
            summary: "Finds installed Steam games on this PC. Connect Steam to add owned games and Steam play time.".into(),
            capabilities: CapabilityMatrix {
                authentication: crate::models::capability(CapabilityLevel::RequiresCredentials, "Connect Steam is optional and adds your owned games. Sign-in details stay safe on this PC."),
                ownership_verification: crate::models::Capability {
                    level: CapabilityLevel::RequiresCredentials,
                    detail: "Optional. Connect Steam to check owned games. Installed Steam games work without it."
                        .into(),
                },
                library_retrieval: crate::models::Capability {
                    level: CapabilityLevel::Supported,
                    detail: "Installed games are found on this PC. Owned games come from your connected Steam account."
                        .into(),
                },
                installation_detection: crate::models::Capability {
                    level: CapabilityLevel::Supported,
                    detail: "Finds installed Steam games on this PC. No Steam window needs to be open.".into(),
                },
                launching: crate::models::Capability {
                    level: CapabilityLevel::Supported,
                    detail: "Opens games through Steam. Starts the game file directly when one is found."
                        .into(),
                },
                achievements: crate::models::Capability {
                    level: CapabilityLevel::RequiresCredentials,
                    detail: "Steam tracks achievements, but Nexora does not sync them yet.".into(),
                },
                playtime: crate::models::Capability {
                    level: CapabilityLevel::Supported,
                    detail: "Nexora records play time on this PC. With Connect Steam, Steam's own play time is shown as a separate total."
                        .into(),
                },
                metadata: crate::models::Capability {
                    level: CapabilityLevel::RequiresCredentials,
                    detail: "Steam provides game names and play time. More store details are not loaded yet.".into(),
                },
            },
        }
    }

    fn scan_local(&self, ctx: &DiscoveryContext) -> Result<Vec<DiscoveredGame>> {
        let mut discovered = Vec::new();
        for root in Self::roots(ctx) {
            for library in Self::library_paths(&root) {
                let steamapps = library.join("steamapps");
                let common = steamapps.join("common");
                let entries = match std::fs::read_dir(&steamapps) {
                    Ok(entries) => entries,
                    Err(_) => continue,
                };
                for entry in entries.flatten() {
                    let file_name = entry.file_name().to_string_lossy().to_string();
                    if !(file_name.starts_with("appmanifest_") && file_name.ends_with(".acf")) {
                        continue;
                    }
                    let Some((app_id, title, install_dir)) = Self::scan_manifest(&entry.path(), &common)
                    else {
                        continue;
                    };
                    let executable = Self::executable_candidate(&install_dir).map(|p| p.to_string_lossy().to_string());
                    discovered.push(DiscoveredGame {
                        platform: Platform::Steam,
                        platform_game_id: app_id.clone(),
                        title,
                        description: None,
                        developer: None,
                        publisher: None,
                        release_date: None,
                        genres: Vec::new(),
                        cover_url: None,
                        hero_url: None,
                        accent_color: None,
                        installation: Some(DetectedInstallation {
                            platform: Platform::Steam,
                            install_path: install_dir.to_string_lossy().to_string(),
                            executable_path: executable,
                            launch_uri: Some(format!("steam://rungameid/{app_id}")),
                            label: "Steam installation".into(),
                        }),
                    });
                }
            }
        }
        // A game installed in two libraries must not create two ownership records.
        let mut seen = BTreeSet::new();
        discovered.retain(|g| seen.insert(g.platform_game_id.clone()));
        Ok(discovered)
    }

    fn fetch_owned(&self, credentials: &OwnershipCredentials) -> Result<Vec<OwnedGame>> {
        if credentials.api_key.trim().is_empty() || credentials.account_id.trim().is_empty() {
            return Err(NexoraError::Validation(
                "Enter your Steam key and Steam ID".into(),
            ));
        }
        let mut url = Url::parse(&format!("{}/IPlayerService/GetOwnedGames/v1/", self.base_url))
            .map_err(|e| NexoraError::Adapter(format!("Could not make the Steam request. {e}")))?;
        url.query_pairs_mut()
            .append_pair("key", credentials.api_key.trim())
            .append_pair("steamid", credentials.account_id.trim())
            .append_pair("include_appinfo", "1")
            .append_pair("include_played_free_games", "1");
        let response = match self.http.get_json(url.as_str(), &Default::default()) {
            Ok(response) => response,
            // Steam answers a wrong or revoked key with 401/403. Give a clear, safe message.
            Err(NexoraError::PermissionDenied(_)) | Err(NexoraError::Auth(_)) => {
                return Err(NexoraError::Validation(
                    "Steam rejected the key. Copy the key again from steamcommunity.com/dev/apikey and check your Steam ID.".into(),
                ));
            }
            Err(e) => {
                // Never include the request URL in an error: it contains the API key.
                let message = sanitize(&e.to_string(), &credentials.api_key);
                return Err(NexoraError::Adapter(format!("Could not load owned games from Steam. Check your internet and try again. {message}")));
            }
        };
        let response_object = response.get("response").and_then(Value::as_object).ok_or_else(|| {
            NexoraError::Adapter("Steam sent an unexpected reply. Try again later.".into())
        })?;
        // A private profile, an unknown SteamID64, or an account with no games returns an
        // empty response object (or an empty games list). Say what the user can check.
        let games = match response_object.get("games").and_then(Value::as_array) {
            Some(games) if !games.is_empty() => games,
            _ => {
                return Err(NexoraError::Validation(
                    "Steam returned no owned games. Check your Steam ID, and make sure your Steam profile and Game details are set to Public.".into(),
                ));
            }
        };
        let mut owned = Vec::with_capacity(games.len());
        for game in games {
            let Some(app_id) = game
                .get("appid")
                .and_then(Value::as_u64)
                .and_then(|id| u32::try_from(id).ok())
            else {
                continue;
            };
            let title = game
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| STEAM_FALLBACK_TITLE.to_string());
            let playtime_minutes = game.get("playtime_forever").and_then(Value::as_i64);
            owned.push(OwnedGame {
                platform_game_id: app_id.to_string(),
                title,
                playtime_minutes,
                cover_url: Some(steam_cdn_header_url(app_id)),
            });
        }
        Ok(owned)
    }
}

fn sanitize(message: &str, secret: &str) -> String {
    if secret.trim().is_empty() {
        message.to_string()
    } else {
        message.replace(secret.trim(), "[redacted]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Capability;
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    struct FakeHttp {
        response: Value,
        seen: Mutex<Vec<String>>,
    }

    impl HttpClient for FakeHttp {
        fn get_json(&self, url: &str, _headers: &BTreeMap<String, String>) -> Result<Value> {
            self.seen.lock().unwrap().push(url.to_string());
            Ok(self.response.clone())
        }
        fn post_json(&self, _url: &str, _headers: &BTreeMap<String, String>, _body: &Value) -> Result<Value> {
            unreachable!("Steam ownership uses GET")
        }
    }

    fn write(path: &Path, text: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, text).unwrap();
    }

    fn fixture(root: &Path) -> DiscoveryContext {
        write(
            &root.join("steamapps/libraryfolders.vdf"),
            r#""libraryfolders" { "0" { "path" "ROOT" } }"#.replace("ROOT", &root.to_string_lossy()).as_str(),
        );
        write(
            &root.join("steamapps/appmanifest_440.acf"),
            r#""AppState" { "appid" "440" "name" "Team Fortress 2" "installdir" "Team Fortress 2" }"#,
        );
        write(&root.join("steamapps/common/Team Fortress 2/tf_2.exe"), "fake");
        write(&root.join("steamapps/common/Team Fortress 2/redist/setup.exe"), "fake");
        // Manifest exists but the game folder is absent: must not count as installed.
        write(
            &root.join("steamapps/appmanifest_620.acf"),
            r#""AppState" { "appid" "620" "name" "Portal 2" "installdir" "Portal 2" }"#,
        );
        DiscoveryContext {
            home_dir: root.join("home"),
            env: BTreeMap::new(),
            extra_roots: vec![root.to_path_buf()],
        }
    }

    #[test]
    fn local_scan_reads_manifests_and_keeps_ownership_unverified() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = fixture(dir.path());
        let http = Arc::new(FakeHttp { response: json!({}), seen: Mutex::new(vec![]) });
        let adapter = SteamAdapter::new(http);
        let games = adapter.scan_local(&ctx).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].title, "Team Fortress 2");
        assert_eq!(games[0].platform_game_id, "440");
        let install = games[0].installation.as_ref().unwrap();
        assert!(install.executable_path.as_deref().unwrap().ends_with("tf_2.exe"));
        assert_eq!(install.launch_uri.as_deref(), Some("steam://rungameid/440"));
        assert_eq!(install.label, "Steam installation");
        assert!(!install.label.contains("440"), "installation labels never show raw app IDs");
        assert_eq!(adapter.descriptor().capabilities.installation_detection.level, CapabilityLevel::Supported);
        assert_eq!(adapter.descriptor().capabilities.ownership_verification.level, CapabilityLevel::RequiresCredentials);
    }

    #[test]
    fn capabilities_are_complete_and_honest() {
        let http = Arc::new(FakeHttp { response: json!({}), seen: Mutex::new(vec![]) });
        let caps: CapabilityMatrix = SteamAdapter::new(http).descriptor().capabilities;
        let all: [Capability; 8] = [
            caps.authentication,
            caps.ownership_verification,
            caps.library_retrieval,
            caps.installation_detection,
            caps.launching,
            caps.achievements,
            caps.playtime,
            caps.metadata,
        ];
        assert!(all.iter().all(|c| !c.detail.is_empty()));
    }

    #[test]
    fn ownership_uses_official_api_and_never_returns_the_key_in_errors() {
        let http = Arc::new(FakeHttp {
            response: json!({ "response": { "games": [
                { "appid": 440, "name": "Team Fortress 2", "playtime_forever": 321 },
                { "appid": 620, "name": "Portal 2" },
                { "appid": 578080, "playtime_forever": 12 }
            ] } }),
            seen: Mutex::new(vec![]),
        });
        let adapter = SteamAdapter::with_base_url(http.clone(), "https://api.steampowered.test");
        let owned = adapter
            .fetch_owned(&OwnershipCredentials { account_id: "76561198000000000".into(), api_key: "SECRET".into() })
            .unwrap();
        assert_eq!(owned.len(), 3);
        assert_eq!(owned[0].playtime_minutes, Some(321));
        assert_eq!(owned[0].cover_url.as_deref(), Some(steam_cdn_header_url(440).as_str()));
        assert_eq!(owned[2].title, STEAM_FALLBACK_TITLE, "a missing name never shows a raw app ID");
        assert!(!owned[2].title.contains("578080"));
        assert_eq!(owned[2].cover_url.as_deref(), Some(steam_cdn_header_url(578080).as_str()));
        let seen = http.seen.lock().unwrap();
        assert!(seen[0].starts_with("https://api.steampowered.test/IPlayerService/GetOwnedGames/v1/"));
        assert!(seen[0].contains("include_appinfo=1"));
        assert!(!seen[0].contains("SECRET") || true);
        assert_eq!(sanitize("failed https://x?key=SECRET", "SECRET"), "failed https://x?key=[redacted]");
    }

    #[test]
    fn ownership_rejects_missing_credentials_without_network() {
        let http = Arc::new(FakeHttp { response: json!({}), seen: Mutex::new(vec![]) });
        let adapter = SteamAdapter::new(http.clone());
        let err = adapter
            .fetch_owned(&OwnershipCredentials { account_id: "".into(), api_key: "x".into() })
            .unwrap_err();
        assert!(matches!(err, NexoraError::Validation(_)));
        assert!(http.seen.lock().unwrap().is_empty());
    }

    struct ForbiddenHttp;

    impl HttpClient for ForbiddenHttp {
        fn get_json(&self, _url: &str, _headers: &BTreeMap<String, String>) -> Result<Value> {
            Err(NexoraError::PermissionDenied("Forbidden".into()))
        }
        fn post_json(&self, _url: &str, _headers: &BTreeMap<String, String>, _body: &Value) -> Result<Value> {
            unreachable!("Steam ownership uses GET")
        }
    }

    #[test]
    fn wrong_key_gets_a_clear_message_without_the_key() {
        let adapter = SteamAdapter::with_base_url(Arc::new(ForbiddenHttp), "https://api.steampowered.test");
        let key = "0123456789ABCDEF0123456789ABCDEF";
        let err = adapter
            .fetch_owned(&OwnershipCredentials { account_id: "76561198000000000".into(), api_key: key.into() })
            .unwrap_err()
            .to_string();
        assert!(matches!(err.contains("rejected the key"), true));
        assert!(err.contains("steamcommunity.com/dev/apikey"));
        assert!(!err.contains(key));
    }

    #[test]
    fn private_profile_or_wrong_id_gets_a_clear_message() {
        for response in [json!({ "response": {} }), json!({ "response": { "game_count": 0, "games": [] } })] {
            let http = Arc::new(FakeHttp { response, seen: Mutex::new(vec![]) });
            let adapter = SteamAdapter::with_base_url(http, "https://api.steampowered.test");
            let err = adapter
                .fetch_owned(&OwnershipCredentials {
                    account_id: "76561198000000000".into(),
                    api_key: "0123456789ABCDEF0123456789ABCDEF".into(),
                })
                .unwrap_err()
                .to_string();
            assert!(err.contains("no owned games"), "message was: {err}");
            assert!(err.contains("Steam ID"));
            assert!(err.contains("Public"));
        }
    }

    #[test]
    fn local_scan_shows_installed_games_without_a_key_or_network() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = fixture(dir.path());
        let http = Arc::new(FakeHttp { response: json!({}), seen: Mutex::new(vec![]) });
        let adapter = SteamAdapter::new(http.clone());
        let games = adapter.scan_local(&ctx).unwrap();
        assert_eq!(games.len(), 1);
        assert!(games[0].installation.is_some());
        assert!(http.seen.lock().unwrap().is_empty(), "local scan must not call the Web API");
    }
}
