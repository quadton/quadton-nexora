use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::adapters::local::{
    discovered_game, find_executable, get_str_ci, humanize_slug, local_descriptor, read_json, slugify, unique_dirs,
};
use crate::adapters::{DiscoveryContext, PlatformAdapter};
use crate::error::Result;
use crate::models::{DiscoveredGame, Platform, PlatformDescriptor};

/// Local scanner for itch.io app installations. Adapter version 1.
///
/// Reads the itch app's local `state.json` when present and scans the itch apps folders on this
/// PC. Titles come from `.itch.toml` or the app's local state. Launching starts the main game
/// file directly. No account sign-in is attempted.
pub const ADAPTER_VERSION: &str = "1.0.0";

pub struct ItchAdapter;

impl ItchAdapter {
    fn app_roots(ctx: &DiscoveryContext) -> Vec<PathBuf> {
        let mut candidates = ctx.extra_roots.clone();
        candidates.extend(crate::adapters::local::env_roots(ctx, "NEXORA_ITCH_ROOTS"));
        if let Some(appdata) = ctx.env_var("APPDATA") {
            candidates.push(PathBuf::from(appdata).join("itch").join("apps"));
        }
        if let Some(local) = ctx.env_var("LOCALAPPDATA") {
            candidates.push(PathBuf::from(local).join("itch").join("apps"));
        }
        unique_dirs(candidates)
    }

    fn state_files(ctx: &DiscoveryContext) -> Vec<PathBuf> {
        let mut candidates = Vec::new();
        if let Some(explicit) = ctx.env_var("NEXORA_ITCH_STATE") {
            candidates.push(PathBuf::from(explicit));
        }
        if let Some(appdata) = ctx.env_var("APPDATA") {
            candidates.push(PathBuf::from(appdata).join("itch").join("state.json"));
        }
        if let Some(local) = ctx.env_var("LOCALAPPDATA") {
            candidates.push(PathBuf::from(local).join("itch").join("state.json"));
        }
        for root in &ctx.extra_roots {
            if root.is_file()
                && root
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.eq_ignore_ascii_case("state.json"))
            {
                candidates.push(root.clone());
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        candidates.into_iter().filter(|path| path.is_file() && seen.insert(path.clone())).collect()
    }

    fn read_itch_toml(dir: &Path) -> Option<String> {
        let text = std::fs::read_to_string(dir.join(".itch.toml")).ok()?;
        for line in text.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("title") {
                let rest = rest.trim_start();
                if let Some(rest) = rest.strip_prefix('=') {
                    let title = rest.trim().trim_matches('"').trim_matches('\'').trim();
                    if !title.is_empty() {
                        return Some(title.to_string());
                    }
                }
            }
        }
        None
    }

    fn build_game(
        platform_game_id: String,
        title: String,
        dir: &Path,
        label: &str,
    ) -> Option<DiscoveredGame> {
        if crate::adapters::local::looks_like_raw_id(&title) || !dir.is_dir() {
            return None;
        }
        let executable = find_executable(dir, 4)?;
        Some(discovered_game(
            Platform::Itch,
            platform_game_id,
            title,
            dir,
            Some(executable),
            None,
            label.into(),
        ))
    }

    fn parse_state_file(path: &Path) -> Vec<DiscoveredGame> {
        let Some(value) = read_json(path) else { return Vec::new() };
        let Some(games) = value
            .as_object()
            .and_then(|root| {
                root.iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case("games"))
                    .and_then(|(_, games)| games.as_object())
            })
        else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for (key, entry) in games {
            let (path_value, title_value) = match entry {
                Value::String(path) => (Some(path.as_str()), None),
                Value::Object(_) => {
                    let path = get_str_ci(entry, &["path", "installPath", "install_path", "location"]);
                    let title = get_str_ci(entry, &["title", "name", "displayName"]).map(str::to_string);
                    (path, title)
                }
                _ => continue,
            };
            let Some(dir) = path_value.map(PathBuf::from).filter(|p| p.is_dir()) else {
                continue;
            };
            let title = title_value
                .or_else(|| Self::read_itch_toml(&dir))
                .or_else(|| humanize_slug(key))
                .unwrap_or_default();
            let id = format!("itch:{}", slugify(key));
            if let Some(game) = Self::build_game(id, title, &dir, "itch.io game") {
                found.push(game);
            }
        }
        found
    }

    fn parse_app_dir(dir: &Path) -> Option<DiscoveredGame> {
        let folder = dir.file_name()?.to_string_lossy().to_string();
        let title = Self::read_itch_toml(dir).or_else(|| humanize_slug(&folder))?;
        Self::build_game(format!("itch:{}", slugify(&folder)), title, dir, "itch.io game")
    }
}

