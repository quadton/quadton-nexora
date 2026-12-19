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
            Platform::Xbox => "Xbox and Microsoft Store library access requires an Xbox Live authentication flow that this release does not implement.",
            Platform::Ubisoft => "Ubisoft Connect does not expose a supported public library or ownership API for third-party clients.",
            Platform::Ea => "EA app does not expose a supported public library or ownership API for third-party clients.",
            Platform::Battlenet => "Battle.net does not expose a supported public library or ownership API for third-party clients.",
            _ => "No supported integration is available.",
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
                summary: "Add a game you already own by hand. Manual entries never claim verified ownership.".into(),
                capabilities: CapabilityMatrix {
                    authentication: crate::models::Capability { level: CapabilityLevel::Unavailable, detail: "Not applicable.".into() },
                    ownership_verification: crate::models::Capability { level: CapabilityLevel::Unavailable, detail: "Manual entries are user-asserted and are never labeled verified.".into() },
                    library_retrieval: crate::models::Capability { level: CapabilityLevel::Unavailable, detail: "No automatic retrieval.".into() },
                    installation_detection: crate::models::Capability { level: CapabilityLevel::Unavailable, detail: "The user supplies the installation path.".into() },
                    launching: crate::models::Capability { level: CapabilityLevel::Supported, detail: "Direct executable launch for registered paths.".into() },
                    achievements: crate::models::Capability { level: CapabilityLevel::Unavailable, detail: "Not provided.".into() },
                    playtime: crate::models::Capability { level: CapabilityLevel::Supported, detail: "Nexora records detected local play sessions.".into() },
                    metadata: crate::models::Capability { level: CapabilityLevel::Unavailable, detail: "Only user-entered fields are stored.".into() },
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
