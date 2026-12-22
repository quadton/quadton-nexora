use std::path::PathBuf;

use crate::adapters::local::{discovered_game, find_executable, local_descriptor, slugify, title_from_folder, unique_dirs};
use crate::adapters::{DiscoveryContext, PlatformAdapter};
use crate::error::Result;
use crate::models::{DiscoveredGame, Platform, PlatformDescriptor};

/// Local scanner for Xbox app and Microsoft Store games installed in XboxGames folders.
/// Adapter version 1.
///
/// Microsoft Store packages in protected `WindowsApps` folders cannot be read by a normal user
/// process, and there is no public owned-games API. This adapter reads standard XboxGames folders
/// on this PC and starts the main game file directly.
pub const ADAPTER_VERSION: &str = "1.0.0";

pub struct XboxAdapter;

impl XboxAdapter {
    fn roots(ctx: &DiscoveryContext) -> Vec<PathBuf> {
        let mut candidates = ctx.extra_roots.clone();
        candidates.extend(crate::adapters::local::env_roots(ctx, "NEXORA_XBOX_ROOTS"));
        if let Some(drive) = ctx.env_var("SystemDrive") {
            candidates.push(PathBuf::from(drive).join("XboxGames"));
        }
        for variable in ["ProgramFiles(x86)", "ProgramFiles"] {
            if let Some(base) = ctx.env_var(variable) {
                candidates.push(PathBuf::from(base).join("XboxGames"));
            }
        }
        if let Some(local) = ctx.env_var("LOCALAPPDATA") {
            candidates.push(PathBuf::from(local).join("Microsoft").join("XboxGames"));
        }
        unique_dirs(candidates)
    }

    fn parse_game_dir(dir: &std::path::Path) -> Option<DiscoveredGame> {
        let folder = dir.file_name()?.to_string_lossy().to_string();
        let title = title_from_folder(&folder)?;
        let executable = find_executable(dir, 4)?;
        Some(discovered_game(
            Platform::Xbox,
            format!("xbox:{}", slugify(&title)),
            title,
            dir,
            Some(executable),
            None,
            "Xbox app game".into(),
        ))
    }
}

impl PlatformAdapter for XboxAdapter {
    fn descriptor(&self) -> PlatformDescriptor {
        local_descriptor(
            Platform::Xbox,
            "Xbox app / Microsoft Store",
            "Finds installed Xbox app games in XboxGames folders on this PC.",
            "Finds installed games in XboxGames folders on this PC. Store packages in protected folders may not be visible.",
            "Starts the main game file found in the game folder.",
            "Only the folder name and game file on this PC are available.",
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
    fn finds_xbox_games_in_content_folders_and_skips_package_ids() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path().join("XboxGames");
        let game = library.join("Forza Horizon 5").join("Content");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("ForzaHorizon5.exe"), "fake").unwrap();
        let raw = library.join("Microsoft.ForzaHorizon5_1.0.0.0_x64__8wekyb3d8bbwe");
        std::fs::create_dir_all(&raw).unwrap();
        std::fs::write(raw.join("Game.exe"), "fake").unwrap();
        let ctx = DiscoveryContext {
            home_dir: dir.path().into(),
            env: BTreeMap::new(),
            extra_roots: vec![library],
        };
        let games = XboxAdapter.scan_local(&ctx).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].title, "Forza Horizon 5");
        assert!(games[0]
            .installation
            .as_ref()
            .unwrap()
            .executable_path
            .as_deref()
            .unwrap()
            .ends_with("ForzaHorizon5.exe"));
        let descriptor = XboxAdapter.descriptor();
        assert_eq!(descriptor.integration_status, "local_only");
        assert_eq!(descriptor.capabilities.ownership_verification.level, CapabilityLevel::Unavailable);
        assert_eq!(ADAPTER_VERSION, "1.0.0");
    }
}
