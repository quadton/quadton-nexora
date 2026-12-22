pub mod amazon;
pub mod battlenet;
pub mod ea;
pub mod epic;
pub mod gog;
pub mod itch;
pub mod local;
pub mod rockstar;
pub mod steam;
pub mod ubisoft;
pub mod unavailable;
pub mod vdf;
pub mod xbox;

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use crate::error::{NexoraError, Result};
use crate::http::{HttpClient, ReqwestHttp};
use crate::models::{DiscoveredGame, Platform, PlatformDescriptor};

use self::amazon::AmazonAdapter;
use self::battlenet::BattlenetAdapter;
use self::ea::EaAdapter;
use self::epic::EpicAdapter;
use self::gog::GogAdapter;
use self::itch::ItchAdapter;
use self::rockstar::RockstarAdapter;
use self::steam::SteamAdapter;
use self::ubisoft::UbisoftAdapter;
use self::unavailable::UnavailableAdapter;
use self::xbox::XboxAdapter;

/// Where an adapter may look. Extra roots make tests and unusual installs work without hardcoding.
#[derive(Debug, Clone)]
pub struct DiscoveryContext {
    pub home_dir: PathBuf,
    pub env: BTreeMap<String, String>,
    pub extra_roots: Vec<PathBuf>,
}

impl DiscoveryContext {
    pub fn from_env() -> Self {
        // Windows environments can carry HOME from a Unix shell and variables with non-Unicode
        // values. Prefer USERPROFILE there and skip unreadable variables instead of panicking.
        let home_dir = if cfg!(windows) {
            std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
        } else {
            std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))
        }
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
        Self {
            home_dir,
            env: std::env::vars_os()
                .filter_map(|(key, value)| {
                    Some((key.into_string().ok()?, value.into_string().ok()?))
                })
                .collect(),
            extra_roots: Vec::new(),
        }
    }

    /// Windows environment variable names are case-insensitive; match them that way on every OS.
    pub fn env_var(&self, key: &str) -> Option<&str> {
        self.env
            .get(key)
            .map(String::as_str)
            .or_else(|| {
                self.env
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case(key))
                    .map(|(_, value)| value.as_str())
            })
    }

    pub fn with_extra_roots(mut self, roots: Vec<PathBuf>) -> Self {
        self.extra_roots = roots;
        self
    }
}

/// Rejects install-relative paths that could escape the installation folder. On Windows this
/// also rejects root-relative (`\foo`) and drive-relative (`C:foo`) paths that `Path::join`
/// would resolve outside the installation directory.
pub(crate) fn is_safe_relative_path(value: &str) -> bool {
    if value.trim().is_empty() || value.contains("..") {
        return false;
    }
    let path = Path::new(value);
    !path.is_absolute()
        && !path.has_root()
        && !path.components().any(|part| matches!(part, Component::Prefix(_)))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedGame {
    pub platform_game_id: String,
    pub title: String,
    pub playtime_minutes: Option<i64>,
    /// Optional cover image URL from the platform. Never overwrites richer local metadata.
    pub cover_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct OwnershipCredentials {
    pub account_id: String,
    pub api_key: String,
}

/// The seam every platform fills. Capabilities and local discovery are separate from ownership:
/// local scanning never implies verified ownership.
pub trait PlatformAdapter: Send + Sync {
    fn descriptor(&self) -> PlatformDescriptor;
    fn scan_local(&self, ctx: &DiscoveryContext) -> Result<Vec<DiscoveredGame>>;
    fn fetch_owned(&self, _credentials: &OwnershipCredentials) -> Result<Vec<OwnedGame>> {
        Err(NexoraError::Unsupported(format!(
            "{} does not offer a public way to check owned games",
            self.descriptor().display_name
        )))
    }
}

pub struct AdapterRegistry {
    adapters: BTreeMap<Platform, Arc<dyn PlatformAdapter>>,
}

impl AdapterRegistry {
    pub fn production() -> Result<Self> {
        let http: Arc<dyn HttpClient> = Arc::new(ReqwestHttp::new()?);
        Ok(Self::with_http(http))
    }

    pub fn with_http(http: Arc<dyn HttpClient>) -> Self {
        let mut registry = Self { adapters: BTreeMap::new() };
        registry.register(Arc::new(SteamAdapter::new(http)));
        registry.register(Arc::new(EpicAdapter));
        registry.register(Arc::new(GogAdapter));
        registry.register(Arc::new(EaAdapter));
        registry.register(Arc::new(UbisoftAdapter));
        registry.register(Arc::new(BattlenetAdapter));
        registry.register(Arc::new(RockstarAdapter));
        registry.register(Arc::new(AmazonAdapter));
        registry.register(Arc::new(ItchAdapter));
        registry.register(Arc::new(XboxAdapter));
        registry.register(Arc::new(UnavailableAdapter::manual()));
        registry
    }

    fn register(&mut self, adapter: Arc<dyn PlatformAdapter>) {
        self.adapters.insert(adapter.descriptor().platform, adapter);
    }

    pub fn get(&self, platform: Platform) -> Result<&dyn PlatformAdapter> {
        self.adapters
            .get(&platform)
            .map(|a| a.as_ref())
            .ok_or_else(|| NexoraError::Unsupported(format!("no adapter for {platform}")))
    }

    pub fn descriptors(&self) -> Vec<PlatformDescriptor> {
        Platform::ALL
            .into_iter()
            .filter_map(|p| self.adapters.get(&p).map(|a| a.descriptor()))
            .collect()
    }
}
