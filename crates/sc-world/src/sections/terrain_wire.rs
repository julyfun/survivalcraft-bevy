//! Sparse section snapshots. Palette length selects dense, uniform, 4-bit or 8-bit storage.
use super::*;
use crate::{
    horizon::{COMPRESSED_LIMIT, Cover, FRAGMENT, MAX_LAYERS, Reply, Sample, Samples, solid},
    material_audio::{CLIP_NAMES, Sound},
    protocol::lighting::Packet,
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
    out.reserve(256 * 8);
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

    fn revision(raw: &[u8]) -> u64 {
        let mut h = blake3::Hasher::new();
        h.update(&[1]).update(raw);
        let mut bytes = [0; 8];
        bytes.copy_from_slice(&h.finalize().as_bytes()[..8]);
        u64::from_le_bytes(bytes).max(1)
    }

    pub fn content_revision(&self) -> io::Result<u64> {
        Ok(Self::revision(&self.body()?))
    }

    pub fn encode_if_changed(&self, cached: u64) -> io::Result<(u64, Vec<u8>)> {
        let raw = self.body()?;
        let revision = Self::revision(&raw);
        Ok((
            revision,
            if revision == cached {
                Vec::new()
            } else {
                Self::deflate(&raw)?
            },
        ))
    }

    pub fn compress(&self) -> io::Result<Vec<u8>> {
        Self::deflate(&self.body()?)
    }

    fn deflate(raw: &[u8]) -> io::Result<Vec<u8>> {
        use std::io::Write;
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        z.write_all(raw)?;
        z.finish()
    }

    pub fn decompress(bytes: &[u8]) -> io::Result<Self> {
        use flate2::{Decompress, FlushDecompress, Status};
        let mut z = Decompress::new(true);
        let mut raw = Vec::with_capacity(MAX_BODY + 1);
        if bytes.len() > COMPRESSED_LIMIT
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

const SOUND: u8 = 0xfc;
const LITERAL_CLIP: u8 = u8::MAX;

pub fn write_message(out: &mut Vec<u8>, m: &ServerMessage) -> io::Result<()> {
    let (tag, key, revision) = match m {
        ServerMessage::Chunk(c) => (0xff, c.key, c.revision),
        ServerMessage::ChunkLight(l) => (0xfe, l.key, l.revision),
        ServerMessage::ChunkDelta { key, revision, .. } => (0xfd, *key, *revision),
        ServerMessage::MaterialSound(s) => {
            out.push(SOUND);
            out.extend(s.id.to_le_bytes());
            out.extend(s.at.to_le_bytes());
            let [x, y, z] = s.position;
            for value in [s.volume, s.pitch, s.pan, x, y, z, s.minimum] {
                out.extend(value.to_le_bytes());
            }
            if let Ok(i @ 0..=254) = CLIP_NAMES.binary_search(&s.name.as_str()) {
                out.push(i as u8);
            } else {
                out.push(LITERAL_CLIP);
                out.extend_from_slice(s.name.as_bytes());
            }
            return Ok(());
        }
        ServerMessage::Horizon(id, reply) => {
            out.push(0xfb);
            out.extend(id.to_le_bytes());
            match reply {
                Reply::Unchanged => out.push(0),
                Reply::Missing => out.push(1),
                Reply::Busy => out.push(2),
                Reply::Part {
                    revision,
                    total,
                    offset,
                    bytes,
                } => {
                    check_part(*revision, *total, *offset, bytes.len())?;
                    out.push(3);
                    out.extend(revision.to_le_bytes());
                    out.extend(total.to_le_bytes());
                    out.extend(offset.to_le_bytes());
                    out.extend(bytes);
                }
            }
            return Ok(());
        }
        _ => return Ok(serde_json::to_writer(out, m)?),
    };
    out.push(tag);
    out.extend(key.into_iter().flat_map(i32::to_le_bytes));
    out.extend(revision.to_le_bytes());
    match m {
        ServerMessage::Chunk(c) => out.extend_from_slice(&c.data),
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
fn check_part(rev: u64, total: u16, offset: u16, len: usize) -> io::Result<()> {
    if rev == 0
        || !(1..=FRAGMENT).contains(&len)
        || usize::from(total) > COMPRESSED_LIMIT
        || usize::from(offset) + len > usize::from(total)
    {
        return Err(io::Error::other("Invalid horizon fragment"));
    }
    Ok(())
}

pub fn read_message(mut src: &[u8]) -> io::Result<ServerMessage> {
    if let Some(mut data) = src.strip_prefix(&[SOUND]) {
        let id = u64::from_le_bytes(take(&mut data).map_err(io::Error::other)?);
        let at = f64::from_le_bytes(take(&mut data).map_err(io::Error::other)?);
        let mut values = [0.; 7];
        for value in &mut values {
            *value = f32::from_le_bytes(take(&mut data).map_err(io::Error::other)?);
        }
        if !at.is_finite() || !values.iter().all(|v| v.is_finite()) {
            return Err(io::Error::other("Invalid sound parameters"));
        }
        let [volume, pitch, pan, x, y, z, minimum] = values;
        let name = match data {
            [LITERAL_CLIP, path @ ..] => std::str::from_utf8(path).map_err(io::Error::other)?,
            [i] => CLIP_NAMES
                .get(*i as usize)
                .ok_or_else(|| io::Error::other("Unknown sound"))?,
            _ => return Err(io::Error::other("Invalid sound frame")),
        };
        return Ok(ServerMessage::MaterialSound(Sound {
            id,
            name: name.to_owned(),
            volume,
            pitch,
            pan,
            at,
            position: [x, y, z],
            minimum,
        }));
    }
    if src.first() == Some(&0xfb) {
        src = &src[1..];
        let id = u64::from_le_bytes(take(&mut src).map_err(io::Error::other)?);
        let reply = match src {
            [0] => Reply::Unchanged,
            [1] => Reply::Missing,
            [2] => Reply::Busy,
            [3, rest @ ..] => {
                let mut data = rest;
                let revision = u64::from_le_bytes(take(&mut data).map_err(io::Error::other)?);
                let total = word(&mut data).map_err(io::Error::other)?;
                let offset = word(&mut data).map_err(io::Error::other)?;
                check_part(revision, total, offset, data.len())?;
                Reply::Part {
                    revision,
                    total,
                    offset,
                    bytes: data.to_vec(),
                }
            }
            _ => return Err(io::Error::other("Invalid horizon reply")),
        };
        return Ok(ServerMessage::Horizon(id, reply));
    }
    let Some((&tag @ 0xfd..=0xff, rest)) = src.split_first() else {
        return Ok(serde_json::from_slice(src)?);
    };
    src = rest;
    let read = |s: &mut &[u8]| take(s).map_err(io::Error::other);
    let key = [
        i32::from_le_bytes(read(&mut src)?),
        i32::from_le_bytes(read(&mut src)?),
    ];
    let revision = u64::from_le_bytes(take(&mut src).map_err(io::Error::other)?);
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
    fn material_sounds_preserve_clip_identity_and_listener_parameters() {
        let mut sound = Sound {
            id: u64::MAX,
            name: String::new(),
            volume: 0.05,
            pitch: -0.15,
            pan: 0.25,
            at: 42.125,
            position: [-1., 2., 3.],
            minimum: 4.,
        };
        assert!(!sound.audible());
        sound.volume = sound.volume.next_up();
        assert!(sound.audible());
        assert!(!CLIP_NAMES.is_empty());
        let mut frame = Vec::new();
        let custom = "Audio/自定义";
        for name in CLIP_NAMES.iter().copied().chain([custom]) {
            sound.name = name.into();
            frame.clear();
            write_message(&mut frame, &ServerMessage::MaterialSound(sound.clone())).unwrap();
            assert_eq!(
                frame.len(),
                46 + if name == custom { name.len() } else { 0 }
            );
            assert!(matches!(
                read_message(&frame), Ok(ServerMessage::MaterialSound(s)) if s == sound
            ));
        }
        assert_eq!(frame[45], LITERAL_CLIP);
        frame.truncate(46);
        frame.push(0xff);
        assert!(read_message(&frame).is_err());
        frame[45] = 0;
        assert!(read_message(&frame).is_err());
        frame.pop();
        assert!(read_message(&frame).is_ok());
        for len in 0..frame.len() {
            assert!(read_message(&frame[..len]).is_err());
        }
        frame[45] = CLIP_NAMES.len().try_into().unwrap();
        assert!(read_message(&frame).is_err());
        frame[45] = 0;
        frame[9..17].copy_from_slice(&f64::NAN.to_le_bytes());
        assert!(read_message(&frame).is_err());
    }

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
    fn horizon_reply_bounds() {
        let mut bytes = Vec::new();
        write_message(
            &mut bytes,
            &ServerMessage::Horizon(
                1,
                Reply::Part {
                    revision: 9,
                    total: 4096,
                    offset: 0,
                    bytes: vec![1; 4096],
                },
            ),
        )
        .unwrap();
        assert!(read_message(&bytes).is_ok());
        for i in 0..23 {
            assert!(read_message(&bytes[..i]).is_err());
        }
        bytes.push(1);
        assert!(read_message(&bytes).is_err());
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
