use crate::{
    generation,
    terrain::{Chunk, pack_climate},
};
use bevy::math::IVec2;
use sc_core::noise::Geography;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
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
            && self.step <= 2048
            && self
                .tile_xz
                .to_array()
                .into_iter()
                .all(|v| v.checked_mul(16 * i32::from(self.step)).is_some())
    }

    // The snapshot center is a chunk coordinate. Both edges must fit the square.
    pub fn allowed(self, center: IVec2, meters: u16) -> bool {
        let radius = i64::from(meters) / 16;
        let width = i64::from(self.step);
        self.valid()
            && self
                .tile_xz
                .to_array()
                .into_iter()
                .zip(center.to_array())
                .all(|(x, c)| {
                    let start = i64::from(x) * width - i64::from(c);
                    start >= -radius && start + width <= radius
                })
    }

    pub fn parent(self) -> Self {
        Self::at(self.origin(), self.step * 2)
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
    known: [u64; 4],
    columns: [Column; 256],
    intervals: Vec<Interval>,
}

impl Default for Samples {
    fn default() -> Self {
        Self {
            known: [0; 4],
            columns: [Column::default(); 256],
            intervals: Vec::with_capacity(256),
        }
    }
}

impl PartialEq for Samples {
    fn eq(&self, other: &Self) -> bool {
        self.known == other.known
            && (0..256)
                .all(|i| self.header(i) == other.header(i) && self.layers(i).eq(other.layers(i)))
    }
}

pub(crate) fn solid(id: u16) -> bool {
    !matches!(id, 0 | 61) && !crate::raycast::cross(id)
}

#[derive(PartialEq, Eq)]
enum Material {
    Other,
    Leaf,
    Wood,
}

fn material_group(value: u32) -> Material {
    if crate::block_properties::is_leaf(value) {
        Material::Leaf
    } else if crate::block_properties::wood_bark_tile((value & 1023) as u16).is_some() {
        Material::Wood
    } else {
        Material::Other
    }
}

type Run = (u16, Sample);

#[derive(Default)]
struct Runs {
    data: [Run; MAX_LAYERS + 1],
    len: usize,
}

impl Runs {
    fn push(&mut self, bottom: u16, mut sample: Sample) {
        if let Some(last) = self.data[..self.len].last_mut() {
            let top = sample.height + 1;
            if last.0 == top && last.1.block_value == sample.block_value {
                last.0 = bottom;
                return;
            }
            // Close short canopy gaps while keeping bark distinct from foliage.
            if last.0 <= top + 2 {
                let upper = material_group(last.1.block_value);
                let lower = material_group(sample.block_value);
                if upper != Material::Other && lower != Material::Other {
                    if upper == lower {
                        last.0 = bottom;
                        return;
                    }
                    last.0 = top;
                }
            }
            if last.0 == top {
                sample.cover = Cover::None;
            }
        }
        self.data[self.len] = (bottom, sample);
        self.len += 1;
        if self.len > MAX_LAYERS {
            // Keep the skyline and base. On ties discard the lower middle run.
            let mut drop = 1;
            let thickness = |n: usize| self.data[n].1.height - self.data[n].0;
            for n in 1..MAX_LAYERS {
                // Prefer losing an internal tree boundary to cutting a hole in the trunk.
                let [above, middle, below] = [n - 1, n, n + 1].map(|i| self.data[i]);
                if above.0 == middle.1.height + 1
                    && middle.0 == below.1.height + 1
                    && [above, middle, below]
                        .iter()
                        .all(|(_, s)| material_group(s.block_value) != Material::Other)
                {
                    self.data[n - 1].0 = below.0;
                    self.data.copy_within(n + 2..self.len, n);
                    self.len -= 2;
                    return;
                }
                if thickness(n) <= thickness(drop) {
                    drop = n;
                }
            }
            self.data.copy_within(drop + 1..self.len, drop);
            self.len -= 1;
        }
    }

    fn slice(&self) -> &[Run] {
        &self.data[..self.len]
    }
}

