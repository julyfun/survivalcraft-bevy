use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VertexQuality {
    Low,
    Medium,
    High,
    Ultra,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeedDistance {
    M2432 = 2432,
    M4864 = 4864,
    M9728 = 9728,
    M19456 = 19456,
}

impl SeedDistance {
    pub const ALL: [Self; 4] = [Self::M2432, Self::M4864, Self::M9728, Self::M19456];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LiveDistance {
    M512 = 512,
    M1024 = 1024,
    M2048 = 2048,
    M4096 = 4096,
}

impl LiveDistance {
    pub const ALL: [Self; 4] = [Self::M512, Self::M1024, Self::M2048, Self::M4096];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HorizonSettings<D> {
    pub enabled: bool,
    pub distance: D,
    pub quality: VertexQuality,
}

const MOBILE_OR_WEB: bool = cfg!(any(
    target_os = "android",
    target_os = "ios",
    target_arch = "wasm32"
));

impl<D> HorizonSettings<D> {
    fn initial(compact: D, desktop: D) -> Self {
        let (distance, quality) = if MOBILE_OR_WEB {
            (compact, VertexQuality::Low)
        } else {
            (desktop, VertexQuality::Medium)
        };
        Self {
            enabled: true,
            distance,
            quality,
        }
    }
}

impl Default for HorizonSettings<SeedDistance> {
    fn default() -> Self {
        Self::initial(SeedDistance::M4864, SeedDistance::M19456)
    }
}

impl Default for HorizonSettings<LiveDistance> {
    fn default() -> Self {
        Self::initial(LiveDistance::M1024, LiveDistance::M2048)
    }
}
