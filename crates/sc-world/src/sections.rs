//! Dynamic vertical 16×16×16 section storage with palette/nibble compression and COW sharing.
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

pub const SECTION_HEIGHT: usize = 16;
pub const COLUMN_AREA: usize = 16 * 16;
pub const SECTION_CELLS: usize = COLUMN_AREA * SECTION_HEIGHT;
pub const MAX_SECTIONS: usize = sc_core::WORLD_HEIGHT as usize / SECTION_HEIGHT;
pub const CHUNK_CELLS: usize = SECTION_CELLS * MAX_SECTIONS;

/// Section number followed by 12 local bits (Z, X, Y).
#[inline]
pub fn cell_index(x: i32, y: i32, z: i32) -> u32 {
    debug_assert!(sc_core::is_valid_y(y));
    (((y >> 4) << 12) | ((z & 15) << 8) | ((x & 15) << 4) | (y & 15)) as u32
}

pub fn cell_coords(i: u32) -> (i32, i32, i32) {
    let i = i as i32;
    ((i >> 4) & 15, ((i >> 12) << 4) | (i & 15), (i >> 8) & 15)
}

fn split(i: usize) -> (u16, usize) {
    ((i / SECTION_CELLS) as u16, i % SECTION_CELLS)
}

#[path = "terrain_wire.rs"]
pub mod terrain_wire;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockSection {
    Uniform(u16),
    Palette4 {
        palette: Vec<u16>,
        data: Box<[u8; SECTION_CELLS / 2]>,
    },
    Palette8 {
        palette: Vec<u16>,
        data: Box<[u8; SECTION_CELLS]>,
    },
    Dense(Box<[u16; SECTION_CELLS]>),
}

impl BlockSection {
    #[inline]
    pub fn get(&self, local: usize) -> u16 {
        match self {
            Self::Uniform(id) => *id,
            Self::Palette4 { palette, data } => {
                let byte = data[local >> 1];
                let slot = if local & 1 == 0 {
                    byte & 0x0f
                } else {
                    byte >> 4
                };
                palette[usize::from(slot)]
            }
            Self::Palette8 { palette, data } => palette[usize::from(data[local])],
            Self::Dense(cells) => cells[local],
        }
    }

    pub fn set(&mut self, local: usize, id: u16) {
        if self.get(local) == id {
            return;
        }
        match self {
            Self::Uniform(old) => {
                let mut data = Box::new([0u8; SECTION_CELLS / 2]);
                write_nibble(&mut data, local, 1);
                *self = Self::Palette4 {
                    palette: vec![*old, id],
                    data,
                };
            }
            Self::Palette4 { palette, data } => {
                if let Some(pos) = palette.iter().position(|&v| v == id) {
                    write_nibble(data, local, pos as u8);
                } else if palette.len() < 16 {
                    let slot = palette.len() as u8;
                    palette.push(id);
                    write_nibble(data, local, slot);
                } else {
                    let mut next = Box::new([0u8; SECTION_CELLS]);
                    for i in 0..SECTION_CELLS {
                        next[i] = read_nibble(data, i);
                    }
                    let slot = palette.len() as u8;
                    let mut next_palette = std::mem::take(palette);
                    next_palette.push(id);
                    next[local] = slot;
                    *self = Self::Palette8 {
                        palette: next_palette,
                        data: next,
                    };
                }
            }
            Self::Palette8 { palette, data } => {
                if let Some(pos) = palette.iter().position(|&v| v == id) {
                    data[local] = pos as u8;
                } else if palette.len() < 256 {
                    let slot = palette.len() as u8;
                    palette.push(id);
                    data[local] = slot;
                } else {
                    let mut dense = Box::new([0u16; SECTION_CELLS]);
                    for (dst, &slot) in dense.iter_mut().zip(data.iter()) {
                        *dst = palette[usize::from(slot)];
                    }
                    dense[local] = id;
                    *self = Self::Dense(dense);
                }
            }
            Self::Dense(cells) => {
                cells[local] = id;
            }
        }
    }

