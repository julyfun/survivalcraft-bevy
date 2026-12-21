//! Sparse section snapshots. Palette length selects dense, uniform, 4-bit or 8-bit storage.
use super::*;
use crate::{
    horizon::{Cover, MAX_LAYERS, Sample, Samples, Tile, TileKey, solid},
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
// Protocol 84 carries a complete grid and at most a 512 m interval.
fn check_tile(key: TileKey) -> io::Result<()> {
    if !key.valid() || key.step > 512 {
        return Err(io::Error::other("Invalid horizon tile"));
    }
    Ok(())
}

fn check_layer(bottom: u16, s: Sample, ceiling: &mut u16) -> io::Result<()> {
    if bottom > s.height
        || s.height.saturating_add(s.cover as u16) >= *ceiling
        || s.block_value & 0x3c00 != 0
        || !solid((s.block_value & 1023) as u16)
    {
        return Err(io::Error::other("Invalid horizon interval"));
    }
    *ceiling = bottom;
    Ok(())
}

fn write_columns(out: &mut Vec<u8>, samples: &Samples) -> io::Result<()> {
    out.reserve(Tile::SINGLE_BYTES - 19);
    for i in 0..256 {
        out.extend(samples.header(i));
        let mut ceiling = sc_core::WORLD_HEIGHT as u16;
        for (bottom, s) in samples.layers(i) {
            check_layer(bottom, s, &mut ceiling)?;
            out.extend(s.height.to_le_bytes());
            out.extend(s.block_value.to_le_bytes());
            if bottom != 0 {
                out.extend(bottom.to_le_bytes());
            }
        }
    }
    Ok(())
}

fn read_columns(mut src: &[u8], known: &[u8; 32]) -> io::Result<Samples> {
    let mut samples = Samples::default();
    for i in 0..256 {
        let [climate, flags] = take(&mut src).map_err(io::Error::other)?;
        if known[i / 8] & (1 << (i % 8)) == 0 {
            if [climate, flags] != [0; 2] {
                return Err(io::Error::other("Invalid unknown column"));
            }
            continue;
        }
        let count = usize::from(flags & 7);
        if count > MAX_LAYERS || (flags & 127) >> (3 + count) != 0 || count == 0 && flags != 0 {
            return Err(io::Error::other("Invalid horizon column"));
        }
        let mut layers = [(0, Sample::default()); MAX_LAYERS];
        let mut ceiling = sc_core::WORLD_HEIGHT as u16;
        for (n, layer) in layers[..count].iter_mut().enumerate() {
            let height = word(&mut src).map_err(io::Error::other)?;
            let block_value = u32::from_le_bytes(take(&mut src).map_err(io::Error::other)?);
            let cover = Cover::from_flags(flags, n);
            let bottom = if n + 1 == count && flags & 128 == 0 {
                0
            } else {
                let y = word(&mut src).map_err(io::Error::other)?;
                if y == 0 {
                    return Err(io::Error::other("Redundant horizon bottom"));
                }
                y
            };
            let s = Sample {
                height,
                block_value,
                climate,
                cover,
            };
            check_layer(bottom, s, &mut ceiling)?;
            *layer = (bottom, s);
        }
        samples.insert(i, climate, &layers[..count]);
    }
    if !src.is_empty() {
        return Err(io::Error::other("Trailing horizon data"));
    }
    Ok(samples)
}

const MAX_BODY: usize = 32 + 256 * (2 + 8 * MAX_LAYERS);

impl Samples {
    fn body(&self) -> io::Result<Vec<u8>> {
        let mut raw = vec![0; 32];
        for i in 0..256 {
            raw[i / 8] |= u8::from(self.known(i)) << (i % 8);
        }
        write_columns(&mut raw, self)?;
        Ok(raw)
    }

    pub fn compress(&self) -> io::Result<Vec<u8>> {
        use std::io::Write;
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        z.write_all(&self.body()?)?;
        z.finish()
    }

    pub fn decompress(bytes: &[u8]) -> io::Result<Self> {
        use flate2::{Decompress, FlushDecompress, Status};
        let mut z = Decompress::new(true);
        let mut raw = Vec::with_capacity(MAX_BODY + 1);
        if bytes.len() > 9 * 1024
            || z.decompress_vec(bytes, &mut raw, FlushDecompress::Finish)? != Status::StreamEnd
            || z.total_in() != bytes.len() as u64
            || raw.len() > MAX_BODY
        {
            return Err(io::Error::other("Invalid compressed horizon data"));
        }
        let mut src = raw.as_slice();
        let known = take(&mut src).map_err(io::Error::other)?;
        read_columns(src, &known)
    }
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
            check_tile(t.key)?;
            if !t.samples.complete() {
                return Err(io::Error::other("Incomplete horizon tile"));
            }
            out.extend(t.key.step.to_le_bytes());
            write_columns(out, &t.samples)?;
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
        check_tile(key)?;
        let samples = read_columns(src, &[255; 32])?;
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
    fn cached_columns_are_canonical_and_bounded() {
        let mut samples = Samples::default();
        samples.insert(1, 12, &[]);
        let mut encoded = samples.compress().unwrap();
        let copy = Samples::decompress(&encoded).unwrap();
        assert_eq!(samples, copy);
        assert!(!copy.known(0) && copy.known(1));
        assert!(Samples::decompress(&encoded[..encoded.len() - 1]).is_err());
        encoded.push(0);
        assert!(Samples::decompress(&encoded).is_err());
        let mut raw = samples.body().unwrap();
        raw[32] = 1;
        assert!(read_columns(&raw[32..], &[0; 32]).is_err());
        for (count, len) in [(1, 2080), (4, 8736)] {
            let mut samples = Samples::default();
            let mut runs = [80, 60, 40, 20].map(|height| {
                (
                    height,
                    Sample {
                        height,
                        block_value: 3,
                        ..Default::default()
                    },
                )
            });
            if count == 1 {
                runs[0].0 = 0;
            }
            for i in 0..256 {
                samples.insert(i, 12, &runs[..count]);
            }
            assert_eq!(samples.body().unwrap().len(), len);
            assert_eq!(
                Samples::decompress(&samples.compress().unwrap()).unwrap(),
                samples
            );
        }
        use std::io::Write;
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        z.write_all(&[0; MAX_BODY + 1]).unwrap();
        assert!(Samples::decompress(&z.finish().unwrap()).is_err());
    }
    #[test]
    fn horizon_tile_frame() {
        use bevy::math::IVec2;
        let mut tile = Arc::new(Tile {
            key: TileKey::at(IVec2::new(-1, 8192), 512),
            revision: u64::MAX,
            samples: Samples::default(),
        });
        assert_eq!(tile.key.tile_xz, IVec2::new(-1, 1));
        assert!(write_message(&mut Vec::new(), &ServerMessage::HorizonTile(tile.clone())).is_err());
        let snow = Sample {
            height: (sc_core::WORLD_HEIGHT - 2) as u16,
            block_value: 0xfedc_8123,
            climate: pack_climate((13, 6)),
            cover: Cover::Snow,
        };
        let samples = &mut Arc::get_mut(&mut tile).unwrap().samples;
        for i in 0..256 {
            samples.insert(i, snow.climate, &[(0, snow)]);
        }
        let mut frame = Vec::new();
        write_message(&mut frame, &ServerMessage::HorizonTile(tile)).unwrap();
        assert_eq!(frame.len(), 19 + 256 * 8);
        assert_eq!(frame.len(), Tile::SINGLE_BYTES);
        assert_eq!(
            &frame[frame.len() - 8..],
            &[0xd6, 9, 0xfe, 0x3f, 0x23, 0x81, 0xdc, 0xfe]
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
                assert_eq!(t.samples.top(255), Some(snow));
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
        frame[21..23].copy_from_slice(&(sc_core::WORLD_HEIGHT as u16 - 1).to_le_bytes());
        assert!(read_message(&frame).is_err());
    }

    #[test]
    fn horizon_intervals_are_bounded_and_ordered() {
        let mut samples = Samples::default();
        let layers = [90, 60, 30, 0].map(|bottom| {
            (
                bottom,
                Sample {
                    height: bottom + 4,
                    block_value: 3,
                    cover: Cover::Snow,
                    climate: 0xca,
                },
            )
        });
        for n in 0..=4 {
            samples.insert(n, 0xca, &layers[4 - n..]);
        }
        samples.insert(5, 0xca, &layers[..1]);
        for i in 6..256 {
            samples.insert(i, 0, &[]);
        }
        let mut frame = Vec::new();
        let tile = Arc::new(Tile {
            key: TileKey::at(bevy::math::IVec2::ZERO, 1),
            revision: 1,
            samples,
        });
        write_message(&mut frame, &ServerMessage::HorizonTile(tile.clone())).unwrap();
        assert_eq!(frame.len(), 19 + 2 + 8 + 16 + 24 + 32 + 10 + 250 * 2);
        let ServerMessage::HorizonTile(copy) = read_message(&frame).unwrap() else {
            panic!()
        };
        assert_eq!(tile.samples, copy.samples);
        let pair = 19 + 2 + 8;
        let mut changed = frame.clone();
        changed[pair + 12] = 4;
        let ServerMessage::HorizonTile(lower) = read_message(&changed).unwrap() else {
            panic!()
        };
        assert_eq!(lower.samples.top(2), tile.samples.top(2));
        assert_ne!(lower.samples, tile.samples);
        for (offset, value) in [
            (1, 5),
            (1, 0x22),
            (3, 64),
            (4, 0),
            (4, 61),
            (4, 19),
            (5, 4),
            (8, 35),
            (8, 0),
            (10, 30),
            (10, 29),
            (10, 60),
        ] {
            let mut bad = frame.clone();
            bad[pair + offset] = value;
            assert!(read_message(&bad).is_err(), "{offset} {value}");
        }
        for flags in [8, 128] {
            frame[20] = flags;
            assert!(read_message(&frame).is_err());
        }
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
