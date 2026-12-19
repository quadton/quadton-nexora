use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::adapters::{DiscoveryContext, PlatformAdapter};
use crate::error::Result;
use crate::models::{
    Capability, CapabilityLevel, CapabilityMatrix, DetectedInstallation, DiscoveredGame, Platform, PlatformDescriptor,
};

/// Epic Games Launcher integration.
///
/// Installed titles are read from the launcher's manifest files. Epic does not publish a general
/// ownership API for third-party clients, so ownership stays unverified instead of using scraping.
pub struct EpicAdapter;

impl EpicAdapter {
    fn manifest_dirs(ctx: &DiscoveryContext) -> Vec<PathBuf> {
        let mut candidates: Vec<PathBuf> = ctx.extra_roots.clone();
        if let Some(program_data) = ctx.env.get("PROGRAMDATA") {
            candidates.push(
                PathBuf::from(program_data).join("Epic").join("EpicGamesLauncher").join("Data").join("Manifests"),
            );
        }
        candidates.push(
            ctx.home_dir
                .join("Library")
                .join("Application Support")
                .join("Epic")
                .join("EpicGamesLauncher")
                .join("Data")
                .join("Manifests"),
        );
        let mut dirs = Vec::new();
        for candidate in candidates {
            if candidate.is_dir() {
                dirs.push(candidate.clone());
            }
            let nested = candidate.join("Manifests");
            if nested.is_dir() && !dirs.contains(&nested) {
                dirs.push(nested);
            }
        }
        dirs
    }

    fn parse_manifest(path: &Path) -> Option<DiscoveredGame> {
        let raw = std::fs::read_to_string(path).ok()?;
        let value: Value = serde_json::from_str(&raw).ok()?;
        let app_name = value.get("AppName")?.as_str()?.trim().to_string();
        let title = value.get("DisplayName")?.as_str()?.trim().to_string();
        let install_path = PathBuf::from(value.get("InstallLocation")?.as_str()?.trim());
        if app_name.is_empty() || title.is_empty() || !install_path.is_dir() {
            return None;
        }
        let launch_executable = value
            .get("LaunchExecutable")
            .and_then(Value::as_str)
            .filter(|p| !p.contains("..") && !Path::new(p).is_absolute());
        let executable = launch_executable.map(|rel| install_path.join(rel)).filter(|p| p.is_file());
        Some(DiscoveredGame {
            platform: Platform::Epic,
            platform_game_id: app_name.clone(),
            title,
            description: value.get("Description").and_then(Value::as_str).map(str::to_owned),
            developer: None,
            publisher: None,
            release_date: None,
            genres: Vec::new(),
            cover_url: None,
            hero_url: None,
            accent_color: None,
            installation: Some(DetectedInstallation {
                platform: Platform::Epic,
                install_path: install_path.to_string_lossy().to_string(),
                executable_path: executable.map(|p| p.to_string_lossy().to_string()),
                launch_uri: Some(format!(
                    "com.epicgames.launcher://apps/{app_name}?action=launch&silent=true"
                )),
                label: format!("Epic app {app_name}"),
            }),
        })
    }
}

impl PlatformAdapter for EpicAdapter {
    fn descriptor(&self) -> PlatformDescriptor {
        PlatformDescriptor {
            platform: Platform::Epic,
            display_name: "Epic Games".into(),
            integration_status: "local_only".into(),
            summary: "Detects installed titles from Epic Games Launcher manifests and launches them through the launcher."
                .into(),
            capabilities: CapabilityMatrix {
                authentication: Capability { level: CapabilityLevel::Unavailable, detail: "No supported third-party OAuth flow is exposed for library access.".into() },
                ownership_verification: Capability { level: CapabilityLevel::Unavailable, detail: "Epic does not publish an official ownership API for third-party launchers.".into() },
                library_retrieval: Capability { level: CapabilityLevel::Unavailable, detail: "Owned-but-not-installed titles cannot be read without an official API.".into() },
                installation_detection: Capability { level: CapabilityLevel::Supported, detail: "Reads EpicGamesLauncher manifest .item files. Fixture-tested; not verified against every launcher version.".into() },
                launching: Capability { level: CapabilityLevel::Supported, detail: "Opens com.epicgames.launcher:// apps URLs. Direct executable launch requires a manifest LaunchExecutable.".into() },
                achievements: Capability { level: CapabilityLevel::Unavailable, detail: "Not provided.".into() },
                playtime: Capability { level: CapabilityLevel::Supported, detail: "Nexora records detected local play sessions.".into() },
                metadata: Capability { level: CapabilityLevel::Unavailable, detail: "Only manifest fields such as display name and description are available.".into() },
            },
        }
    }

    fn scan_local(&self, ctx: &DiscoveryContext) -> Result<Vec<DiscoveredGame>> {
        let mut games = Vec::new();
        let mut seen = BTreeSet::new();
        for dir in Self::manifest_dirs(ctx) {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("item") {
                    continue;
                }
                if let Some(game) = Self::parse_manifest(&path) {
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
    fn reads_epic_manifests_and_skips_missing_install_folders() {
        let dir = tempfile::tempdir().unwrap();
        let install = dir.path().join("Games").join("Aurora");
        std::fs::create_dir_all(&install).unwrap();
        std::fs::write(install.join("Aurora.exe"), "fake").unwrap();
        let manifests = dir.path().join("Manifests");
        std::fs::create_dir_all(&manifests).unwrap();
        std::fs::write(
            manifests.join("A.item"),
            serde_json::to_string(&json!({
                "AppName": "aurora", "DisplayName": "Aurora", "InstallLocation": install,
                "LaunchExecutable": "Aurora.exe"
            }))
            .unwrap(),
        )
        .unwrap();
        std::fs::write(
            manifests.join("gone.item"),
            serde_json::to_string(&json!({
                "AppName": "gone", "DisplayName": "Gone", "InstallLocation": dir.path().join("missing")
            }))
            .unwrap(),
        )
        .unwrap();
        let ctx = DiscoveryContext { home_dir: dir.path().into(), env: BTreeMap::new(), extra_roots: vec![manifests] };
        let adapter = EpicAdapter;
        let games = adapter.scan_local(&ctx).unwrap();
        assert_eq!(games.len(), 1);
        let game = &games[0];
        assert_eq!(game.title, "Aurora");
        let detected = game.installation.as_ref().unwrap();
        assert!(detected.executable_path.as_deref().unwrap().ends_with("Aurora.exe"));
        assert!(detected.launch_uri.as_deref().unwrap().starts_with("com.epicgames.launcher://apps/aurora"));
        assert_eq!(adapter.descriptor().capabilities.ownership_verification.level, CapabilityLevel::Unavailable);
    }
}