    #[inline]
    pub fn may_contain(&self, matches: impl Fn(u16) -> bool) -> bool {
        match self {
            Self::Uniform(id) => matches(*id),
            Self::Palette4 { palette, .. } | Self::Palette8 { palette, .. } => {
                palette.iter().any(|&id| matches(id))
            }
            Self::Dense(_) => true,
        }
    }

    pub fn uniform_value(&self) -> Option<u16> {
        match self {
            Self::Uniform(id) => Some(*id),
            Self::Palette4 { palette, data } => {
                let first = read_nibble(data, 0);
                let byte = first | (first << 4);
                data.iter()
                    .all(|&b| b == byte)
                    .then(|| palette[usize::from(first)])
            }
            Self::Palette8 { palette, data } => {
                let first = data[0];
                data.iter()
                    .all(|&b| b == first)
                    .then(|| palette[usize::from(first)])
            }
            Self::Dense(cells) => {
                let first = cells[0];
                cells.iter().all(|&c| c == first).then_some(first)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Section {
    blocks: BlockSection,
    variants: HashMap<u16, u32>,
    occupied: u16,
}

impl Section {
    fn value(&self, i: usize) -> u32 {
        u32::from(self.blocks.get(i)) | (self.variants.get(&(i as u16)).copied().unwrap_or(0) << 14)
    }
}

/// Absent entries within known sections are air.
#[derive(Clone, Debug, Default)]
pub struct BlockSections(BTreeMap<u16, Arc<Section>>);

pub struct MeshChanges {
    pub columns: [bool; COLUMN_AREA],
    pub sections: Vec<i32>,
}
impl MeshChanges {
    pub fn all() -> Self {
        Self {
            columns: [true; COLUMN_AREA],
            sections: Vec::new(),
        }
    }
}

fn changes<T: Eq, V: Copy + Eq>(
    a: &BTreeMap<u16, Arc<T>>,
    b: &BTreeMap<u16, Arc<T>>,
    empty: V,
    get: impl Fn(&T, usize) -> V,
) -> MeshChanges {
    let mut columns = [false; COLUMN_AREA];
    let mut sections = Vec::new();
    for &sy in a.keys().chain(b.keys().filter(|sy| !a.contains_key(sy))) {
        let (left, right) = (a.get(&sy), b.get(&sy));
        if left == right {
            continue;
        }
        let mut layers = 0u16;
        for (col, dirty) in columns.iter_mut().enumerate() {
            for y in 0..16 {
                let i = col * 16 + y;
                if left.map_or(empty, |s| get(s, i)) != right.map_or(empty, |s| get(s, i)) {
                    *dirty = true;
                    layers |= 1 << y;
                }
            }
        }
        if layers != 0 {
            let sy = i32::from(sy);
            sections.extend(sy - i32::from(layers & 1 != 0)..=sy + i32::from(layers & 0x8000 != 0));
        }
    }
    MeshChanges { columns, sections }
}
impl BlockSections {
    pub fn changes(&self, other: &Self) -> MeshChanges {
        changes(&self.0, &other.0, 0, Section::value)
    }
    pub fn matching<'a>(
        &'a self,
        matches: impl Fn(u16) -> bool + 'a,
    ) -> impl DoubleEndedIterator<Item = i32> + 'a {
        self.0
            .iter()
            .filter_map(move |(&sy, s)| s.blocks.may_contain(&matches).then_some(i32::from(sy)))
    }

    pub fn get(&self, x: usize, y: i32, z: usize) -> u16 {
        if !sc_core::is_valid_y(y) {
            return 0;
        }
        let (sy, i) = split(cell_index(x as i32, y, z as i32) as usize);
        self.0.get(&sy).map_or(0, |s| s.blocks.get(i))
    }

    pub fn column(&self, sy: i32, x: i32, z: i32) -> [u16; 16] {
        let Some(s) = self.0.get(&(sy as u16)) else {
            return [0; 16];
        };
        let base = (((z & 15) * 16 + (x & 15)) * 16) as usize;
        std::array::from_fn(|i| s.blocks.get(base + i))
    }

    pub fn value(&self, index: usize) -> u32 {
        let (sy, i) = split(index);
        self.0.get(&sy).map_or(0, |s| s.value(i))
    }

    pub(crate) fn set_value(&mut self, index: usize, value: u32) {
        debug_assert!(index < CHUNK_CELLS);
        let (sy, i) = split(index);
        let value = value & !0x3c00;
        let old = self.value(index);
        if old == value {
            return;
        }
        let section = Arc::make_mut(self.0.entry(sy).or_insert_with(|| {
            Arc::new(Section {
                blocks: BlockSection::Uniform(0),
                variants: HashMap::new(),
                occupied: 0,
            })
        }));
        if value == 0 {
            section.occupied -= 1;
            if section.occupied == 0 {
                self.0.remove(&sy);
                return;
            }
        } else if old == 0 {
            section.occupied += 1;
        }
        section.blocks.set(i, (value & 1023) as u16);
        if value >> 14 == 0 {
            section.variants.remove(&(i as u16));
        } else {
            section.variants.insert(i as u16, value >> 14);
        }
    }

    pub fn compact(&mut self) {
        for s in self.0.values_mut() {
            if !matches!(s.blocks, BlockSection::Uniform(_))
                && let Some(v) = s.blocks.uniform_value()
            {
                Arc::make_mut(s).blocks = BlockSection::Uniform(v);
            }
        }
    }

    pub(crate) fn top_y(&self, x: i32, z: i32, matches: impl Fn(u16) -> bool) -> Option<i32> {
        let base = cell_index(x, 0, z) as usize;
        self.0.iter().rev().find_map(|(&sy, s)| {
            if let BlockSection::Uniform(id) = s.blocks {
                return matches(id).then_some(i32::from(sy) * 16 + 15);
            }
            (0..16)
                .rev()
                .find(|&ly| matches(s.blocks.get(base + ly)))
                .map(|ly| i32::from(sy) * 16 + ly as i32)
        })
    }

    pub(crate) fn has_from(&self, sy: u16) -> bool {
        self.0.range(sy..).next().is_some()
    }

    pub(crate) fn slice(
        &self,
        range: std::ops::Range<u16>,
        mut keep: impl FnMut(u16) -> bool,
    ) -> Self {
        Self(
            self.0
                .range(range)
                .filter(|(sy, _)| keep(**sy))
                .map(|(&sy, s)| (sy, s.clone()))
                .collect(),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum LightSection {
    Uniform(u8),
    Nibbles(Box<[u8; SECTION_CELLS / 2]>),
}

impl LightSection {
    #[inline]
    pub fn get(&self, local: usize) -> u8 {
        match self {
            Self::Uniform(v) => *v,
            Self::Nibbles(data) => read_nibble(data, local),
        }
    }

    #[inline]
    pub fn set(&mut self, local: usize, level: u8) -> bool {
        let level = level.min(15);
        match self {
            Self::Uniform(old) => {
                if *old == level {
                    return false;
                }
                let packed = *old | (*old << 4);
                let mut data = Box::new([packed; SECTION_CELLS / 2]);
                write_nibble(&mut data, local, level);
                *self = Self::Nibbles(data);
                true
            }
            Self::Nibbles(data) => {
                if read_nibble(data, local) == level {
                    return false;
                }
                write_nibble(data, local, level);
                true
            }
        }
    }

    pub fn uniform_value(&self) -> Option<u8> {
        match self {
            Self::Uniform(v) => Some(*v),
            Self::Nibbles(data) => {
                let first = read_nibble(data, 0);
                let byte = first | (first << 4);
                data.iter().all(|&b| b == byte).then_some(first)
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LightSections {
    sky: u8,
    sections: BTreeMap<u16, Arc<LightSection>>,
}

impl LightSections {
    pub fn sky(&self) -> u8 {
        self.sky
    }
    pub fn changes(&self, other: &Self) -> MeshChanges {
        if self.sky != other.sky {
            MeshChanges::all()
        } else {
            changes(&self.sections, &other.sections, self.sky, LightSection::get)
        }
    }
    pub fn uniform(level: u8) -> Self {
        Self {
            sky: level.min(15),
            sections: BTreeMap::new(),
        }
    }
    pub fn fill(&mut self, level: u8) {
        *self = Self::uniform(level);
    }
    pub fn reset(&mut self, level: u8, range: std::ops::Range<i32>) {
        if self.sky != level || range == (0..sc_core::WORLD_HEIGHT) {
            *self = Self::uniform(level);
        } else {
            self.sections
                .retain(|&sy, _| !range.contains(&(i32::from(sy) * 16)));
        }
    }
    pub fn get(&self, x: usize, y: i32, z: usize) -> u8 {
        if !sc_core::is_valid_y(y) {
            return 0;
        }
        self.get_index(cell_index(x as i32, y, z as i32) as usize)
    }
    pub fn get_index(&self, i: usize) -> u8 {
        let (sy, local) = split(i);
        self.sections.get(&sy).map_or(self.sky, |s| s.get(local))
    }
    pub fn set_index(&mut self, i: usize, level: u8) -> bool {
        if i >= CHUNK_CELLS || self.get_index(i) == level {
            return false;
        }
        let (sy, local) = split(i);
        let s = self
            .sections
            .entry(sy)
            .or_insert_with(|| Arc::new(LightSection::Uniform(self.sky)));
        Arc::make_mut(s).set(local, level)
    }
    pub fn compact(&mut self) {
        self.sections.retain(|_, s| {
            if let Some(v) = s.uniform_value() {
                if v == self.sky {
                    return false;
                }
                if !matches!(**s, LightSection::Uniform(_)) {
                    *s = Arc::new(LightSection::Uniform(v));
                }
            }
            true
        });
    }
    pub fn slice(&self, range: std::ops::Range<u16>, hidden: &[u16]) -> Self {
        Self {
            sky: self.sky,
            sections: self
                .sections
                .range(range)
                .filter(|(sy, _)| !hidden.contains(sy))
                .map(|(&sy, s)| (sy, s.clone()))
                .collect(),
        }
    }
    pub fn fingerprint(&self) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        self.sky.hash(&mut h);
        self.sections.hash(&mut h);
        h.finish()
    }
    pub(crate) fn active_end(&self) -> i32 {
        self.sections
            .last_key_value()
            .map_or(0, |(&sy, _)| (i32::from(sy) + 1) * 16)
    }

}

#[inline]
fn read_nibble(data: &[u8; SECTION_CELLS / 2], index: usize) -> u8 {
    let byte = data[index >> 1];
    if index & 1 == 0 {
        byte & 0x0f
    } else {
        byte >> 4
    }
}

#[inline]
fn write_nibble(data: &mut [u8; SECTION_CELLS / 2], index: usize, value: u8) {
    let slot = &mut data[index >> 1];
    if index & 1 == 0 {
        *slot = (*slot & 0xf0) | (value & 0x0f);
    } else {
        *slot = (*slot & 0x0f) | ((value & 0x0f) << 4);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_sections_promote_and_compact() {
        let mut blocks = BlockSections::default();
        assert_eq!(blocks.get(3, 64, 5), 0);
        for i in 0..300u16 {
            let x = usize::from(i % 16);
            let z = usize::from((i / 16) % 16);
            let y = i32::from(i / 256);
            blocks.set_value(cell_index(x as i32, y, z as i32) as usize, u32::from(i + 1));
            assert_eq!(blocks.get(x, y, z), i + 1);
        }
        let cloned = blocks.clone();
        assert_eq!(cloned.get(0, 0, 0), 1);
        blocks.set_value(0, 999);
        assert_eq!(blocks.get(0, 0, 0), 999);
        assert_eq!(cloned.get(0, 0, 0), 1);
    }

    #[test]
    fn sparse_variants_detach_and_vacate_only_the_edited_section() {
        let mut blocks = BlockSections::default();
        let a = cell_index(1, 8000, 2) as usize;
        let b = cell_index(1, sc_core::WORLD_HEIGHT - 1, 2) as usize;
        blocks.set_value(a, 3 | (7 << 14));
        blocks.set_value(b, 8);
        let copy = blocks.clone();
        assert_eq!(blocks.0.len(), 2);
        blocks.set_value(a, 0);
        assert_eq!(blocks.0.len(), 1);
        assert!(Arc::ptr_eq(&blocks.0[&split(b).0], &copy.0[&split(b).0]));
        assert_eq!(copy.value(a), 3 | (7 << 14));
        blocks.set_value(b, 0);
        assert!(blocks.0.is_empty());
    }
}
