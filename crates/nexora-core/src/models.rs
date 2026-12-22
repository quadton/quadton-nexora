use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{NexoraError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Steam,
    Epic,
    Gog,
    Xbox,
    Ubisoft,
    Ea,
    Battlenet,
    Rockstar,
    Amazon,
    Itch,
    Manual,
}

impl Platform {
    pub const ALL: [Platform; 11] = [
        Platform::Steam,
        Platform::Epic,
        Platform::Gog,
        Platform::Xbox,
        Platform::Ubisoft,
        Platform::Ea,
        Platform::Battlenet,
        Platform::Rockstar,
        Platform::Amazon,
        Platform::Itch,
        Platform::Manual,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Steam => "steam",
            Self::Epic => "epic",
            Self::Gog => "gog",
            Self::Xbox => "xbox",
            Self::Ubisoft => "ubisoft",
            Self::Ea => "ea",
            Self::Battlenet => "battlenet",
            Self::Rockstar => "rockstar",
            Self::Amazon => "amazon",
            Self::Itch => "itch",
            Self::Manual => "manual",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Steam => "Steam",
            Self::Epic => "Epic Games",
            Self::Gog => "GOG",
            Self::Xbox => "Xbox app / Microsoft Store",
            Self::Ubisoft => "Ubisoft Connect",
            Self::Ea => "EA app",
            Self::Battlenet => "Battle.net",
            Self::Rockstar => "Rockstar Games Launcher",
            Self::Amazon => "Amazon Games",
            Self::Itch => "itch.io",
            Self::Manual => "Manual entry",
        }
    }
}

impl fmt::Display for Platform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Platform {
    type Err = NexoraError;

    fn from_str(value: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|p| p.as_str() == value)
            .ok_or_else(|| NexoraError::Validation(format!("unknown platform: {value}")))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BacklogStatus {
    WantToPlay,
    Playing,
    Paused,
    Completed,
    Abandoned,
    HundredPercent,
}

impl BacklogStatus {
    pub const ALL: [BacklogStatus; 6] = [
        BacklogStatus::WantToPlay,
        BacklogStatus::Playing,
        BacklogStatus::Paused,
        BacklogStatus::Completed,
        BacklogStatus::Abandoned,
        BacklogStatus::HundredPercent,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::WantToPlay => "want_to_play",
            Self::Playing => "playing",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Abandoned => "abandoned",
            Self::HundredPercent => "hundred_percent",
        }
    }

    pub fn is_finished(self) -> bool {
        matches!(self, Self::Completed | Self::HundredPercent | Self::Abandoned)
    }
}

impl fmt::Display for BacklogStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for BacklogStatus {
    type Err = NexoraError;

    fn from_str(value: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|s| s.as_str() == value)
            .ok_or_else(|| NexoraError::Validation(format!("unknown backlog status: {value}")))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchMethod {
    PlatformUri,
    DirectExecutable,
}

impl LaunchMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PlatformUri => "platform_uri",
            Self::DirectExecutable => "direct_executable",
        }
    }
}