impl PlatformAdapter for ItchAdapter {
    fn descriptor(&self) -> PlatformDescriptor {
        local_descriptor(
            Platform::Itch,
            "itch.io",
            "Finds installed itch.io games in your itch app folders on this PC.",
            "Finds installed games from the itch app's local state and app folders on this PC.",
            "Starts the main game file found in the game folder.",
            "Only the game name and start details on this PC are available.",
        )
    }

    fn scan_local(&self, ctx: &DiscoveryContext) -> Result<Vec<DiscoveredGame>> {
        let mut games = Vec::new();
        for state in Self::state_files(ctx) {
            for game in Self::parse_state_file(&state) {
                if !games.iter().any(|g: &DiscoveredGame| g.platform_game_id == game.platform_game_id) {
                    games.push(game);
                }
            }
        }
        for root in Self::app_roots(ctx) {
            let Ok(entries) = std::fs::read_dir(&root) else { continue };
            for entry in entries.flatten() {
                let dir = entry.path();
                if !dir.is_dir() {
                    continue;
                }
                if let Some(game) = Self::parse_app_dir(&dir) {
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
    fn reads_itch_state_and_app_folder_fixtures() {
        let dir = tempfile::tempdir().unwrap();
        let apps = dir.path().join("apps");
        let hike = apps.join("a-short-hike");
        std::fs::create_dir_all(&hike).unwrap();
        std::fs::write(hike.join("A Short Hike.exe"), "fake").unwrap();
        std::fs::write(
            hike.join(".itch.toml"),
            include_str!("../../tests/fixtures/itch_dot_itch.toml"),
        )
        .unwrap();
        let state = dir.path().join("state.json");
        std::fs::write(
            &state,
            include_str!("../../tests/fixtures/itch_state.json")
                .replace("__HACKNET_PATH__", &apps.join("hacknet").to_string_lossy().replace('\\', "\\\\")),
        )
        .unwrap();
        let hacknet = apps.join("hacknet");
        std::fs::create_dir_all(&hacknet).unwrap();
        std::fs::write(hacknet.join("Hacknet.exe"), "fake").unwrap();
        let mut env = BTreeMap::new();
        env.insert("NEXORA_ITCH_STATE".to_string(), state.to_string_lossy().to_string());
        let ctx = DiscoveryContext { home_dir: dir.path().into(), env, extra_roots: vec![apps] };
        let games = ItchAdapter.scan_local(&ctx).unwrap();
        assert_eq!(games.len(), 2);
        let hike_game = games.iter().find(|g| g.title == "A Short Hike").unwrap();
        assert!(hike_game
            .installation
            .as_ref()
            .unwrap()
            .executable_path
            .as_deref()
            .unwrap()
            .ends_with("A Short Hike.exe"));
        let hacknet_game = games.iter().find(|g| g.title == "Hacknet").unwrap();
        assert!(hacknet_game
            .installation
            .as_ref()
            .unwrap()
            .executable_path
            .as_deref()
            .unwrap()
            .ends_with("Hacknet.exe"));
        let descriptor = ItchAdapter.descriptor();
        assert_eq!(descriptor.integration_status, "local_only");
        assert_eq!(descriptor.capabilities.ownership_verification.level, CapabilityLevel::Unavailable);
        assert_eq!(ADAPTER_VERSION, "1.0.0");
    }
}
