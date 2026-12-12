//! Dynamic vertical 16×16×16 section storage with palette/nibble compression and COW sharing.
use std::sync::{Arc, OnceLock};

pub const SECTION_HEIGHT: usize = 16;
pub const SECTION_CELLS: usize = 16 * 16 * 16;
pub const DEFAULT_SECTIONS: usize = 16;

#[inline]
fn local_index(x: usize, local_y: usize, z: usize) -> usize {
    local_y + ((x + 16 * z) << 4)
}

#[inline]
fn split_flat(index: usize) -> (usize, usize) {
    let col = index >> 8;
    let y = index & 255;
    (y >> 4, (y & 15) + (col << 4))
}

fn air_section() -> Arc<BlockSection> {
    static AIR: OnceLock<Arc<BlockSection>> = OnceLock::new();
    Arc::clone(AIR.get_or_init(|| Arc::new(BlockSection::Uniform(0))))
}

fn uniform_light_section(level: u8) -> Arc<LightSection> {
    static LEVELS: OnceLock<[Arc<LightSection>; 16]> = OnceLock::new();
    let table = LEVELS.get_or_init(|| {
        std::array::from_fn(|v| Arc::new(LightSection::Uniform(v as u8)))
    });
    Arc::clone(&table[usize::from(level.min(15))])
}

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
                let slot = if local & 1 == 0 { byte & 0x0f } else { byte >> 4 };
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
                data.iter().all(|&b| b == byte).then(|| palette[usize::from(first)])
            }
            Self::Palette8 { palette, data } => {
                let first = data[0];
                data.iter().all(|&b| b == first).then(|| palette[usize::from(first)])
            }
            Self::Dense(cells) => {
                let first = cells[0];
                cells.iter().all(|&c| c == first).then_some(first)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockSections {
    pub min_section_y: i16,
    sections: Vec<Arc<BlockSection>>,
}

impl BlockSections {
    pub fn empty() -> Self {
        Self {
            min_section_y: 0,
            sections: vec![air_section(); DEFAULT_SECTIONS],
        }
    }

    #[inline]
    fn section_slot(&self, y: i32) -> Option<(usize, usize)> {
        let sec = (y >> 4) - i32::from(self.min_section_y);
        if sec < 0 || sec as usize >= self.sections.len() {
            return None;
        }
        Some((sec as usize, (y & 15) as usize))
    }

    #[inline]
    pub fn section_mask(&self, matches: impl Fn(u16) -> bool) -> u16 {
        let mut mask = 0u16;
        for sec in 0..16i32 {
            let hit = if let Some((slot, _)) = self.section_slot(sec * 16) {
                self.sections[slot].may_contain(&matches)
            } else {
                matches(0)
            };
            if hit {
                mask |= 1u16 << sec;
            }
        }
        mask
    }

    #[inline]
    pub fn get(&self, x: usize, y: i32, z: usize) -> u16 {
        let Some((sec, ly)) = self.section_slot(y) else {
            return 0;
        };
        self.sections[sec].get(local_index(x, ly, z))
    }

    #[inline]
    pub fn get_index(&self, index: usize) -> u16 {
        let (sec, local) = split_flat(index);
        self.sections
            .get(sec)
            .map_or(0, |section| section.get(local))
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: i32, z: usize, id: u16) {
        let Some((sec, ly)) = self.section_slot(y) else {
            return;
        };
        let local = local_index(x, ly, z);
        if self.sections[sec].get(local) == id {
            return;
        }
        Arc::make_mut(&mut self.sections[sec]).set(local, id);
    }

    #[inline]
    pub fn set_index(&mut self, index: usize, id: u16) {
        let (sec, local) = split_flat(index);
        if let Some(section) = self.sections.get_mut(sec)
            && section.get(local) != id
        {
            Arc::make_mut(section).set(local, id);
        }
    }

    pub fn fill_range(&mut self, start: usize, end: usize, id: u16) {
        for index in start..end {
            self.set_index(index, id);
        }
    }

    pub fn compact(&mut self) {
        for section in &mut self.sections {
            if let Some(v) = section.uniform_value() {
                if v == 0 {
                    *section = air_section();
                } else if !matches!(section.as_ref(), BlockSection::Uniform(_)) {
                    *section = Arc::new(BlockSection::Uniform(v));
                }
            }
        }
    }

    pub fn column_into(&self, column: usize, out: &mut [u16; 256]) {
        let base = column << 4;
        for (sec_idx, section) in self.sections.iter().take(DEFAULT_SECTIONS).enumerate() {
            let dst = &mut out[sec_idx * 16..(sec_idx + 1) * 16];
            match section.as_ref() {
                BlockSection::Uniform(id) => dst.fill(*id),
                BlockSection::Palette4 { palette, data } => {
                    for (ly, slot) in dst.iter_mut().enumerate() {
                        *slot = palette[usize::from(read_nibble(data, base + ly))];
                    }
                }
                BlockSection::Palette8 { palette, data } => {
                    for (ly, slot) in dst.iter_mut().enumerate() {
                        *slot = palette[usize::from(data[base + ly])];
                    }
                }
                BlockSection::Dense(cells) => {
                    dst.copy_from_slice(&cells[base..base + 16]);
                }
            }
        }
    }

    pub fn column_eq(&self, other: &Self, column: usize) -> bool {
        let base = column << 4;
        for sec_idx in 0..DEFAULT_SECTIONS {
            let a = &self.sections[sec_idx];
            let b = &other.sections[sec_idx];
            if Arc::ptr_eq(a, b) {
                continue;
            }
            if let (BlockSection::Uniform(va), BlockSection::Uniform(vb)) =
                (a.as_ref(), b.as_ref())
            {
                if va != vb {
                    return false;
                }
                continue;
            }
            for ly in 0..16 {
                if a.get(base + ly) != b.get(base + ly) {
                    return false;
                }
            }
        }
        true
    }

    pub fn top_nonzero_y(&self, x: usize, z: usize) -> Option<usize> {
        let base = (x + 16 * z) << 4;
        for sec_idx in (0..DEFAULT_SECTIONS).rev() {
            let section = &self.sections[sec_idx];
            match section.as_ref() {
                BlockSection::Uniform(0) => continue,
                BlockSection::Uniform(_) => return Some(sec_idx * 16 + 15),
                _ => {
                    for ly in (0..16).rev() {
                        if section.get(base + ly) != 0 {
                            return Some(sec_idx * 16 + ly);
                        }
                    }
                }
            }
        }
        None
    }

    pub fn iter_flat(&self) -> impl Iterator<Item = u16> + '_ {
        (0..256usize).flat_map(move |col| {
            let base = col << 4;
            (0..DEFAULT_SECTIONS).flat_map(move |sec| {
                let section = &self.sections[sec];
                (0..16usize).map(move |ly| section.get(base + ly))
            })
        })
    }

    pub fn to_flat(&self) -> Box<[u16]> {
        self.iter_flat().collect::<Vec<_>>().into_boxed_slice()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LightSections {
    pub min_section_y: i16,
    sections: Vec<Arc<LightSection>>,
}

impl Default for LightSections {
    fn default() -> Self {
        Self::uniform(0)
    }
}

impl LightSections {
    pub fn uniform(level: u8) -> Self {
        Self {
            min_section_y: 0,
            sections: vec![uniform_light_section(level); DEFAULT_SECTIONS],
        }
    }

    pub fn fill(&mut self, level: u8) {
        let section = uniform_light_section(level);
        for slot in &mut self.sections {
            *slot = Arc::clone(&section);
        }
    }

    pub fn set_from_columns(&mut self, cols: &[[u8; 256]; 256]) {
        for sec in 0..DEFAULT_SECTIONS {
            let y0 = sec * 16;
            let first = cols[0][y0].min(15);
            if cols
                .iter()
                .all(|c| c[y0..y0 + 16].iter().all(|&v| v.min(15) == first))
            {
                self.sections[sec] = uniform_light_section(first);
            } else {
                let mut data = Box::new([0u8; SECTION_CELLS / 2]);
                for (col_idx, col) in cols.iter().enumerate() {
                    let dst = &mut data[col_idx * 8..(col_idx + 1) * 8];
                    for (pair, slot) in dst.iter_mut().enumerate() {
                        let lo = col[y0 + pair * 2].min(15);
                        let hi = col[y0 + pair * 2 + 1].min(15);
                        *slot = lo | (hi << 4);
                    }
                }
                self.sections[sec] = Arc::new(LightSection::Nibbles(data));
            }
        }
    }

    #[inline]
    pub fn get(&self, x: usize, y: i32, z: usize) -> u8 {
        let sec = (y >> 4) - i32::from(self.min_section_y);
        if sec < 0 || sec as usize >= self.sections.len() {
            return 0;
        }
        self.sections[sec as usize].get(local_index(x, (y & 15) as usize, z))
    }

    #[inline]
    pub fn get_index(&self, index: usize) -> u8 {
        let (sec, local) = split_flat(index);
        self.sections
            .get(sec)
            .map_or(0, |section| section.get(local))
    }

    #[inline]
    pub fn set_index(&mut self, index: usize, level: u8) -> bool {
        let (sec, local) = split_flat(index);
        let Some(section) = self.sections.get_mut(sec) else {
            return false;
        };
        let level = level.min(15);
        if section.get(local) == level {
            return false;
        }
        Arc::make_mut(section).set(local, level)
    }

    pub fn compact(&mut self) {
        for section in &mut self.sections {
            if let Some(v) = section.uniform_value()
                && !matches!(section.as_ref(), LightSection::Uniform(_))
            {
                *section = uniform_light_section(v);
            }
        }
    }

    pub fn from_runs(runs: &[(u32, u8)]) -> Self {
        if let [(65536, level)] = runs {
            return Self::uniform(*level);
        }
        let mut light = Self::uniform(0);
        let mut index = 0usize;
        for &(count, level) in runs {
            let end = index + count as usize;
            if level != 0 {
                for i in index..end {
                    light.set_index(i, level);
                }
            }
            index = end;
        }
        light.compact();
        light
    }

    pub fn to_runs(&self) -> Vec<(u32, u8)> {
        let mut runs: Vec<(u32, u8)> = Vec::new();
        for v in self.iter_flat() {
            if let Some((n, _)) = runs.last_mut().filter(|(_, old)| *old == v) {
                *n += 1;
            } else {
                runs.push((1, v));
            }
        }
        runs
    }

    pub fn iter_flat(&self) -> impl Iterator<Item = u8> + '_ {
        (0..256usize).flat_map(move |col| {
            let base = col << 4;
            (0..DEFAULT_SECTIONS).flat_map(move |sec| {
                let section = &self.sections[sec];
                (0..16usize).map(move |ly| section.get(base + ly))
            })
        })
    }

    pub fn column_eq(&self, other: &Self, column: usize) -> bool {
        let base = column << 4;
        for sec_idx in 0..DEFAULT_SECTIONS {
            let a = &self.sections[sec_idx];
            let b = &other.sections[sec_idx];
            if Arc::ptr_eq(a, b) {
                continue;
            }
            if let (LightSection::Uniform(va), LightSection::Uniform(vb)) =
                (a.as_ref(), b.as_ref())
            {
                if va != vb {
                    return false;
                }
                continue;
            }
            for ly in 0..16 {
                if a.get(base + ly) != b.get(base + ly) {
                    return false;
                }
            }
        }
        true
    }

    pub fn fingerprint(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325_u64;
        for section in &self.sections {
            match section.as_ref() {
                LightSection::Uniform(v) => {
                    h = (h ^ u64::from(*v)).wrapping_mul(0x0100_0000_01b3);
                }
                LightSection::Nibbles(data) => {
                    h = (h ^ 0xff).wrapping_mul(0x0100_0000_01b3);
                    for chunk in data.chunks_exact(8) {
                        let word = u64::from_le_bytes([
                            chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6],
                            chunk[7],
                        ]);
                        h = (h ^ word).wrapping_mul(0x0100_0000_01b3);
                    }
                }
            }
        }
        h
    }

    pub fn to_flat(&self) -> Box<[u8]> {
        self.iter_flat().collect::<Vec<_>>().into_boxed_slice()
    }

    pub fn from_flat(slice: &[u8]) -> Self {
        let mut light = Self::uniform(0);
        for (i, &v) in slice.iter().enumerate() {
            if v != 0 {
                light.set_index(i, v);
            }
        }
        light.compact();
        light
    }

    /// Used by tests that verify a chunk's section table wasn't reallocated across ticks.
    pub fn identity_ptr(&self) -> *const Arc<LightSection> {
        self.sections.as_ptr()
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
        let mut blocks = BlockSections::empty();
        assert_eq!(blocks.get(3, 64, 5), 0);
        for i in 0..300u16 {
            let x = usize::from(i % 16);
            let z = usize::from((i / 16) % 16);
            let y = i32::from(i / 256);
            blocks.set(x, y, z, i + 1);
            assert_eq!(blocks.get(x, y, z), i + 1);
        }
        let cloned = blocks.clone();
        assert_eq!(cloned.get(0, 0, 0), 1);
        blocks.set(0, 0, 0, 999);
        assert_eq!(blocks.get(0, 0, 0), 999);
        assert_eq!(cloned.get(0, 0, 0), 1);
    }

    #[test]
    fn light_sections_roundtrip_runs_and_nibbles() {
        let runs = vec![(100, 0), (50, 12), (65386, 15)];
        let light = LightSections::from_runs(&runs);
        assert_eq!(light.to_runs(), runs);
        assert_eq!(light.get_index(0), 0);
        assert_eq!(light.get_index(100), 12);
        assert_eq!(light.get_index(150), 15);
    }
}
