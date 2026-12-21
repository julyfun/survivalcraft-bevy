use crate::{
    generation,
    terrain::{Chunk, pack_climate},
};
use bevy::math::IVec2;
use sc_core::noise::Geography;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct TileKey {
    pub tile_xz: IVec2,
    pub step: u16,
}

impl TileKey {
    pub fn at(point: IVec2, step: u16) -> Self {
        let width = 16 * i32::from(step);
        Self {
            tile_xz: point.div_euclid(IVec2::splat(width)),
            step,
        }
    }

    pub fn valid(self) -> bool {
        self.step.is_power_of_two()
            && self.step <= 512
            && self
                .tile_xz
                .to_array()
                .into_iter()
                .all(|v| v.checked_mul(16 * i32::from(self.step)).is_some())
    }

    pub fn origin(self) -> IVec2 {
        self.tile_xz * (16 * i32::from(self.step))
    }
}

pub const MAX_LAYERS: usize = 4;

#[derive(Debug)]
pub struct Tile {
    pub key: TileKey,
    pub revision: u64,
    pub samples: Samples,
}

impl Tile {
    pub const SINGLE_BYTES: usize = 19 + 256 * 8;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Column {
    start: u16,
    climate: u8,
    flags: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Interval {
    bottom: u16,
    top: u16,
    block_value: u32,
}

#[derive(Clone, Debug)]
pub struct Samples {
    columns: [Column; 256],
    intervals: Vec<Interval>,
}

impl Default for Samples {
    fn default() -> Self {
        Self {
            columns: [Column::default(); 256],
            intervals: Vec::with_capacity(256),
        }
    }
}

impl PartialEq for Samples {
    fn eq(&self, other: &Self) -> bool {
        (0..256).all(|i| self.header(i) == other.header(i) && self.layers(i).eq(other.layers(i)))
    }
}

pub(crate) fn solid(id: u16) -> bool {
    !matches!(id, 0 | 61) && !crate::raycast::cross(id)
}

fn material_group(id: u16) -> (bool, bool) {
    (
        crate::block_properties::is_leaf(u32::from(id)),
        crate::block_properties::wood_bark_tile(id).is_some(),
    )
}

impl Samples {
    // Count (3 bits), snow per interval (4), explicit lowest bottom (1).
    pub(crate) fn header(&self, i: usize) -> [u8; 2] {
        let c = self.columns[i];
        [c.climate, c.flags]
    }

    /// Append once per column, highest first. Offsets follow chunk traversal order.
    pub fn insert(&mut self, i: usize, climate: u8, layers: &[(u16, Sample)]) {
        assert!(layers.len() <= MAX_LAYERS && self.columns[i].flags == 0);
        let start = self.intervals.len() as u16;
        let mut flags = layers.len() as u8;
        if layers.last().is_some_and(|&(bottom, _)| bottom != 0) {
            flags |= 128;
        }
        for (n, &(bottom, s)) in layers.iter().enumerate() {
            flags |= (s.cover as u8) << (3 + n);
            self.intervals.push(Interval {
                bottom,
                top: s.height,
                block_value: s.block_value,
            });
        }
        self.columns[i] = Column {
            start,
            climate,
            flags,
        };
    }

    pub fn layers(&self, i: usize) -> impl ExactSizeIterator<Item = (u16, Sample)> + '_ {
        let Column {
            start,
            climate,
            flags,
        } = self.columns[i];
        self.intervals[start as usize..][..usize::from(flags & 7)]
            .iter()
            .enumerate()
            .map(move |(n, layer)| {
                (
                    layer.bottom,
                    Sample {
                        height: layer.top,
                        block_value: layer.block_value,
                        climate,
                        cover: Cover::from_flags(flags, n),
                    },
                )
            })
    }

    pub fn extract(&mut self, i: usize, chunk: &Chunk, p: IVec2) {
        let [x, z] = (p & IVec2::splat(15)).to_array();
        let climate = pack_climate(chunk.climate[(x + 16 * z) as usize]);
        let mut layers = [(0u16, Sample::default()); MAX_LAYERS + 1];
        let mut count: usize = 0;
        let mut previous = 0;
        // Wall-mounted ivy has no volume and must not replace its support.
        let occupies = |id| id != 197 && solid(id);
        for sy in chunk.cells.matching(occupies).rev() {
            for (dy, id) in chunk.section_column(sy, x, z).into_iter().enumerate().rev() {
                if !occupies(id) {
                    continue;
                }
                let y = sy as u16 * 16 + dy as u16;
                if count > 0
                    && layers[count - 1].0 == y + 1
                    && (id == previous || material_group(id) == material_group(previous))
                {
                    layers[count - 1].0 = y;
                } else {
                    let top = i32::from(y);
                    let cover = if chunk.id(x, top + 1, z) == 61 {
                        Cover::Snow
                    } else {
                        Cover::None
                    };
                    layers[count] = (
                        y,
                        Sample {
                            height: y,
                            block_value: chunk.value(x, top, z),
                            climate,
                            cover,
                        },
                    );
                    count += 1;
                    if count > MAX_LAYERS {
                        // Keep the skyline and the current base. Prefer higher runs on ties.
                        let thickness = |n: usize| layers[n].1.height - layers[n].0;
                        let mut drop = 1;
                        for n in 2..MAX_LAYERS {
                            if thickness(n) <= thickness(drop) {
                                drop = n;
                            }
                        }
                        layers.copy_within(drop + 1..count, drop);
                        count -= 1;
                    }
                }
                previous = id;
            }
        }
        self.insert(i, climate, &layers[..count]);
    }

    pub fn top(&self, i: usize) -> Option<Sample> {
        self.layers(i).next().map(|(_, s)| s)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Cover {
    #[default]
    None = 0,
    Snow = 1,
}

impl Cover {
    pub(crate) fn from_flags(flags: u8, n: usize) -> Self {
        if flags & (8 << n) != 0 {
            Self::Snow
        } else {
            Self::None
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Sample {
    pub block_value: u32,
    pub height: u16,
    pub climate: u8,
    pub cover: Cover,
}

const _: () = assert!(size_of::<Sample>() == 8);

impl Sample {
    pub fn top_value(self) -> u32 {
        match self.cover {
            Cover::Snow => 61,
            Cover::None => self.block_value,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HorizonQuality {
    Low,
    Medium,
    High,
    Ultra,
}

impl HorizonQuality {
    pub const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Ultra];

    /// Subscription half-width and finest sampling interval in meters.
    pub fn live_grid(self) -> (i32, i32) {
        match self {
            Self::Low => (12, 8),
            Self::Medium => (20, 4),
            Self::High => (40, 2),
            Self::Ultra => (80, 1),
        }
    }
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
pub struct LiveSettings {
    pub enabled: bool,
    pub distance: LiveDistance,
    pub quality: HorizonQuality,
}

pub const MOBILE_OR_WEB: bool = cfg!(any(
    target_os = "android",
    target_os = "ios",
    target_arch = "wasm32"
));

impl Default for LiveSettings {
    fn default() -> Self {
        let (distance, quality) = if MOBILE_OR_WEB {
            (LiveDistance::M1024, HorizonQuality::Low)
        } else {
            (LiveDistance::M2048, HorizonQuality::Medium)
        };
        Self {
            enabled: true,
            distance,
            quality,
        }
    }
}

impl LiveSettings {
    pub fn limited_to(mut self, live_m: u16) -> Self {
        let limit = live_m.min(self.distance as u16);
        if let Some(distance) = LiveDistance::ALL.into_iter().rfind(|&d| d as u16 <= limit) {
            self.distance = distance;
        } else {
            self.enabled = false;
        }
        self
    }

    pub fn steps(self) -> impl Iterator<Item = u16> {
        let (half, first) = self.quality.live_grid();
        std::iter::successors(self.enabled.then_some(first as u16), move |&step| {
            ((half - 1) * i32::from(step) < self.distance as i32).then_some(step * 2)
        })
    }

    // Include the snapped ring for every eye position in this player chunk.
    fn bounds(self, center: IVec2, step: u16) -> (IVec2, IVec2) {
        let margin = IVec2::splat((self.quality.live_grid().0 + 1) * i32::from(step));
        let start = center * 16;
        (
            TileKey::at(start - margin, step).tile_xz,
            TileKey::at(start + IVec2::splat(15) + margin, step).tile_xz,
        )
    }

    /// Finest subscribed layer covering the inclusive range of column origins.
    pub fn covering_step(self, center: IVec2, min: IVec2, max: IVec2) -> Option<u16> {
        self.steps().find(|&step| {
            let (lo, hi) = self.bounds(center, step);
            TileKey::at(min, step).tile_xz.cmpge(lo).all()
                && TileKey::at(max, step).tile_xz.cmple(hi).all()
        })
    }

    pub fn contains(self, center: IVec2, key: TileKey) -> bool {
        if !self.steps().any(|s| s == key.step) {
            return false;
        }
        let (lo, hi) = self.bounds(center, key.step);
        key.tile_xz.cmpge(lo).all() && key.tile_xz.cmple(hi).all()
    }

    pub fn tiles(self, center: IVec2) -> impl Iterator<Item = TileKey> {
        self.steps().flat_map(move |step| {
            let (lo, hi) = self.bounds(center, step);
            (lo.y..=hi.y).flat_map(move |z| {
                (lo.x..=hi.x).map(move |x| TileKey {
                    tile_xz: IVec2::new(x, z),
                    step,
                })
            })
        })
    }
}

pub fn sample(geo: &Geography, flat: bool, p: IVec2) -> Sample {
    sample_with_footprint(geo, flat, p, None)
}

// Follow the vertical density lattice down to its first solid interval.
fn surface(x: f32, z: f32, height: f32, ridge: f32) -> (f32, f32) {
    let density = generation::density_column(x, z, height, ridge);
    let mut y = (height.max(55.) / 8.).floor() * 8.;
    let mut above = height - (y + 8.);
    loop {
        let d = density(y);
        if d >= 0. {
            let slope = (d - above) / 8.;
            let offset = d / slope;
            return (y + offset, offset.fract() * slope);
        }
        above = d;
        y -= 8.;
    }
}

pub fn sample_with_footprint(geo: &Geography, flat: bool, p: IVec2, step: Option<i32>) -> Sample {
    let [x, z] = p.as_vec2().to_array();
    let settings = geo.continent();
    let sea = settings.ocean_level() as f32;
    if flat {
        let height = if geo.flat_shore(x, z) >= 0. {
            settings.terrain_level as f32
        } else {
            1.
        };
        return Sample {
            height: height.max(sea) as u16,
            block_value: if height < sea {
                settings.ocean_block
            } else {
                settings.terrain_block
            } as u32,
            climate: pack_climate(generation::flat_climate(settings)),
            cover: Cover::None,
        };
    }
    let shore = geo.shore(x, z);
    let (height, ridge) = geo.height_and_ridge(x, z, shore);
    let (mut height, density) = match step {
        Some(_) => surface(x, z, height, ridge),
        None => (height, 0.),
    };
    // Filter only coarse land footprints, keeping the water plane intact.
    if let Some(step) = step
        && step >= 16
        && height > sea
    {
        let r = step as f32 * 0.25;
        let tap = |x, z| geo.height(x, z, geo.shore(x, z)).max(sea);
        height =
            height * 0.5 + (tap(x - r, z) + tap(x + r, z) + tap(x, z - r) + tap(x, z + r)) * 0.125;
    }
    let climate @ (temp, humidity) = geo.climate(x, z);
    let (block_value, cover) = if height < sea {
        (18, Cover::None)
    } else {
        let high = height as i32;
        let sandy = generation::sandy(climate, ridge, || shore);
        let ground = if generation::cover_depth(high, ridge, humidity).1 == 0 {
            generation::rock_layer(sandy, ridge, humidity)(density)
        } else if sandy {
            generation::sand_cover(temp)
        } else {
            8
        };
        let cover = if generation::frozen(temp, high) && crate::decoration::supports_snow(ground) {
            Cover::Snow
        } else {
            Cover::None
        };
        (ground, cover)
    };
    Sample {
        height: height.max(sea) as u16,
        block_value: u32::from(block_value),
        climate: pack_climate(climate),
        cover,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_distance_rounds_down_within_world_limits() {
        let mut world = LiveSettings {
            enabled: true,
            quality: HorizonQuality::Ultra,
            distance: LiveDistance::M2048,
        };
        assert!(!world.limited_to(511).enabled);
        assert_eq!(world.limited_to(512).distance, LiveDistance::M512);
        assert_eq!(world.limited_to(2047).distance, LiveDistance::M1024);
        assert_eq!(world.limited_to(u16::MAX), world);
        world.enabled = false;
        assert!(!world.limited_to(1024).enabled);
    }

    #[test]
    fn predicted_snow_keeps_its_ground() {
        let geo = Geography::new(
            1,
            sc_core::noise::Continent {
                temperature: -16.,
                ..Default::default()
            },
        );
        for step in [None, Some(4)] {
            let snow = (0..512)
                .step_by(16)
                .map(|x| sample_with_footprint(&geo, false, IVec2::splat(x), step))
                .find(|s| s.cover == Cover::Snow)
                .unwrap();
            assert_eq!(snow.top_value(), 61);
            assert!(matches!(snow.block_value, 3 | 4 | 6 | 7 | 8 | 67));
        }
    }

    #[test]
    fn detail_tracks_solid_columns_and_filters_only_coarse_land() {
        let geo = Geography::new(1, Default::default());
        let mut filtered = false;
        for k in [IVec2::ZERO, IVec2::splat(32), IVec2::new(10, 20)] {
            let chunk = generation::continent_through_pass(&geo, 1, k, 2);
            for x in (0..16).step_by(4) {
                for z in (0..16).step_by(4) {
                    let p = k * 16 + IVec2::new(x, z);
                    let at = |step| sample_with_footprint(&geo, false, p, Some(step));
                    let fine = at(4);
                    let top = (0..generation::GENERATION_HEIGHT)
                        .rev()
                        .find(|&y| chunk.id(x, y, z) != 0)
                        .unwrap();
                    assert_eq!(fine.height as i32, top);
                    assert_eq!(fine.height, at(8).height);
                    let coarse = at(16);
                    if fine.block_value == 18 {
                        assert_eq!(fine.height, coarse.height);
                    }
                    filtered |= fine.height != coarse.height;
                    assert_eq!(
                        sample(&geo, true, p),
                        sample_with_footprint(&geo, true, p, Some(16))
                    );
                }
            }
        }
        assert!(filtered);
    }
}
