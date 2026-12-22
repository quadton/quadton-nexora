use std::path::{Path, PathBuf};

use crate::adapters::local::{
    discovered_game, find_executable, get_str_ci, is_safe_uri_component, local_descriptor, looks_like_raw_id, read_json,
};
use crate::adapters::{DiscoveryContext, PlatformAdapter};
use crate::error::Result;
use crate::models::{DiscoveredGame, Platform, PlatformDescriptor};

/// Local scanner for Battle.net installations. Adapter version 1.
///
/// Reads the launcher's local `Battle.net.config` file. Each game entry names an installed folder
/// and a product code. Launching uses the `battlenet://<code>` link. No account sign-in is attempted.
pub const ADAPTER_VERSION: &str = "1.0.0";

pub struct BattlenetAdapter;

impl BattlenetAdapter {
    fn config_candidates(ctx: &DiscoveryContext) -> Vec<PathBuf> {
        let mut candidates = ctx.extra_roots.clone();
        candidates.extend(crate::adapters::local::env_roots(ctx, "NEXORA_BATTLENET_ROOTS"));
        if let Some(appdata) = ctx.env_var("APPDATA") {
            candidates.push(PathBuf::from(appdata).join("Battle.net").join("Battle.net.config"));
        }
        if let Some(program_data) = ctx.env_var("PROGRAMDATA") {
            candidates.push(PathBuf::from(program_data).join("Battle.net").join("Battle.net.config"));
        }
        let mut files = Vec::new();
        for candidate in candidates {
            if candidate.is_file() {
                files.push(candidate);
            } else if candidate.is_dir() {
                let nested = candidate.join("Battle.net.config");
                if nested.is_file() {
                    files.push(nested);
                }
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        files.into_iter().filter(|p| seen.insert(p.clone())).collect()
    }

    fn known_title(code: &str) -> Option<&'static str> {
        match code.to_lowercase().as_str() {
            "battlenet" => Some("Battle.net"),
            "wow" => Some("World of Warcraft"),
            "wow_classic" => Some("World of Warcraft Classic"),
            "d3" => Some("Diablo III"),
            "d4" => Some("Diablo IV"),
            "pro" | "s2" => Some("StarCraft II"),
            "s1" => Some("StarCraft Remastered"),
            "hsm" => Some("Hearthstone"),
            "heroes" => Some("Heroes of the Storm"),
            "overwatch" => Some("Overwatch 2"),
            "wz" => Some("Call of Duty: Warzone"),
            _ => None,
        }
    }

    fn parse_config(path: &Path) -> Vec<DiscoveredGame> {
        let Some(value) = read_json(path) else { return Vec::new() };
        let Some(games) = value
            .as_object()
            .and_then(|root| {
                root.iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case("Games"))
                    .and_then(|(_, games)| games.as_object())
            })
        else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for (key, entry) in games {
            if !entry.is_object() {
                continue;
            }
            let install_path = get_str_ci(entry, &["InstallPath", "InstallLocation", "Path"]);
            let Some(install_path) = install_path.map(PathBuf::from).filter(|p| p.is_dir()) else {
                continue;
            };
            let title = get_str_ci(entry, &["Name", "DisplayName", "Title"])
                .map(str::to_string)
                .or_else(|| Self::known_title(key).map(str::to_string));
            let Some(title) = title.filter(|title| !looks_like_raw_id(title)) else {
                continue;
            };
            let code = get_str_ci(entry, &["ProductCode", "Code"])
                .unwrap_or(key.as_str())
                .trim()
                .to_lowercase();
            if !is_safe_uri_component(&code) {
                continue;
            }
            let launch_uri = Some(format!("battlenet://{code}"));
            let executable = find_executable(&install_path, 4);
            found.push(discovered_game(
                Platform::Battlenet,
                format!("battlenet:{code}"),
                title,
                &install_path,
                executable,
                launch_uri,
                "Battle.net game".into(),
            ));
        }
        found
    }
}

impl PlatformAdapter for BattlenetAdapter {
    fn descriptor(&self) -> PlatformDescriptor {
        local_descriptor(
            Platform::Battlenet,
            "Battle.net",
            "Finds installed Battle.net games from the launcher's local config file on this PC.",
            "Finds installed games from Battle.net's local config file on this PC.",
            "Opens games through Battle.net with its product link, or starts the main game file.",
            "Only the game name and start details on this PC are available.",
        )
    }

    fn scan_local(&self, ctx: &DiscoveryContext) -> Result<Vec<DiscoveredGame>> {
        let mut games = Vec::new();
        for path in Self::config_candidates(ctx) {
            for game in Self::parse_config(&path) {
                if !games.iter().any(|g: &DiscoveredGame| g.platform_game_id == game.platform_game_id) {
                    games.push(game);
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
    fn reads_battlenet_config_and_skips_missing_install_folders() {
        let dir = tempfile::tempdir().unwrap();
        let wow = dir.path().join("Games").join("World of Warcraft");
        std::fs::create_dir_all(&wow).unwrap();
        std::fs::write(wow.join("Wow.exe"), "fake").unwrap();
        let config_text = include_str!("../../tests/fixtures/battlenet.config.json")
            .replace("__WOW_PATH__", &wow.to_string_lossy().replace('\\', "\\\\"));
        let config = dir.path().join("Battle.net.config");
        std::fs::write(&config, config_text).unwrap();
        let ctx = DiscoveryContext {
            home_dir: dir.path().into(),
            env: BTreeMap::new(),
            extra_roots: vec![config],
        };
        let games = BattlenetAdapter.scan_local(&ctx).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].title, "World of Warcraft");
        let installation = games[0].installation.as_ref().unwrap();
        assert_eq!(installation.launch_uri.as_deref(), Some("battlenet://wow"));
        assert!(installation.executable_path.as_deref().unwrap().ends_with("Wow.exe"));
        let descriptor = BattlenetAdapter.descriptor();
        assert_eq!(descriptor.integration_status, "local_only");
        assert_eq!(descriptor.capabilities.ownership_verification.level, CapabilityLevel::Unavailable);
        assert_eq!(ADAPTER_VERSION, "1.0.0");
    }
}
