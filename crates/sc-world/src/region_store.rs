//! A metadata commit selects immutable index tables in the 16×16-chunk region files.
//! The index inside each file maps chunk slots to sparse, chunk-local cell values.
use bevy::math::{IVec2, IVec3};
use flate2::{Compression, bufread::ZlibDecoder, write::ZlibEncoder};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    io::{Read, Write},
    path::{Path, PathBuf},
};

const MAGIC: &[u8; 4] = b"SCB2";
const SLOTS: usize = 256;
pub const HEADER: usize = 4 + SLOTS * 8;
pub const RECORD: usize = 8;
const MAX_PAYLOAD: usize = crate::sections::CHUNK_CELLS * RECORD;
// The high bit of the size field distinguishes compressed payloads from raw records.
const COMPRESSED: u32 = 1 << 31;

#[derive(Clone, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Index(BTreeMap<String, Location>);

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
pub struct Location {
    pub file: String,
    table: u32,
    bytes: u32,
}

impl Index {
    pub fn validate(&self) -> Result<(), String> {
        for (region, location) in &self.0 {
            let coordinate = region
                .strip_prefix("r.")
                .and_then(|key| key.split_once('.'))
                .and_then(|(x, z)| Some(IVec2::new(x.parse().ok()?, z.parse().ok()?)));
            let generation = location
                .file
                .strip_prefix(region)
                .and_then(|tail| tail.strip_prefix('.'))
                .and_then(|tail| tail.strip_suffix(".dat"));
            if coordinate.is_none_or(|key| region_name(key) != *region)
                || generation
                    .is_none_or(|id| id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()))
                || location.table < 4
                || location
                    .table
                    .checked_add((HEADER - 4) as u32)
                    .is_none_or(|end| end > location.bytes)
            {
                return Err("Invalid terrain region index".into());
            }
        }
        Ok(())
    }

    pub fn location(&self, region: &str) -> Option<&Location> {
        self.0.get(region)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn bytes(&self) -> u64 {
        self.0
            .values()
            .map(|location| u64::from(location.bytes))
            .sum()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn retires_file_from(&self, previous: &Self) -> bool {
        previous.0.iter().any(|(region, location)| {
            self.location(region)
                .is_none_or(|current| current.file != location.file)
        })
    }
}

pub type Edits = HashMap<IVec2, HashMap<IVec3, u32>>;

#[derive(Default)]
pub struct Store {
    directory: PathBuf,
    pub index: Index,
    pub pending: Edits,
}

pub fn directory(save: &Path) -> PathBuf {
    save.with_extension("regions")
}

pub fn region_name(region: IVec2) -> String {
    format!("r.{}.{}", region.x, region.y)
}

pub fn locate(chunk: IVec2) -> (IVec2, usize) {
    (chunk >> 4, ((chunk.x & 15) + 16 * (chunk.y & 15)) as usize)
}

impl Store {
    pub fn open(save: &Path, index: Index) -> Result<Self, String> {
        index.validate()?;
        Ok(Self {
            directory: directory(save),
            index,
            ..Self::default()
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn bind(&mut self, save: &Path) -> Result<(), String> {
        let expected = directory(save);
        if self.directory.as_os_str().is_empty() {
            self.directory = expected;
        } else if self.directory != expected {
            return Err("Terrain belongs to a different world save".into());
        }
        Ok(())
    }

    fn stored_cells(&self, key: IVec2) -> Result<BTreeMap<u32, u32>, String> {
        let (region, slot) = locate(key);
        let Some(location) = self.index.location(&region_name(region)) else {
            return Ok(BTreeMap::new());
        };
        let mut file = File::open(&self.directory, &location.file)?;
        let entry = file.entry(location, slot)?;
        file.cells(entry)
    }

    pub fn verify_chunk(&self, key: IVec2) -> Result<(), String> {
        self.stored_cells(key).map(|_| ())
    }

    /// Keep only the region tables and unsaved edits needed by a background reader.
    pub fn snapshot(&self, keys: impl Iterator<Item = IVec2>) -> Self {
        let mut snapshot = Self {
            directory: self.directory.clone(),
            ..Self::default()
        };
        for key in keys {
            let region = region_name(locate(key).0);
            if let Some(location) = self.index.location(&region) {
                snapshot
                    .index
                    .0
                    .entry(region)
                    .or_insert_with(|| location.clone());
            }
            if let Some(edits) = self.pending.get(&key) {
                snapshot.pending.insert(key, edits.clone());
            }
        }
        snapshot
    }

    pub fn visit_edits(
        &self,
        key: IVec2,
        mut apply: impl FnMut(i32, i32, i32, u32),
    ) -> Result<(), String> {
        for (cell, value) in self.stored_cells(key)? {
            let (x, y, z) = crate::sections::cell_coords(cell);
            apply(x, y, z, value);
        }
        if let Some(pending) = self.pending.get(&key) {
            for (&p, &value) in pending {
                apply(p.x & 15, p.y, p.z & 15, value);
            }
        }
        Ok(())
    }

    pub fn stage(&self) -> Result<Index, String> {
        let mut regions: BTreeMap<_, BTreeMap<_, _>> = BTreeMap::new();
        for (&key, edits) in &self.pending {
            let (region, slot) = locate(key);
            regions
                .entry(region_name(region))
                .or_default()
                .insert(slot, edits);
        }
        let mut index = self.index.clone();
        let result = (|| {
            for (region, edits) in regions {
                let previous = self.index.location(&region);
                let mut file = previous
                    .map(|location| File::open(&self.directory, &location.file))
                    .transpose()?;
                let plan = Plan::build(file.as_mut(), previous, edits)?;
                let name = if plan.append_at.is_some() {
                    previous
                        .ok_or("Missing previous terrain region")?
                        .file
                        .clone()
                } else {
                    let mut random = [0; 16];
                    getrandom::fill(&mut random).map_err(|e| e.to_string())?;
                    format!("{region}.{:032x}.dat", u128::from_le_bytes(random))
                };
                let location = Location {
                    file: name,
                    table: plan.table,
                    bytes: plan.bytes,
                };
                plan.write(&self.directory, &location.file, file.as_mut())?;
                index.0.insert(region, location);
            }
            if !self.pending.is_empty() {
                sync_directory(&self.directory)?;
            }
            Ok(())
        })();
        if let Err(error) = result {
            self.remove_unused(&index, &self.index, &Index::default());
            return Err(error);
        }
        Ok(index)
    }

    pub fn remove_unused(&self, retired: &Index, current: &Index, baseline: &Index) {
        for (region, location) in &retired.0 {
            let has_file = |index: &Index| {
                index
                    .location(region)
                    .is_some_and(|active| active.file == location.file)
            };
            if !has_file(current) && !has_file(baseline) {
                remove(&self.directory, &location.file);
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Entry {
    offset: u32,
    pub size: u32,
    pub compressed: bool,
}

impl Entry {
    fn decode(bytes: &[u8]) -> Result<Self, String> {
        let [a, b, c, d, e, f, g, h] = *bytes else {
            return Err("Truncated terrain region index".into());
        };
        let offset = u32::from_le_bytes([a, b, c, d]);
        let encoded_size = u32::from_le_bytes([e, f, g, h]);
        let compressed = encoded_size & COMPRESSED != 0;
        let size = encoded_size & !COMPRESSED;
        if (size == 0 && (offset != 0 || compressed))
            || (size != 0
                && (offset < HEADER as u32
                    || size as usize > MAX_PAYLOAD
                    || (!compressed && !(size as usize).is_multiple_of(RECORD))
                    || offset.checked_add(size).is_none()))
        {
            return Err("Invalid terrain chunk extent".into());
        }
        Ok(Self {
            offset,
            size,
            compressed,
        })
    }

    fn encode(self, header: &mut Vec<u8>) {
        let size = if self.compressed {
            self.size | COMPRESSED
        } else {
            self.size
        };
        header.extend_from_slice(&self.offset.to_le_bytes());
        header.extend_from_slice(&size.to_le_bytes());
    }

    fn check_bounds(self, location: &Location) -> Result<Self, String> {
        let end = self.offset + self.size;
        if end > location.bytes
            || (self.offset < location.table + (HEADER - 4) as u32 && end > location.table)
        {
            return Err(
                "Terrain chunk extent overlaps its index or exceeds the committed file".into(),
            );
        }
        Ok(self)
    }
}

enum Part {
    Copy(Entry),
    Cells(Vec<u8>),
}

struct Plan {
    header: Vec<u8>,
    parts: Vec<Part>,
    append_at: Option<u32>,
    table: u32,
    bytes: u32,
}

impl Plan {
    fn build(
        mut previous: Option<&mut File>,
        location: Option<&Location>,
        mut changes: BTreeMap<usize, &HashMap<IVec3, u32>>,
    ) -> Result<Self, String> {
        let mut entries = [Entry::default(); SLOTS];
        let mut append_at = None;
        if let (Some(file), Some(location)) = (previous.as_mut(), location) {
            for (entry, bytes) in entries.iter_mut().zip(
                file.read(location.table, (HEADER - 4) as u32)?
                    .as_chunks::<8>()
                    .0,
            ) {
                *entry = Entry::decode(bytes)?.check_bounds(location)?;
            }
            let live = entries.iter().map(|entry| u64::from(entry.size)).sum();
            append_at = file.append_position(live)?;
        }
        let mut header = Vec::with_capacity(HEADER);
        if append_at.is_none() {
            header.extend_from_slice(MAGIC);
        }
        let mut parts = Vec::new();
        let mut offset = append_at.unwrap_or(HEADER as u32);
        for (slot, entry) in entries.into_iter().enumerate() {
            let mut output = entry;
            if let Some(edits) = changes.remove(&slot) {
                let mut cells = if let Some(file) = previous.as_mut() {
                    file.cells(entry)?
                } else {
                    BTreeMap::new()
                };
                cells.extend(edits.iter().map(|(&cell, &value)| {
                    (crate::sections::cell_index(cell.x, cell.y, cell.z), value)
                }));
                let mut bytes = Vec::with_capacity(cells.len() * RECORD);
                for (cell, value) in cells {
                    bytes.extend_from_slice(&cell.to_le_bytes());
                    bytes.extend_from_slice(&(value & !0x3c00).to_le_bytes());
                }
                let mut compressed = false;
                if bytes.len() >= 32 {
                    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
                    encoder
                        .write_all(&bytes)
                        .map_err(|error| error.to_string())?;
                    let packed = encoder.finish().map_err(|error| error.to_string())?;
                    if packed.len() < bytes.len() {
                        bytes = packed;
                        compressed = true;
                    }
                }
                output = Entry {
                    offset,
                    size: bytes.len() as u32,
                    compressed,
                };
                offset += output.size;
                parts.push(Part::Cells(bytes));
            } else if append_at.is_none() && entry.size != 0 {
                output.offset = offset;
                offset += entry.size;
                parts.push(Part::Copy(entry));
            }
            output.encode(&mut header);
        }
        let table = if append_at.is_some() { offset } else { 4 };
        let bytes = if append_at.is_some() {
            offset + (HEADER - 4) as u32
        } else {
            offset
        };
        Ok(Self {
            header,
            parts,
            append_at,
            table,
            bytes,
        })
    }
}

impl File {
    pub fn entry(&mut self, location: &Location, slot: usize) -> Result<Entry, String> {
        Entry::decode(&self.read(location.table + slot as u32 * 8, 8)?)?.check_bounds(location)
    }

    pub fn cells(&mut self, entry: Entry) -> Result<BTreeMap<u32, u32>, String> {
        let mut cells = BTreeMap::new();
        if entry.size != 0 {
            let mut bytes = self.read(entry.offset, entry.size)?;
            if entry.compressed {
                let mut decoder = ZlibDecoder::new(bytes.as_slice());
                let mut decoded = Vec::new();
                (&mut decoder)
                    .take((MAX_PAYLOAD + 1) as u64)
                    .read_to_end(&mut decoded)
                    .map_err(|_| "Invalid compressed terrain chunk")?;
                if decoded.len() > MAX_PAYLOAD
                    || decoded.is_empty()
                    || !decoder.get_ref().is_empty()
                {
                    return Err("Invalid compressed terrain chunk length".into());
                }
                bytes = decoded;
            }
            let (records, tail) = bytes.as_chunks::<RECORD>();
            if !tail.is_empty() {
                return Err("Invalid terrain chunk record length".into());
            }
            for &[a, b, c, d, e, f, g, h] in records {
                let cell = u32::from_le_bytes([a, b, c, d]);
                let value = u32::from_le_bytes([e, f, g, h]);
                if cell as usize >= crate::sections::CHUNK_CELLS
                    || value & 0x3c00 != 0
                    || cells.insert(cell, value).is_some()
                {
                    return Err("Invalid terrain cell record".into());
                }
            }
        }
        Ok(cells)
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[path = "region_store/native.rs"]
mod backend;
#[cfg(target_arch = "wasm32")]
#[path = "region_store/browser.rs"]
mod backend;
pub use backend::{File, sync_directory};
use backend::remove;
