//! Sparse section snapshots. Palette length selects dense, uniform, 4-bit or 8-bit storage.
use super::*;
use crate::{
    horizon::{Cover, Sample, Samples, Tile, TileKey},
    lighting_wire::Packet,
    protocol::{ChunkData, ServerMessage},
    terrain::{Chunk, pack_climate, unpack_climate},
};
use std::io;

fn take<const N: usize>(src: &mut &[u8]) -> Result<[u8; N], String> {
    let (v, rest) = src.split_first_chunk().ok_or("Truncated terrain frame")?;
    *src = rest;
    Ok(*v)
}
fn word(src: &mut &[u8]) -> Result<u16, String> {
    Ok(u16::from_le_bytes(take(src)?))
}
fn ids(src: &mut &[u8], n: usize) -> Result<Vec<u16>, String> {
    (0..n)
        .map(|_| {
            word(src).and_then(|v| {
                if v < 1024 {
                    Ok(v)
                } else {
                    Err("Invalid block id".into())
                }
            })
        })
        .collect()
}
pub fn encode_chunk(c: &Chunk) -> Vec<u8> {
    let mut out = Vec::new();
    for v in [c.band.start, c.band.end, c.hidden.len() as u16]
        .into_iter()
        .chain(c.hidden.iter().copied())
    {
        out.extend(v.to_le_bytes());
    }
    out.extend(c.climate.map(pack_climate));
    for (&sy, s) in &c.cells.0 {
        out.extend(sy.to_le_bytes());
        let (n, ids, data): (u16, &[u16], &[u8]) = match &s.blocks {
            BlockSection::Uniform(id) => (1, std::slice::from_ref(id), &[]),
            BlockSection::Palette4 { palette, data } => {
                (palette.len() as u16, palette, data.as_slice())
            }
            BlockSection::Palette8 { palette, data } => {
                (palette.len() as u16, palette, data.as_slice())
            }
            BlockSection::Dense(cells) => (0, cells.as_slice(), &[]),
        };
        out.extend(n.to_le_bytes());
        out.extend(ids.iter().flat_map(|id| id.to_le_bytes()));
        out.extend_from_slice(data);
        out.extend((s.variants.len() as u16).to_le_bytes());
        for (&i, &v) in &s.variants {
            out.extend(i.to_le_bytes());
            out.extend(v.to_le_bytes());
        }
    }
    out
}
pub fn decode_chunk(mut src: &[u8]) -> Result<Chunk, String> {
    let mut c = Chunk::empty();
    c.band = word(&mut src)?..word(&mut src)?;
    if c.band.is_empty() || c.band.end as usize > MAX_SECTIONS {
        return Err("Invalid section range".into());
    }
    for _ in 0..word(&mut src)? {
        let sy = word(&mut src)?;
        if !c.known_section(sy) {
            return Err("Invalid hidden section".into());
        }
        c.hidden.push(sy);
    }
    c.climate = take(&mut src)?.map(unpack_climate);
    while !src.is_empty() {
        let sy = word(&mut src)?;
        if !c.known_section(sy) || c.cells.0.contains_key(&sy) {
            return Err("Invalid section".into());
        }
        let n = word(&mut src)? as usize;
        let blocks = match n {
            0 => BlockSection::Dense(
                ids(&mut src, SECTION_CELLS)?
                    .into_boxed_slice()
                    .try_into()
                    .map_err(|_| "Invalid dense section")?,
            ),
            1 => BlockSection::Uniform(ids(&mut src, 1)?[0]),
            2..=16 => {
                let palette = ids(&mut src, n)?;
                let data = Box::new(take(&mut src)?);
                if data.iter().any(|&b| usize::from((b & 15).max(b >> 4)) >= n) {
                    return Err("Invalid palette index".into());
                }
                BlockSection::Palette4 { palette, data }
            }
            17..=256 => {
                let palette = ids(&mut src, n)?;
                let data = Box::new(take(&mut src)?);
                if data.iter().any(|&b| usize::from(b) >= n) {
                    return Err("Invalid palette index".into());
                }
                BlockSection::Palette8 { palette, data }
            }
            _ => return Err("Invalid palette".into()),
        };
        let mut occupied = match blocks {
            BlockSection::Uniform(0) => 0,
            BlockSection::Uniform(_) => SECTION_CELLS as u16,
            _ => (0..SECTION_CELLS).filter(|&i| blocks.get(i) != 0).count() as u16,
        };
        let mut variants = HashMap::new();
        for _ in 0..word(&mut src)? {
            let i = word(&mut src)?;
            let v = u32::from_le_bytes(take(&mut src)?);
            if i as usize >= SECTION_CELLS
                || !(1..1 << 18).contains(&v)
                || variants.insert(i, v).is_some()
            {
                return Err("Invalid variant".into());
            }
            occupied += u16::from(blocks.get(i as usize) == 0);
        }
        if occupied == 0 {
            return Err("Empty section".into());
        }
        c.cells.0.insert(
            sy,
            Arc::new(Section {
                blocks,
                variants,
                occupied,
            }),
        );
    }
    Ok(c)
}
pub fn encode_light(l: &LightSections) -> Vec<u8> {
    let mut out = vec![l.sky];
    for (&sy, s) in &l.sections {
        out.extend(sy.to_le_bytes());
        match **s {
            LightSection::Uniform(v) => out.push(v),
            LightSection::Nibbles(ref data) => {
                out.push(16);
                out.extend_from_slice(data.as_slice());
            }
        }
    }
    out
}
pub fn decode_light(mut src: &[u8]) -> Result<LightSections, String> {
    let [sky] = take(&mut src)?;
    if sky > 15 {
        return Err("Invalid sky".into());
    }
    let mut l = LightSections::uniform(sky);
    while !src.is_empty() {
        let sy = word(&mut src)?;
        if sy as usize >= MAX_SECTIONS || l.sections.contains_key(&sy) {
            return Err("Invalid light section".into());
        }
        let s = match take(&mut src)? {
            [v @ 0..=15] => LightSection::Uniform(v),
            [16] => LightSection::Nibbles(Box::new(take(&mut src)?)),
            _ => return Err("Invalid light".into()),
        };
        l.sections.insert(sy, Arc::new(s));
    }
    Ok(l)
}
pub fn write_message(out: &mut Vec<u8>, m: &ServerMessage) -> io::Result<()> {
    let (tag, key, revision) = match m {
        ServerMessage::Chunk(c) => (0xff, c.key, c.revision),
        ServerMessage::ChunkLight(l) => (0xfe, l.key, l.revision),
        ServerMessage::ChunkDelta { key, revision, .. } => (0xfd, *key, *revision),
        ServerMessage::HorizonTile(t) => (0xfc, t.key.tile_xz.to_array(), t.revision),
        _ => return Ok(serde_json::to_writer(out, m)?),
    };
    out.push(tag);
    out.extend(key.into_iter().flat_map(i32::to_le_bytes));
    out.extend(revision.to_le_bytes());
    match m {
        ServerMessage::Chunk(c) => out.extend_from_slice(&c.data),
        ServerMessage::HorizonTile(t) => {
            out.extend(t.key.step.to_le_bytes());
            out.reserve(size_of::<Samples>());
            for s in &t.samples {
                out.extend(s.height.to_le_bytes());
                out.extend(s.block_value.to_le_bytes());
                out.extend([s.climate, s.cover as u8]);
            }
        }
        ServerMessage::ChunkLight(l) => {
            out.extend(l.terrain_revision.to_le_bytes());
            out.extend_from_slice(&l.data);
        }
        ServerMessage::ChunkDelta {
            base_revision,
            edits,
            ..
        } => {
            out.extend(base_revision.to_le_bytes());
            for (i, v) in edits {
                out.extend(i.to_le_bytes());
                out.extend(v.to_le_bytes());
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}
pub fn read_message(mut src: &[u8]) -> io::Result<ServerMessage> {
    let Some((&tag @ 0xfc..=0xff, rest)) = src.split_first() else {
        return Ok(serde_json::from_slice(src)?);
    };
    src = rest;
    let read = |s: &mut &[u8]| take(s).map_err(io::Error::other);
    let key = [
        i32::from_le_bytes(read(&mut src)?),
        i32::from_le_bytes(read(&mut src)?),
    ];
    let revision = u64::from_le_bytes(take(&mut src).map_err(io::Error::other)?);
    if tag == 0xfc {
        let key = TileKey {
            tile_xz: bevy::math::IVec2::from_array(key),
            step: word(&mut src).map_err(io::Error::other)?,
        };
        if !key.valid() || src.len() != size_of::<Samples>() {
            return Err(io::Error::other("Invalid horizon tile"));
        }
        let mut samples = [Sample::default(); 256];
        for (sample, &[lo, hi, a, b, c, d, climate, cover]) in
            samples.iter_mut().zip(src.as_chunks::<8>().0)
        {
            let height = u16::from_le_bytes([lo, hi]);
            let block_value = u32::from_le_bytes([a, b, c, d]);
            let cover = match cover {
                0 => Cover::None,
                1 => Cover::Snow,
                _ => return Err(io::Error::other("Invalid horizon cover")),
            };
            if !sc_core::is_valid_y(i32::from(height) + i32::from(cover == Cover::Snow))
                || block_value & 0x3c00 != 0
                || block_value & 1023 == 61
            {
                return Err(io::Error::other("Invalid horizon sample"));
            }
            *sample = Sample {
                height,
                block_value,
                climate,
                cover,
            };
        }
        return Ok(ServerMessage::HorizonTile(
            Tile {
                key,
                revision,
                samples,
            }
            .into(),
        ));
    }
    if tag == 0xff {
        return Ok(ServerMessage::Chunk(ChunkData {
            key,
            revision,
            data: src.to_vec(),
        }));
    }
    let base_revision = u64::from_le_bytes(take(&mut src).map_err(io::Error::other)?);
    if tag == 0xfe {
        return Ok(ServerMessage::ChunkLight(Packet {
            key,
            revision,
            terrain_revision: base_revision,
            data: src.to_vec(),
        }));
    }
    let mut edits = Vec::new();
    while !src.is_empty() {
        edits.push((
            u32::from_le_bytes(read(&mut src)?),
            u32::from_le_bytes(read(&mut src)?),
        ));
    }
    Ok(ServerMessage::ChunkDelta {
        key,
        revision,
        base_revision,
        edits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn horizon_tile_frame() {
        use bevy::math::IVec2;
        let mut tile = Tile {
            key: TileKey::at(IVec2::new(-1, 8192), 512),
            revision: u64::MAX,
            samples: [Sample::default(); 256],
        };
        assert_eq!(tile.key.tile_xz, IVec2::new(-1, 1));
        let snow = Sample {
            height: (sc_core::WORLD_HEIGHT - 2) as u16,
            block_value: 0xfedc_8123,
            climate: pack_climate((13, 6)),
            cover: Cover::Snow,
        };
        tile.samples[255] = snow;
        let mut frame = Vec::new();
        write_message(&mut frame, &ServerMessage::HorizonTile(tile.into())).unwrap();
        assert_eq!(frame.len(), 19 + 256 * 8);
        assert_eq!(frame.len(), Tile::BYTES);
        assert_eq!(
            &frame[frame.len() - 8..],
            &[0xfe, 0x3f, 0x23, 0x81, 0xdc, 0xfe, 0xd6, 1]
        );
        assert_eq!(frame[0], 0xfc);
        for step in 0..=1024u16 {
            frame[17..19].copy_from_slice(&step.to_le_bytes());
            let result = read_message(&frame);
            if [1, 2, 4, 8, 16, 32, 64, 128, 256, 512].contains(&step) {
                let ServerMessage::HorizonTile(t) = result.unwrap() else {
                    panic!()
                };
                assert_eq!(t.key.step, step);
                assert_eq!(t.key.tile_xz, IVec2::new(-1, 1));
                assert_eq!(t.revision, u64::MAX);
                assert_eq!(t.samples[255], snow);
                assert_eq!(t.samples[0], Sample::default());
            } else {
                assert!(result.is_err());
            }
        }
        frame[17..19].copy_from_slice(&1u16.to_le_bytes());
        assert!(read_message(&frame[..frame.len() - 1]).is_err());
        assert!(read_message(&frame[..19 + 256 * 7]).is_err());
        frame.push(0);
        assert!(read_message(&frame).is_err());
        frame.pop();
        frame[26] = 2;
        assert!(read_message(&frame).is_err());
        frame[26] = 0;
        frame[21] = 61;
        assert!(read_message(&frame).is_err());
        frame[21] = 0;
        frame[22] = 4;
        assert!(read_message(&frame).is_err());
        frame[22] = 0;
        frame[19..21].copy_from_slice(&(sc_core::WORLD_HEIGHT as u16).to_le_bytes());
        assert!(read_message(&frame).is_err());
    }

    #[test]
    fn sparse_binary_roundtrip() {
        let mut c = Chunk::empty();
        c.hidden.push(10);
        for (sy, count) in [(0, 4096), (500, 2), (501, 32), (1023, 300)] {
            for i in 0..count {
                let id = if sy == 0 { 3 } else { i + 1 };
                c.cells
                    .set_value(sy * SECTION_CELLS + i, id as u32 | ((i == 1) as u32) << 14);
            }
        }
        c.compact();
        let bytes = encode_chunk(&c);
        let copy = decode_chunk(&bytes).unwrap();
        assert!(!c.mesh_changes(&copy).columns.contains(&true));
        assert!(!copy.known(160));
        assert!(copy.known(176));
        assert!(decode_chunk(&bytes[..bytes.len() - 1]).is_err());
        for conflict in [10, 500] {
            c.hidden.push(conflict);
            assert!(decode_chunk(&encode_chunk(&c)).is_err());
            c.hidden.pop();
        }
        let mut l = LightSections::uniform(15);
        l.set_index(CHUNK_CELLS - 1, 4);
        assert_eq!(decode_light(&encode_light(&l)).unwrap(), l);
    }
}