impl FromStr for LaunchMethod {
    type Err = NexoraError;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "platform_uri" => Ok(Self::PlatformUri),
            "direct_executable" => Ok(Self::DirectExecutable),
            other => Err(NexoraError::Validation(format!("unknown launch method: {other}"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityLevel {
    /// Implemented and exercised by automated tests; real-account verification may still be pending.
    Supported,
    /// Available through an official platform API after the user supplies credentials.
    RequiresCredentials,
    /// The platform does not expose a supported public interface for this capability.
    Unavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Capability {
    pub level: CapabilityLevel,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityMatrix {
    pub authentication: Capability,
    pub ownership_verification: Capability,
    pub library_retrieval: Capability,
    pub installation_detection: Capability,
    pub launching: Capability,
    pub achievements: Capability,
    pub playtime: Capability,
    pub metadata: Capability,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlatformDescriptor {
    pub platform: Platform,
    pub display_name: String,
    /// `available`, `local_only`, or `planned`. This never claims more than the adapter implements.
    pub integration_status: String,
    pub summary: String,
    pub capabilities: CapabilityMatrix,
}

pub fn capability(level: CapabilityLevel, detail: &str) -> Capability {
    Capability { level, detail: detail.to_string() }
}

fn cap(level: CapabilityLevel, detail: &str) -> Capability {
    capability(level, detail)
}

impl CapabilityMatrix {
    pub fn none(reason: &str) -> Self {
        Self {
            authentication: cap(CapabilityLevel::Unavailable, reason),
            ownership_verification: cap(CapabilityLevel::Unavailable, reason),
            library_retrieval: cap(CapabilityLevel::Unavailable, reason),
            installation_detection: cap(CapabilityLevel::Unavailable, reason),
            launching: cap(CapabilityLevel::Unavailable, reason),
            achievements: cap(CapabilityLevel::Unavailable, reason),
            playtime: cap(CapabilityLevel::Unavailable, reason),
            metadata: cap(CapabilityLevel::Unavailable, reason),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlatformPresence {
    pub platform: Platform,
    pub ownership_verified: bool,
    pub installed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GameSummary {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub release_date: Option<String>,
    pub genres: Vec<String>,
    pub cover_url: Option<String>,
    pub hero_url: Option<String>,
    pub accent_color: Option<String>,
    pub platforms: Vec<PlatformPresence>,
    pub favorite: bool,
    pub installed: bool,
    pub ownership_verified: bool,
    pub total_playtime_seconds: i64,
    pub last_played_at: Option<String>,
    pub backlog_status: Option<BacklogStatus>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Installation {
    pub id: String,
    pub game_id: String,
    pub platform: Platform,
    pub source_identity_id: Option<String>,
    pub install_path: String,
    pub executable_path: Option<String>,
    pub launch_uri: Option<String>,
    pub label: String,
    pub is_primary: bool,
    pub status: String,
    pub detected_at: String,
    pub last_seen_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LaunchProfile {
    pub id: String,
    pub game_id: String,
    pub installation_id: Option<String>,
    pub name: String,
    pub launch_method: LaunchMethod,
    pub arguments: Vec<String>,
    pub is_default: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GameDetail {
    #[serde(flatten)]
    pub game: GameSummary,
    pub installations: Vec<Installation>,
    pub launch_profiles: Vec<LaunchProfile>,
    pub tags: Vec<Tag>,
    pub collection_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub id: String,
    pub name: String,
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub color: Option<String>,
    pub game_ids: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlaySession {
    pub id: String,
    pub game_id: String,
    pub game_title: String,
    pub installation_id: Option<String>,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub duration_seconds: i64,
    pub detection_source: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DailyPlaytime {
    pub day: String,
    pub seconds: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TopGamePlaytime {
    pub game_id: String,
    pub title: String,
    pub cover_url: Option<String>,
    pub seconds: i64,
    pub sessions: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlaytimeSummary {
    pub total_seconds: i64,
    pub today_seconds: i64,
    pub week_seconds: i64,
    pub month_seconds: i64,
    pub tracked_sessions: i64,
    pub average_session_seconds: i64,
    pub longest_session_seconds: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlaytimeReport {
    pub summary: PlaytimeSummary,
    /// Last 30 days, oldest first.
    pub daily: Vec<DailyPlaytime>,
    pub top_games: Vec<TopGamePlaytime>,
    pub recent_sessions: Vec<PlaySession>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BacklogItem {
    pub game_id: String,
    pub title: String,
    pub cover_url: Option<String>,
    pub accent_color: Option<String>,
    pub status: BacklogStatus,
    pub progress_percent: i64,
    pub notes: Option<String>,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub updated_at: String,
    pub total_playtime_seconds: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BacklogStats {
    pub total: i64,
    pub active: i64,
    pub finished: i64,
    pub by_status: std::collections::BTreeMap<String, i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BacklogOverview {
    pub items: Vec<BacklogItem>,
    pub stats: BacklogStats,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WishlistItem {
    pub game_id: String,
    pub title: String,
    pub store_url: Option<String>,
    pub target_price_cents: Option<i64>,
    pub currency: String,
    pub notes: Option<String>,
    pub release_notify: bool,
    pub added_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AvatarPreview {
    pub id: String,
    pub name: String,
    pub updated_at: String,
}

/// Data produced by a platform adapter for one game identity.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredGame {
    pub platform: Platform,
    pub platform_game_id: String,
    pub title: String,
    pub description: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub release_date: Option<String>,
    pub genres: Vec<String>,
    pub cover_url: Option<String>,
    pub hero_url: Option<String>,
    pub accent_color: Option<String>,
    pub installation: Option<DetectedInstallation>,
}

/// Verified ownership comes only from an official API response or an explicit, labeled assertion.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VerifiedOwnership {
    pub platform: Platform,
    pub external_account_id: String,
    pub platform_game_ids: Vec<String>,
    pub verification_method: String,
    pub verified_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DetectedInstallation {
    pub platform: Platform,
    pub install_path: String,
    pub executable_path: Option<String>,
    pub launch_uri: Option<String>,
    pub label: String,
}

/// Filters are ANDed. `None` means no restriction.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryFilter {
    pub query: Option<String>,
    pub platform: Option<Platform>,
    /// `all`, `installed`, or `owned` (verified ownership).
    pub presence: Option<String>,
    pub genre: Option<String>,
    pub favorite: Option<bool>,
    pub collection_id: Option<String>,
    pub tag_id: Option<String>,
    /// `title`, `recent`, `playtime`, `release`, `added`.
    pub sort: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub platform: Platform,
    pub discovered: usize,
    pub installations: usize,
    pub scanned_roots: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OwnershipReport {
    pub platform: Platform,
    pub verified_owned: usize,
    pub newly_linked: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlatformPlaytime {
    pub platform: String,
    pub platform_game_id: String,
    pub playtime_minutes: i64,
    pub fetched_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LaunchOutcome {
    pub game_id: String,
    pub installation_id: String,
    pub profile_id: Option<String>,
    pub method: LaunchMethod,
    pub display_command: String,
    pub launched_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CachedAccount {
    pub user_id: String,
    pub email: String,
    pub display_name: String,
    pub cached_at: String,
}

pub(crate) fn parse_dt(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value)
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|_| DateTime::<Utc>::from_timestamp(0, 0).expect("epoch is valid"))
}

pub(crate) fn rfc3339(dt: DateTime<Utc>) -> String {
    dt.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub(crate) fn normalize_title(title: &str) -> String {
    let lowercase = title.to_lowercase();
    let cleaned: String = lowercase
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}
