use crate::adapters::{DiscoveryContext, PlatformAdapter};
use crate::error::{NexoraError, Result};
use crate::models::{CapabilityLevel, CapabilityMatrix, DiscoveredGame, Platform, PlatformDescriptor};

/// An adapter whose platform currently lacks a supported, public integration path.
///
/// It exists so the capability matrix is visible to users and so adding a real adapter later
/// does not change the registry or library seams. It never fabricates ownership or installs.
pub struct UnavailableAdapter {
    descriptor: PlatformDescriptor,
}

impl UnavailableAdapter {
    pub fn new(platform: Platform) -> Self {
        let detail = match platform {
            Platform::Xbox => "Xbox and Microsoft Store support needs a sign-in method that this version does not have yet.",
            Platform::Ubisoft => "Ubisoft Connect does not offer a public way for other apps to see your library or check owned games.",
            Platform::Ea => "EA app does not offer a public way for other apps to see your library or check owned games.",
            Platform::Battlenet => "Battle.net does not offer a public way for other apps to see your library or check owned games.",
            _ => "This platform is not supported yet.",
        };
        Self {
            descriptor: PlatformDescriptor {
                platform,
                display_name: platform.display_name().to_string(),
                integration_status: "planned".into(),
                summary: detail.to_string(),
                capabilities: CapabilityMatrix::none(detail),
            },
        }
    }

    pub fn manual() -> Self {
        Self {
            descriptor: PlatformDescriptor {
                platform: Platform::Manual,
                display_name: "Manual entry".into(),
                integration_status: "local_only".into(),
                summary: "Add a game you already own by hand. Hand-added games are never marked as verified.".into(),
                capabilities: CapabilityMatrix {
                    authentication: crate::models::Capability { level: CapabilityLevel::Unavailable, detail: "Not applicable.".into() },
                    ownership_verification: crate::models::Capability { level: CapabilityLevel::Unavailable, detail: "Hand-added games are never marked as verified.".into() },
                    library_retrieval: crate::models::Capability { level: CapabilityLevel::Unavailable, detail: "No automatic lookup.".into() },
                    installation_detection: crate::models::Capability { level: CapabilityLevel::Unavailable, detail: "You enter the game folder.".into() },
                    launching: crate::models::Capability { level: CapabilityLevel::Supported, detail: "Starts the game file you entered.".into() },
                    achievements: crate::models::Capability { level: CapabilityLevel::Unavailable, detail: "Not provided.".into() },
                    playtime: crate::models::Capability { level: CapabilityLevel::Supported, detail: "Nexora records play time on this PC.".into() },
                    metadata: crate::models::Capability { level: CapabilityLevel::Unavailable, detail: "Only the details you enter are saved.".into() },
                },
            },
        }
    }
}

impl PlatformAdapter for UnavailableAdapter {
    fn descriptor(&self) -> PlatformDescriptor {
        self.descriptor.clone()
    }

    fn scan_local(&self, _ctx: &DiscoveryContext) -> Result<Vec<DiscoveredGame>> {
        if self.descriptor.platform == Platform::Manual {
            return Ok(Vec::new());
        }
        Err(NexoraError::Unsupported(self.descriptor.summary.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planned_platforms_report_unavailable_and_do_not_scan() {
        let adapter = UnavailableAdapter::new(Platform::Battlenet);
        assert_eq!(adapter.descriptor().integration_status, "planned");
        assert_eq!(adapter.descriptor().capabilities.ownership_verification.level, CapabilityLevel::Unavailable);
        let ctx = DiscoveryContext {
            home_dir: std::env::temp_dir(),
            env: Default::default(),
            extra_roots: vec![],
        };
        assert!(matches!(adapter.scan_local(&ctx), Err(NexoraError::Unsupported(_))));
    }
}
