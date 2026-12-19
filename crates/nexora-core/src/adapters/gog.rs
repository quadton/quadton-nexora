use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::adapters::{DiscoveryContext, PlatformAdapter};
use crate::error::Result;
use crate::models::{
    Capability, CapabilityLevel, CapabilityMatrix, DetectedInstallation, DiscoveredGame, Platform, PlatformDescriptor,
};

/// GOG integration.
///
/// GOG install folders contain `goggame-<id>.info` files with the launch tasks. Those files are
/// used for local installation detection. Ownership verification is not offered because there is
/// no generally available public GOG ownership API for third-party clients.
pub struct GogAdapter;

impl GogAdapter {
    fn roots(ctx: &DiscoveryContext) -> Vec<PathBuf> {
        let mut candidates = ctx.extra_roots.clone();
        // NEXORA_GOG_ROOTS uses the platform path separator, so a folder list can be supplied by tests or users.
        if let Some(raw) = ctx.env.get("NEXORA_GOG_ROOTS") {
            candidates.extend(std::env::split_paths(raw));
        }
        if let Some(program_files) = ctx.env.get("ProgramFiles(x86)") {
            candidates.push(PathBuf::from(program_files).join("GOG Galaxy").join("Games"));
        }
        candidates.into_iter().filter(|p| p.is_dir()).collect()
    }

    fn locate_info(install_dir: &Path) -> Option<PathBuf> {
        std::fs::read_dir(install_dir)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with("goggame-") && n.ends_with(".info"))
                    .unwrap_or(false)
            })
    }

    fn parse_info(install_dir: &Path, info_path: &Path) -> Option<DiscoveredGame> {
        let value: Value = serde_json::from_str(&std::fs::read_to_string(info_path).ok()?).ok()?;
        let title = value.get("name")?.as_str()?.trim().to_string();
        let game_id = match value.get("gameId") {
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::String(s)) => s.clone(),
            _ => return None,
        };
        if title.is_empty() || game_id.is_empty() {
            return None;
        }
        let executable = value
            .get("playTasks")
            .and_then(Value::as_array)
            .and_then(|tasks| {
                tasks
                    .iter()
                    .filter(|t| t.get("isPrimary").and_then(Value::as_bool).unwrap_or(false))
                    .filter_map(|t| t.get("path").and_then(Value::as_str))
                    .next()
                    .or_else(|| {
                        tasks
                            .iter()
                            .filter_map(|t| t.get("path").and_then(Value::as_str))
                            .find(|p| p.to_lowercase().ends_with(".exe"))
                    })
            })
            .filter(|p| !p.contains("..") && !Path::new(p).is_absolute())
            .map(|p| install_dir.join(p))
            .filter(|p| p.is_file());
        Some(DiscoveredGame {
            platform: Platform::Gog,
            platform_game_id: game_id.clone(),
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
                platform: Platform::Gog,
                install_path: install_dir.to_string_lossy().to_string(),
                executable_path: executable.map(|p| p.to_string_lossy().to_string()),
                launch_uri: Some(format!("goggalaxy://openGameView/{game_id}")),
                label: format!("GOG game {game_id}"),
            }),
        })
    }
}

impl PlatformAdapter for GogAdapter {
    fn descriptor(&self) -> PlatformDescriptor {
        PlatformDescriptor {
            platform: Platform::Gog,
            display_name: "GOG".into(),
            integration_status: "local_only".into(),
            summary: "Detects installed GOG games from goggame-*.info files in configured library folders.".into(),
            capabilities: CapabilityMatrix {
                authentication: Capability { level: CapabilityLevel::Unavailable, detail: "No public third-party ownership OAuth flow is available.".into() },
                ownership_verification: Capability { level: CapabilityLevel::Unavailable, detail: "Not offered without a supported public ownership API.".into() },
                library_retrieval: Capability { level: CapabilityLevel::Unavailable, detail: "Owned-but-not-installed titles cannot be listed.".into() },
                installation_detection: Capability { level: CapabilityLevel::Supported, detail: "Reads goggame-*.info metadata from library folders. Fixture-tested, not verified on every GOG client version.".into() },
                launching: Capability { level: CapabilityLevel::Supported, detail: "Opens goggalaxy:// or the primary executable listed in the info file.".into() },
                achievements: Capability { level: CapabilityLevel::Unavailable, detail: "Not provided.".into() },
                playtime: Capability { level: CapabilityLevel::Supported, detail: "Nexora records detected local play sessions.".into() },
                metadata: Capability { level: CapabilityLevel::Unavailable, detail: "Only name and launch task data are available locally.".into() },
            },
        }
    }

    fn scan_local(&self, ctx: &DiscoveryContext) -> Result<Vec<DiscoveredGame>> {
        let mut games = Vec::new();
        let mut seen = BTreeSet::new();
        for root in Self::roots(ctx) {
            let Ok(entries) = std::fs::read_dir(&root) else { continue };
            for entry in entries.flatten() {
                let dir = entry.path();
                if !dir.is_dir() {
                    continue;
                }
                let Some(info) = Self::locate_info(&dir) else { continue };
                if let Some(game) = Self::parse_info(&dir, &info) {
                    if seen.insert(game.platform_game_id.clone()) {
                        games.push(game);
                    }
                }
            }
        }
        games.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
        Ok(games)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeMap;

    #[test]
    fn reads_gog_info_and_primary_task() {
        let dir = tempfile::tempdir().unwrap();
        let game_dir = dir.path().join("Emberwake");
        std::fs::create_dir_all(&game_dir).unwrap();
        std::fs::write(game_dir.join("Emberwake.exe"), "fake").unwrap();
        std::fs::write(
            game_dir.join("goggame-12345.info"),
            serde_json::to_string(&json!({
                "gameId": 12345, "name": "Emberwake",
                "playTasks": [{ "path": "Emberwake.exe", "isPrimary": true }]
            }))
            .unwrap(),
        )
        .unwrap();
        let ctx = DiscoveryContext { home_dir: dir.path().into(), env: BTreeMap::new(), extra_roots: vec![dir.path().into()] };
        let games = GogAdapter.scan_local(&ctx).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].title, "Emberwake");
        let installation = games[0].installation.as_ref().unwrap();
        assert!(installation.executable_path.as_deref().unwrap().ends_with("Emberwake.exe"));
        assert_eq!(installation.launch_uri.as_deref(), Some("goggalaxy://openGameView/12345"));
    }
}