impl Samples {
    pub fn known(&self, i: usize) -> bool {
        self.known[i / 64] & (1 << (i % 64)) != 0
    }

    pub fn complete(&self) -> bool {
        self.known == [u64::MAX; 4]
    }

    pub fn from_chunk(chunk: &Chunk) -> Self {
        let mut samples = Self::default();
        if chunk.complete() {
            for i in 0..256 {
                samples.extract(i, chunk);
            }
        }
        samples
    }

    // Each aligned child supplies one quadrant. Missing children leave the other
    // quadrants intact, including the distinction between unknown and empty.
    pub fn updated<'a>(
        &self,
        parent: TileKey,
        children: impl IntoIterator<Item = &'a Tile>,
    ) -> Option<Self> {
        let mut quadrants = [None; 4];
        for child in children {
            assert_eq!(child.key.parent(), parent);
            let p = child.key.tile_xz - parent.tile_xz * 2;
            quadrants[(p.x + 2 * p.y) as usize] = Some(&child.samples);
        }
        let mut next = Self::default();
        for i in 0..256 {
            let (x, z) = (i % 16, i / 16);
            if let Some(child) = quadrants[x / 8 + 2 * (z / 8)] {
                let first = 2 * (x % 8 + 16 * (z % 8));
                let cols = [first, first + 1, first + 16, first + 17];
                if cols.iter().all(|&j| child.known(j)) {
                    let runs = child.reduce(cols);
                    let climate = runs
                        .slice()
                        .first()
                        .map_or(child.columns[first].climate, |r| r.1.climate);
                    next.insert(i, climate, runs.slice());
                }
            } else if self.known(i) {
                let Column {
                    start,
                    climate,
                    flags,
                } = self.columns[i];
                next.begin(i, climate, flags);
                next.intervals
                    .extend_from_slice(&self.intervals[start as usize..][..usize::from(flags & 7)]);
            }
        }
        (next != *self).then_some(next)
    }

    fn reduce(&self, cols: [usize; 4]) -> Runs {
        let mut edges = [0; 8 * MAX_LAYERS];
        let mut n = 0;
        for i in cols {
            for (lo, s) in self.layers(i) {
                edges[n] = lo;
                edges[n + 1] = s.height + 1;
                n += 2;
            }
        }
        let edges = &mut edges[..n];
        edges.sort_unstable();
        let mut runs = Runs::default();
        let mut columns = cols.map(|i| self.layers(i).peekable());
        for pair in edges.windows(2).rev() {
            let (lo, hi) = (pair[0], pair[1]);
            if lo == hi {
                continue;
            }
            let votes = columns.each_mut().map(|column| {
                while column.peek().is_some_and(|r| r.0 >= hi) {
                    column.next();
                }
                column.peek().map(|r| r.1).filter(|s| s.height >= lo)
            });
            // First XZ occurrence wins ties. Air contributes no votes.
            let mut best = 0;
            let mut winner = Sample::default();
            for &s in votes.iter().flatten() {
                let count = votes
                    .iter()
                    .flatten()
                    .filter(|v| v.block_value & 1023 == s.block_value & 1023)
                    .count();
                if count > best {
                    best = count;
                    winner = s;
                }
            }
            if best > 0 {
                if winner.height != hi - 1 {
                    winner.cover = Cover::None;
                }
                winner.height = hi - 1;
                runs.push(lo, winner);
            }
        }
        runs
    }

    // Count (3 bits), snow per interval (4), explicit lowest bottom (1).
    pub(crate) fn header(&self, i: usize) -> [u8; 2] {
        let c = self.columns[i];
        [c.climate, c.flags]
    }

    fn begin(&mut self, i: usize, climate: u8, flags: u8) {
        assert!(!self.known(i));
        self.known[i / 64] |= 1 << (i % 64);
        self.columns[i] = Column {
            start: self.intervals.len() as u16,
            climate,
            flags,
        };
    }

    /// Append once per column, highest first. Offsets follow chunk traversal order.
    pub fn insert(&mut self, i: usize, climate: u8, layers: &[(u16, Sample)]) {
        assert!(layers.len() <= MAX_LAYERS);
        let mut flags = layers.len() as u8;
        if layers.last().is_some_and(|&(bottom, _)| bottom != 0) {
            flags |= 128;
        }
        for (n, &(_, s)) in layers.iter().enumerate() {
            flags |= (s.cover as u8) << (3 + n);
        }
        self.begin(i, climate, flags);
        self.intervals
            .extend(layers.iter().map(|&(bottom, s)| Interval {
                bottom,
                top: s.height,
                block_value: s.block_value,
            }));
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

    fn extract(&mut self, i: usize, chunk: &Chunk) {
        let (x, z) = ((i % 16) as i32, (i / 16) as i32);
        let climate = pack_climate(chunk.climate[i]);
        let mut runs = Runs::default();
        let mut previous = 0;
        // Wall-mounted ivy has no volume and must not replace its support.
        let occupies = |id| id != 197 && solid(id);
        for sy in chunk.cells.matching(occupies).rev() {
            for (dy, id) in chunk.section_column(sy, x, z).into_iter().enumerate().rev() {
                if !occupies(id) {
                    continue;
                }
                let y = sy as u16 * 16 + dy as u16;
                if runs.len > 0
                    && runs.data[runs.len - 1].0 == y + 1
                    && (id == previous
                        || material_group(id.into()) == material_group(previous.into()))
                {
                    runs.data[runs.len - 1].0 = y;
                } else {
                    let top = i32::from(y);
                    let cover = if chunk.id(x, top + 1, z) == 61 {
                        Cover::Snow
                    } else {
                        Cover::None
                    };
                    runs.push(
                        y,
                        Sample {
                            height: y,
                            block_value: chunk.value(x, top, z),
                            climate,
                            cover,
                        },
                    );
                }
                previous = id;
            }
        }
        self.insert(i, climate, runs.slice());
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
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LiveDistance {
    #[default]
    Off = 0,
    M512 = 512,
    M1024 = 1024,
    M2048 = 2048,
    M4096 = 4096,
}
impl LiveDistance {
    pub const ALL: [Self; 5] = [Self::Off, Self::M512, Self::M1024, Self::M2048, Self::M4096];
}

pub const IN_FLIGHT: usize = 16;
pub const FRAGMENT: usize = 4096;
pub const COMPRESSED_LIMIT: usize = 9 * 1024;

#[derive(Clone, Debug)]
pub enum Reply {
    Unchanged,
    Missing,
    Busy,
    Part {
        revision: u64,
        total: u16,
        offset: u16,
        bytes: Vec<u8>,
    },
}

pub const MOBILE_OR_WEB: bool = cfg!(any(
    target_os = "android",
    target_os = "ios",
    target_arch = "wasm32"
));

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
                settings.ocean_block | (16 << 14)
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
        (18 | (16 << 14), Cover::None)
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
    fn quadrants_distinguish_unknown_from_air_and_preserve_neighbors() {
        let key = TileKey::at(IVec2::splat(-1), 1);
        let parent = key.parent();
        assert_eq!(parent.tile_xz, IVec2::splat(-1));
        assert!(TileKey::at(IVec2::splat(-1), 2048).valid());
        let mut child = Tile {
            key,
            revision: 1,
            samples: Samples::default(),
        };
        let empty = Samples::default();
        for i in [0, 1, 16] {
            child.samples.insert(i, 0, &[]);
        }
        assert!(empty.updated(parent, [&child]).is_none());
        child.samples.insert(17, 0, &[]);
        let partial = empty.updated(parent, [&child]).unwrap();
        assert!(partial.known(136) && partial.top(136).is_none());
        assert!(!partial.known(137));
        assert!(partial.updated(parent, [&child]).is_none());

        let mut chunk = Chunk::empty();
        chunk.set(0, 40, 0, 3);
        let other = Tile {
            key: TileKey::at(parent.origin(), 1),
            revision: 2,
            samples: Samples::from_chunk(&chunk),
        };
        let combined = partial.updated(parent, [&other]).unwrap();
        assert_eq!(combined.top(0).unwrap().height, 40);
        assert!(combined.known(136) && !combined.known(8));
        assert_eq!(combined, empty.updated(parent, [&other, &child]).unwrap());
        child.samples = Samples::default();
        let removed = combined.updated(parent, [&child]).unwrap();
        assert!(!removed.known(136));
        assert_eq!(removed.top(0), combined.top(0));
    }

    #[test]
    fn spruce_gaps_close_before_clipping_and_stay_closed_after_reduction() {
        let mut chunk = Chunk::empty();
        for (dy, id) in [3, 11, 11, 0, 14, 0, 0, 14, 0, 14, 61]
            .into_iter()
            .enumerate()
        {
            chunk.set(0, 6 + dy as i32, 0, id);
        }
        // A taller neighbor splits the crown into alternating wood and leaf slices.
        for y in 7..=20 {
            chunk.set(1, y, 0, if y < 19 { 11 } else { 14 });
        }
        for (y, id) in [(15, 14), (11, 14), (10, 18), (9, 11)] {
            chunk.set(2, y, 0, id);
        }
        let samples = Samples::from_chunk(&chunk);
        let spans = |(lo, s): Run| (lo, s.height, s.block_value);
        let tree = |top| [(9, top, 14), (7, 8, 11), (6, 6, 3)];
        assert!(samples.layers(0).map(spans).eq(tree(15)));
        assert_eq!(samples.top(0).unwrap().cover, Cover::Snow);
        let reduced = samples.reduce([0, 1, 16, 17]);
        assert!(reduced.slice().iter().copied().map(spans).eq(tree(20)));
        let separated = [(15, 15, 14), (11, 11, 14), (10, 10, 18), (9, 9, 11)];
        assert!(samples.layers(2).map(spans).eq(separated));
    }

    #[test]
    fn slices_keep_lone_bridges_vote_for_solids_and_expose_only_top_snow() {
        let mut chunk = Chunk::empty();
        for (x, z, id) in [(0, 0, 3), (1, 0, 4), (0, 1, 4), (1, 1, 3)] {
            chunk.set(x, 10, z, id);
        }
        chunk.set(0, 11, 0, 61);
        chunk.set(1, 11, 1, 9);
        chunk.set(1, 50, 0, 8);
        chunk.set(0, 50, 1, 4);
        chunk.set(1, 50, 1, 4);
        chunk.climate[17] = (1, 7);
        chunk.set_value(1, 80, 1, 3 | (1 << 14));
        chunk.set(1, 81, 1, 61);
        let key = TileKey::at(IVec2::ZERO, 1);
        let child = Tile {
            key,
            revision: 1,
            samples: Samples::from_chunk(&chunk),
        };
        let parent = Samples::default().updated(key.parent(), [&child]).unwrap();
        let top = parent.top(0).unwrap();
        assert_eq!(
            (top.climate, top.cover),
            (pack_climate((1, 7)), Cover::Snow)
        );
        let layers: Vec<_> = parent
            .layers(0)
            .map(|(lo, s)| (lo, s.height, s.block_value, s.cover))
            .collect();
        assert_eq!(
            layers,
            [
                (80, 80, 3 | (1 << 14), Cover::Snow),
                (50, 50, 4, Cover::None),
                (11, 11, 9, Cover::None),
                (10, 10, 3, Cover::None)
            ]
        );
    }

    #[test]
    fn full_footprint_is_required() {
        let k = TileKey::at(IVec2::splat(-1), 32);
        assert!(k.allowed(IVec2::ZERO, 512));
        assert!(!k.allowed(IVec2::X, 512));
        assert!(!k.allowed(IVec2::ZERO, 0));
        for step in [0, 3, 512, 65535] {
            assert!(
                !TileKey {
                    step,
                    tile_xz: IVec2::splat(i32::MAX)
                }
                .allowed(IVec2::ZERO, 4096)
            );
        }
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
                    if fine.block_value & 1023 == 18 {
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
