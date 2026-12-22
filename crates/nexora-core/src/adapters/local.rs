//! Shared helpers for the stores that only expose locally installed games.
//!
//! These adapters read standard install folders and launcher config files on this PC. They
//! never sign in, never scrape an account, and never mark a game as owned.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::models::{
    Capability, CapabilityLevel, CapabilityMatrix, DetectedInstallation, DiscoveredGame, Platform, PlatformDescriptor,
};

/// Common capability matrix for local-install-only stores. Ownership and account features are
/// always `Unavailable`; only local detection, launching, and detected playtime are supported.
pub(crate) fn local_capabilities(
    install_detail: &str,
    launch_detail: &str,
    metadata_detail: &str,
) -> CapabilityMatrix {
    CapabilityMatrix {
        authentication: Capability {
            level: CapabilityLevel::Unavailable,
            detail: "No public way to sign in from other apps is available.".into(),
        },
        ownership_verification: Capability {
            level: CapabilityLevel::Unavailable,
            detail: "Owned games cannot be checked without a public way to ask the store.".into(),
        },
        library_retrieval: Capability {
            level: CapabilityLevel::Unavailable,
            detail: "Games you own but have not installed cannot be listed.".into(),
        },
        installation_detection: Capability {
            level: CapabilityLevel::Supported,
            detail: install_detail.into(),
        },
        launching: Capability {
            level: CapabilityLevel::Supported,
            detail: launch_detail.into(),
        },
        achievements: Capability {
            level: CapabilityLevel::Unavailable,
            detail: "Not provided.".into(),
        },
        playtime: Capability {
            level: CapabilityLevel::Supported,
            detail: "Nexora records play time on this PC.".into(),
        },
        metadata: Capability {
            level: CapabilityLevel::Unavailable,
            detail: metadata_detail.into(),
        },
    }
}

pub(crate) fn local_descriptor(
    platform: Platform,
    display_name: &str,
    summary: &str,
    install_detail: &str,
    launch_detail: &str,
    metadata_detail: &str,
) -> PlatformDescriptor {
    PlatformDescriptor {
        platform,
        display_name: display_name.into(),
        integration_status: "local_only".into(),
        summary: summary.into(),
        capabilities: local_capabilities(install_detail, launch_detail, metadata_detail),
    }
}

pub(crate) fn discovered_game(
    platform: Platform,
    platform_game_id: String,
    title: String,
    install_dir: &Path,
    executable: Option<PathBuf>,
    launch_uri: Option<String>,
    label: String,
) -> DiscoveredGame {
    DiscoveredGame {
        platform,
        platform_game_id,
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
            platform,
            install_path: install_dir.to_string_lossy().to_string(),
            executable_path: executable.map(|p| p.to_string_lossy().to_string()),
            launch_uri,
            label,
        }),
    }
}

/// Finds the most likely main game executable inside an install folder. It never descends into
/// installer or support folders and ignores helper programs such as uninstallers and redistributables.
pub(crate) fn find_executable(install_dir: &Path, max_depth: usize) -> Option<PathBuf> {
    fn walk(dir: &Path, depth: usize, max_depth: usize, found: &mut Vec<PathBuf>) {
        if depth > max_depth {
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
                    "redist"
                        | "_commonredist"
                        | "directx"
                        | "vcredist"
                        | "support"
                        | "tools"
                        | "__installer"
                        | "easyanticheat"
                        | "battleye"
                ) {
                    walk(&path, depth + 1, max_depth, found);
                }
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("exe"))
                .unwrap_or(false)
                && !["unins", "setup", "vcredist", "redist", "crashhandler", "dxsetup", "dotnet"]
                    .iter()
                    .any(|skip| name.contains(skip))
            {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    walk(install_dir, 0, max_depth, &mut found);
    found.sort_by_key(|p| std::cmp::Reverse(std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)));
    found.into_iter().next()
}

/// True when a folder or config key looks like a raw identifier instead of a game name.
/// Raw identifiers are never shown to the user as titles.
pub(crate) fn looks_like_raw_id(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    let hex_only = trimmed.chars().all(|c| c.is_ascii_hexdigit());
    if hex_only && trimmed.len() >= 16 {
        return true;
    }
    let uuid_shape = trimmed.len() == 36
        && trimmed
            .chars()
            .enumerate()
            .all(|(index, c)| match index {
                8 | 13 | 18 | 23 => c == '-',
                _ => c.is_ascii_hexdigit(),
            });
    if uuid_shape {
        return true;
    }
    // Microsoft Store package family names carry a double underscore suffix.
    if trimmed.len() >= 16 && trimmed.contains("__") {
        return true;
    }
    false
}

/// Turns a folder name into a readable title. Returns `None` for raw identifiers or blank names.
pub(crate) fn title_from_folder(name: &str) -> Option<String> {
    if looks_like_raw_id(name) {
        return None;
    }
    let cleaned = name.replace('_', " ");
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() || looks_like_raw_id(&collapsed) {
        None
    } else {
        Some(collapsed)
    }
}

/// Turns a slug such as `a-short-hike` into `A Short Hike`.
pub(crate) fn humanize_slug(value: &str) -> Option<String> {
    if looks_like_raw_id(value) {
        return None;
    }
    let cleaned = value.replace(['-', '_'], " ");
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() || looks_like_raw_id(&collapsed) {
        return None;
    }
    let titled = collapsed
        .split(' ')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect::<String>(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    Some(titled)
}

pub(crate) fn slugify(value: &str) -> String {
    let slug = value
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>();
    let collapsed = slug.split('-').filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-");
    if collapsed.is_empty() {
        "game".into()
    } else {
        collapsed
    }
}

pub(crate) fn is_safe_uri_component(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !looks_like_raw_id(value)
}

/// Like `is_safe_uri_component`, but allows numeric store IDs used only inside a launch link.
/// The ID is never shown as a title.
pub(crate) fn is_safe_launch_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Case-insensitive string lookup in a JSON object. Launcher configs often change key casing.
pub(crate) fn get_str_ci<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a str> {
    let object = value.as_object()?;
    for key in keys {
        let found = object
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .and_then(|(_, item)| item.as_str());
        if let Some(found) = found {
            let trimmed = found.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

/// Reads a JSON file, or returns `None` for a missing or malformed file. A malformed local file is
/// skipped instead of blocking the rest of the scan.
pub(crate) fn read_json(path: &Path) -> Option<Value> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

pub(crate) fn unique_dirs(candidates: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = std::collections::BTreeSet::new();
    candidates
        .into_iter()
        .filter(|path| path.is_dir())
        .filter(|path| seen.insert(path.clone()))
        .collect()
}

pub(crate) fn env_roots(ctx: &crate::adapters::DiscoveryContext, variable: &str) -> Vec<PathBuf> {
    ctx.env_var(variable)
        .map(std::env::split_paths)
        .map(Iterator::collect)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_identifiers_are_never_shown_as_titles() {
        assert!(looks_like_raw_id("730"));
        assert!(looks_like_raw_id("0123456789ABCDEF0123456789ABCDEF"));
        assert!(looks_like_raw_id("Microsoft.ForzaHorizon5_1.0.0.0_x64__8wekyb3d8bbwe"));
        assert_eq!(title_from_folder("730"), None);
        assert_eq!(title_from_folder("Crysis_3"), Some("Crysis 3".into()));
        assert_eq!(humanize_slug("a-short-hike"), Some("A Short Hike".into()));
    }
}
