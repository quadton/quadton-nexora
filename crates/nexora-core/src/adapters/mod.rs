pub mod epic;
pub mod gog;
pub mod steam;
pub mod unavailable;
pub mod vdf;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use crate::error::{NexoraError, Result};
use crate::http::{HttpClient, ReqwestHttp};
use crate::models::{DiscoveredGame, Platform, PlatformDescriptor};

use self::epic::EpicAdapter;
use self::gog::GogAdapter;
use self::steam::SteamAdapter;
use self::unavailable::UnavailableAdapter;

/// Where an adapter may look. Extra roots make tests and unusual installs work without hardcoding.
#[derive(Debug, Clone)]
pub struct DiscoveryContext {
    pub home_dir: PathBuf,
    pub env: BTreeMap<String, String>,
    pub extra_roots: Vec<PathBuf>,
}

impl DiscoveryContext {
    pub fn from_env() -> Self {
        let home_dir = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        Self {
            home_dir,
            env: std::env::vars().collect(),
            extra_roots: Vec::new(),
        }
    }

    pub fn with_extra_roots(mut self, roots: Vec<PathBuf>) -> Self {
        self.extra_roots = roots;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedGame {
    pub platform_game_id: String,
    pub title: String,
    pub playtime_minutes: Option<i64>,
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
            "{} does not expose a supported ownership API",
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
        for platform in [Platform::Xbox, Platform::Ubisoft, Platform::Ea, Platform::Battlenet] {
            registry.register(Arc::new(UnavailableAdapter::new(platform)));
        }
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
