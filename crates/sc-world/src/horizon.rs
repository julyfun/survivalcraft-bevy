use crate::terrain::tint_color;
use bevy::math::IVec2;
use sc_core::noise::Geography;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VertexQuality {
    Low,
    Medium,
    High,
    Ultra,
}

impl VertexQuality {
    /// Half-width in cells and finest grid spacing in meters.
    pub fn grid(self) -> (i32, i32) {
        match self {
            Self::Low => (12, 8),
            Self::Medium => (20, 4),
            Self::High => (40, 2),
            Self::Ultra => (80, 1),
        }
    }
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

pub fn sample(geo: &Geography, flat: bool, p: IVec2) -> (f32, [f32; 4]) {
    let [x, z] = p.as_vec2().to_array();
    let settings = geo.continent();
    let sea = settings.ocean_level() as f32;
    let (height, climate) = if flat {
        let height = if geo.flat_shore(x, z) >= 0. {
            settings.terrain_level as f32
        } else {
            1.
        };
        (height, (12, 12))
    } else {
        (geo.height(x, z, geo.shore(x, z)), geo.climate(x, z))
    };
    let (t, h) = climate;
    let color = if height < sea {
        if flat && settings.ocean_block == 92 {
            [0.8, 0.16, 0.02, 1.]
        } else {
            tint_color(18, t, h, sea as i32, true)
        }
    } else if height > 120. && crate::generation::frozen(t, height as i32) {
        [0.72, 0.79, 0.84, 1.]
    } else if (t > 8 && h < 8) || (flat && settings.terrain_block == 7) {
        [0.57, 0.45, 0.26, 1.]
    } else {
        tint_color(8, t, h, height as i32, true)
    };
    // Voxel top faces are at y + 1. Keep overlapping terrain below them.
    (height.max(sea), color)
}
