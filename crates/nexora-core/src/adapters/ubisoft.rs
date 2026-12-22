use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::adapters::local::{
    discovered_game, find_executable, get_str_ci, is_safe_launch_id, local_descriptor, read_json, slugify,
    title_from_folder, unique_dirs,
};
use crate::adapters::{DiscoveryContext, PlatformAdapter};
use crate::error::Result;
use crate::models::{DiscoveredGame, Platform, PlatformDescriptor};

/// Local scanner for Ubisoft Connect installations. Adapter version 1.
///
/// Game folders may include a `uplay_install.manifest` file with the Ubisoft game ID. When that
/// ID is present, launching uses the `uplay://launch/<id>/0` link. Otherwise the adapter starts
/// the main game file directly. No account sign-in is attempted.
pub const ADAPTER_VERSION: &str = "1.0.0";

pub struct UbisoftAdapter;

struct ManifestInfo {
    game_id: Option<String>,
    title: Option<String>,
}

impl UbisoftAdapter {
    fn roots(ctx: &DiscoveryContext) -> Vec<PathBuf> {
        let mut candidates = ctx.extra_roots.clone();
        candidates.extend(crate::adapters::local::env_roots(ctx, "NEXORA_UBISOFT_ROOTS"));
        for variable in ["ProgramFiles(x86)", "ProgramFiles"] {
            if let Some(base) = ctx.env_var(variable) {
                candidates.push(
                    PathBuf::from(base)
                        .join("Ubisoft")
                        .join("Ubisoft Game Launcher")
                        .join("games"),
                );
            }
        }
        unique_dirs(candidates)
    }

    fn read_manifest(dir: &Path) -> Option<ManifestInfo> {
        let path = dir.join("uplay_install.manifest");
        let value: Value = read_json(&path)?;
        let game_id = match value
            .as_object()?
            .iter()
            .find(|(key, _)| matches!(key.to_lowercase().as_str(), "uplayid" | "uplay_id" | "game_id" | "gameid"))
            .map(|(_, value)| value)
        {
            Some(Value::Number(n)) => Some(n.to_string()),
            Some(Value::String(s)) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
            _ => None,
        };
        let title = get_str_ci(&value, &["Name", "Title", "DisplayName"]).map(str::to_string);
        Some(ManifestInfo { game_id, title })
    }

    fn parse_game_dir(dir: &Path) -> Option<DiscoveredGame> {
        let folder = dir.file_name()?.to_string_lossy().to_string();
        let manifest = Self::read_manifest(dir);
        let title = manifest
            .as_ref()
            .and_then(|info| info.title.clone())
            .or_else(|| title_from_folder(&folder))?;
        if crate::adapters::local::looks_like_raw_id(&title) {
            return None;
        }
        let game_id = manifest
            .as_ref()
            .and_then(|info| info.game_id.as_deref())
            .filter(|id| is_safe_launch_id(id))
            .map(str::to_string);
        let launch_uri = game_id.as_ref().map(|id| format!("uplay://launch/{id}/0"));
        let executable = find_executable(dir, 3);
        if executable.is_none() && launch_uri.is_none() {
            return None;
        }
        let platform_game_id = game_id.unwrap_or_else(|| format!("uplay:{}", slugify(&title)));
        Some(discovered_game(
            Platform::Ubisoft,
            platform_game_id,
            title,
            dir,
            executable,
            launch_uri,
            "Ubisoft Connect game".into(),
        ))
    }
}

impl PlatformAdapter for UbisoftAdapter {
    fn descriptor(&self) -> PlatformDescriptor {
        local_descriptor(
            Platform::Ubisoft,
            "Ubisoft Connect",
            "Finds installed Ubisoft Connect games in your game folders on this PC.",
            "Finds installed games in standard Ubisoft Connect game folders and install manifests on this PC.",
            "Opens games through Ubisoft Connect when the game ID is available, or starts the main game file.",
            "Only the game name and start details on this PC are available.",
        )
    }

    fn scan_local(&self, ctx: &DiscoveryContext) -> Result<Vec<DiscoveredGame>> {
        let mut games = Vec::new();
        for root in Self::roots(ctx) {
            let Ok(entries) = std::fs::read_dir(&root) else { continue };
            for entry in entries.flatten() {
                let dir = entry.path();
                if !dir.is_dir() {
                    continue;
                }
                if let Some(game) = Self::parse_game_dir(&dir) {
                    if !games.iter().any(|g: &DiscoveredGame| g.platform_game_id == game.platform_game_id) {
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
    use crate::models::CapabilityLevel;
    use std::collections::BTreeMap;

    #[test]
    fn reads_ubisoft_manifest_and_builds_launch_link() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path().join("Ubisoft Games");
        let game = library.join("Black Flag");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("BlackFlag.exe"), "fake").unwrap();
        std::fs::write(
            game.join("uplay_install.manifest"),
            include_str!("../../tests/fixtures/ubisoft_uplay_install.manifest.json"),
        )
        .unwrap();
        // A folder without a manifest still scans and starts its game file directly.
        let plain = library.join("Plain Game");
        std::fs::create_dir_all(&plain).unwrap();
        std::fs::write(plain.join("Plain.exe"), "fake").unwrap();
        let ctx = DiscoveryContext {
            home_dir: dir.path().into(),
            env: BTreeMap::new(),
            extra_roots: vec![library],
        };
        let games = UbisoftAdapter.scan_local(&ctx).unwrap();
        assert_eq!(games.len(), 2);
        let black_flag = games.iter().find(|g| g.title == "Assassin's Creed IV Black Flag").unwrap();
        let installation = black_flag.installation.as_ref().unwrap();
        assert_eq!(installation.launch_uri.as_deref(), Some("uplay://launch/274/0"));
        assert!(installation.executable_path.as_deref().unwrap().ends_with("BlackFlag.exe"));
        let plain = games.iter().find(|g| g.title == "Plain Game").unwrap();
        assert_eq!(plain.installation.as_ref().unwrap().launch_uri, None);
        let descriptor = UbisoftAdapter.descriptor();
        assert_eq!(descriptor.integration_status, "local_only");
        assert_eq!(descriptor.capabilities.ownership_verification.level, CapabilityLevel::Unavailable);
        assert_eq!(ADAPTER_VERSION, "1.0.0");
    }
}
