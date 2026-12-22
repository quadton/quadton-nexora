use std::path::PathBuf;

use crate::adapters::local::{discovered_game, find_executable, local_descriptor, slugify, title_from_folder, unique_dirs};
use crate::adapters::{DiscoveryContext, PlatformAdapter};
use crate::error::Result;
use crate::models::{DiscoveredGame, Platform, PlatformDescriptor};

/// Local scanner for EA app (formerly Origin) installations. Adapter version 1.
///
/// EA app has no public owned-games API for other apps. This adapter only reads standard EA and
/// Origin game folders on this PC and starts the main game file directly.
pub const ADAPTER_VERSION: &str = "1.0.0";

pub struct EaAdapter;

impl EaAdapter {
    fn roots(ctx: &DiscoveryContext) -> Vec<PathBuf> {
        let mut candidates = ctx.extra_roots.clone();
        candidates.extend(crate::adapters::local::env_roots(ctx, "NEXORA_EA_ROOTS"));
        for variable in ["ProgramFiles(x86)", "ProgramFiles"] {
            if let Some(base) = ctx.env_var(variable) {
                let base = PathBuf::from(base);
                candidates.push(base.join("EA Games"));
                candidates.push(base.join("Origin Games"));
            }
        }
        unique_dirs(candidates)
    }

    fn parse_game_dir(dir: &std::path::Path) -> Option<DiscoveredGame> {
        let folder = dir.file_name()?.to_string_lossy().to_string();
        let title = title_from_folder(&folder)?;
        let executable = find_executable(dir, 3)?;
        Some(discovered_game(
            Platform::Ea,
            format!("ea:{}", slugify(&title)),
            title,
            dir,
            Some(executable),
            None,
            "EA app game".into(),
        ))
    }
}

impl PlatformAdapter for EaAdapter {
    fn descriptor(&self) -> PlatformDescriptor {
        local_descriptor(
            Platform::Ea,
            "EA app",
            "Finds installed EA app and Origin games in your game folders on this PC.",
            "Finds installed games in standard EA and Origin game folders on this PC.",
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
    fn finds_ea_games_and_ignores_raw_id_folders() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path().join("EA Games");
        let game = library.join("Crysis_3");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("Crysis3.exe"), "fake").unwrap();
        std::fs::write(game.join("unins000.exe"), "fake").unwrap();
        let raw = library.join("730");
        std::fs::create_dir_all(&raw).unwrap();
        std::fs::write(raw.join("game.exe"), "fake").unwrap();
        let ctx = DiscoveryContext {
            home_dir: dir.path().into(),
            env: BTreeMap::new(),
            extra_roots: vec![library],
        };
        let games = EaAdapter.scan_local(&ctx).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].title, "Crysis 3");
        let installation = games[0].installation.as_ref().unwrap();
        assert!(installation.executable_path.as_deref().unwrap().ends_with("Crysis3.exe"));
        let descriptor = EaAdapter.descriptor();
        assert_eq!(descriptor.integration_status, "local_only");
        assert_eq!(descriptor.capabilities.ownership_verification.level, CapabilityLevel::Unavailable);
        assert_eq!(descriptor.capabilities.installation_detection.level, CapabilityLevel::Supported);
        assert_eq!(ADAPTER_VERSION, "1.0.0");
    }
}
