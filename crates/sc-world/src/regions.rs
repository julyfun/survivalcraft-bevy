use crate::terrain::Chunk;
use bevy::prelude::*;
use flate2::read::DeflateDecoder;
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

pub struct SourceWorld {
    pub path: PathBuf,
    pub seed: u32,
    pub flat: bool,
    pub position: Option<Vec3>,
    pub electric_memory: Option<sc_electric::electric_memory::Saved>,
    pub spawn_chunks: Vec<crate::natural_population::SavedChunk>,
}
impl SourceWorld {
    pub fn open(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let path = path.canonicalize()?;
        if !path.join("Regions").is_dir() {
            return Err("Expected a Survivalcraft world directory containing Regions".into());
        }
        let project = fs::read_to_string(path.join("Project.xml"))?;
        let doc = roxmltree::Document::parse(&project)?;
        let setting = |name: &str| {
            doc.descendants()
                .find(|n| n.has_tag_name("Value") && n.attribute("Name") == Some(name))
                .and_then(|n| n.attribute("Value"))
        };
        let seed = setting("WorldSeed")
            .ok_or("WorldSeed missing")?
            .parse::<i32>()? as u32;
        let flat = setting("TerrainGenerationMode").is_some_and(|mode| mode.starts_with("Flat"));
        let position = doc
            .descendants()
            .find(|n| {
                n.has_tag_name("Entity")
                    && n.attribute("Name").is_some_and(|s| s.starts_with("Player"))
            })
            .and_then(|entity| {
                entity
                    .children()
                    .find(|n| n.attribute("Name") == Some("Body"))
            })
            .and_then(|body| {
                body.children()
                    .find(|n| n.attribute("Name") == Some("Position"))
            })
            .and_then(|n| n.attribute("Value"))
            .or_else(|| setting("GlobalSpawnPosition"))
            .and_then(|s| {
                s.split(',')
                    .map(|v| v.trim().parse::<f32>())
                    .collect::<Result<Vec<_>, _>>()
                    .ok()
            })
            .and_then(|v| <[f32; 3]>::try_from(v).ok())
            .map(Vec3::from_array)
            .filter(|p| p.is_finite())
            .map(|p| p + Vec3::Y * crate::locomotion::EYE);
        let electric_memory = doc
            .descendants()
            .find(|n| n.has_tag_name("Subsystems"))
            .into_iter()
            .flat_map(|n| n.children())
            .find(|n| n.has_tag_name("Values") && n.attribute("Name") == Some("Electricity"))
            .into_iter()
            .flat_map(|n| n.children())
            .find(|n| n.has_tag_name("Value") && n.attribute("Name") == Some("VoltagesByCell"))
            .map(|n| {
                sc_electric::electric_memory::Store::import(n.attribute("Value").unwrap_or_default())
                    .map(|s| s.all())
            })
            .transpose()?;
        let original_age = setting("TotalElapsedGameTime")
            .map(str::parse::<f64>)
            .transpose()?
            .unwrap_or(0.);
        let spawn_chunks = crate::natural_import::chunks(&doc, original_age)?;
        Ok(Self {
            spawn_chunks,
            path,
            seed,
            flat,
            position,
            electric_memory,
        })
    }
    pub fn chunk(&self, k: IVec2) -> io::Result<Option<Chunk>> {
        Self::read_chunk(&self.path, k)
    }
    pub fn read_chunk(path: &Path, k: IVec2) -> io::Result<Option<Chunk>> {
        let file = path
            .join("Regions")
            .join(format!("Region {},{}.dat", k.x >> 4, k.y >> 4));
        let mut file = match File::open(file) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let invalid = |s| io::Error::new(io::ErrorKind::InvalidData, s);
        let mut magic = [0; 4];
        file.read_exact(&mut magic)?;
        if &magic != b"RGN1" {
            return Err(invalid("Expected RGN1"));
        }
        file.seek(SeekFrom::Start(
            4 + 8 * ((k.x & 15) + 16 * (k.y & 15)) as u64,
        ))?;
        let mut entry = [0u8; 8];
        file.read_exact(&mut entry)?;
        let [o0, o1, o2, o3, s0, s1, s2, s3] = entry;
        let offset = u32::from_le_bytes([o0, o1, o2, o3]);
        let size = u32::from_le_bytes([s0, s1, s2, s3]);
        if offset == 0 {
            return Ok(None);
        }
        if offset < 2052
            || size > 1048576
            || u64::from(offset) + 4 + u64::from(size) > file.metadata()?.len()
        {
            return Err(invalid("Invalid region extent"));
        }
        file.seek(SeekFrom::Start(offset.into()))?;
        file.read_exact(&mut magic)?;
        if &magic != b"CHK1" {
            return Err(invalid("Expected CHK1"));
        }
        let mut bytes = Vec::new();
        DeflateDecoder::new(file.take(size.into()))
            .take(262401)
            .read_to_end(&mut bytes)?;
        if bytes.len() > 262400 {
            return Err(invalid("Invalid inflated chunk length"));
        }
        decode(&bytes).map(Some)
    }
}
fn decode(bytes: &[u8]) -> io::Result<Chunk> {
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "Invalid chunk RLE");
    let shafts = bytes.get(..256).ok_or_else(bad)?;
    let mut out = Chunk::empty();
    for x in 0..16 {
        for z in 0..16 {
            let s = shafts[x * 16 + z];
            out.climate[x + z * 16] = (s >> 4, s & 15);
        }
    }
    let mut pos = 256;
    let mut filled = 0usize;
    while pos < bytes.len() {
        let packed = u32::from_le_bytes(
            *bytes
                .get(pos..)
                .and_then(|tail| tail.first_chunk::<4>())
                .ok_or_else(bad)?,
        );
        pos += 4;
        let short = (packed >> 10) & 15;
        let count = if short < 15 {
            short as usize + 1
        } else {
            pos += 1;
            16 + *bytes.get(pos - 1).ok_or_else(bad)? as usize
        };
        if filled + count > 65536 {
            return Err(bad());
        }
        for i in filled..filled + count {
            out.set_value(
                (i & 15) as i32,
                (i >> 8) as i32,
                ((i >> 4) & 15) as i32,
                packed & !0x3c00,
            );
        }
        filled += count;
    }
    if filled != 65536 {
        return Err(bad());
    }
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_rle_headers_return_invalid_data() {
        for length in 1..4 {
            let mut bytes = vec![0; 256 + length];
            bytes[256] = 15;
            assert_eq!(
                decode(&bytes).err().unwrap().kind(),
                io::ErrorKind::InvalidData
            );
        }
    }
    #[test]
    fn rle_shaft_order_and_extended_runs() {
        let mut raw = vec![0; 256];
        raw[2 * 16 + 5] = 0x9b;
        raw.extend_from_slice(&(263u32 | (123 << 14)).to_le_bytes());
        let mut remaining = 65535usize;
        while remaining > 0 {
            let length = remaining.min(271);
            let header = 18u32 | ((length - 1).min(15) as u32) << 10;
            raw.extend_from_slice(&header.to_le_bytes());
            if length >= 16 {
                raw.push((length - 16) as u8);
            }
            remaining -= length;
        }
        let chunk = decode(&raw).unwrap();
        assert_eq!(chunk.climate[2 + 16 * 5], (9, 11));
        assert_eq!(chunk.id(0, 0, 0), 263);
        assert_eq!(chunk.data(0, 0, 0), 123);
        assert_eq!(chunk.id(1, 0, 0), 18);
        assert_eq!(chunk.id(15, 255, 15), 18);
        raw.pop();
        assert!(decode(&raw).is_err());
    }
}
