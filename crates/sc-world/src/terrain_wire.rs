//! Compact zero-dependency VarInt RLE + Base64 wire codecs for terrain and lighting.
use crate::{sections::LightSections, terrain::Chunk};

use crate::wire_codec::*;

pub fn cell_index(x: i32, y: i32, z: i32) -> u16 {
    (((z & 15) as u16) << 12) | (((x & 15) as u16) << 8) | (y as u16 & 255)
}

pub fn cell_coords(idx: u16) -> (i32, i32, i32) {
    (
        ((idx >> 8) & 15) as i32,
        (idx & 255) as i32,
        ((idx >> 12) & 15) as i32,
    )
}

pub fn encode_chunk(runs: &[(u32, u32)], climate: &[(u8, u8)]) -> String {
    debug_assert_eq!(climate.len(), 256);
    let mut buf = Vec::with_capacity(256 + runs.len() * 3);
    for &(t, h) in climate {
        debug_assert!(t < 16 && h < 16);
        buf.push(((t & 15) << 4) | (h & 15));
    }
    for &(len, value) in runs {
        debug_assert!(len > 0 && value & 0x3c00 == 0);
        write_varint(&mut buf, len - 1);
        write_varint(&mut buf, value);
    }
    encode_base64(&buf)
}

pub fn decode_chunk(data: &str) -> Result<Chunk, String> {
    let bytes = decode_base64(data)?;
    if bytes.len() < 256 {
        return Err("Invalid chunk climate".into());
    }
    let mut climate = [(0u8, 0u8); 256];
    for (dst, &byte) in climate.iter_mut().zip(&bytes[..256]) {
        *dst = (byte >> 4, byte & 15);
    }
    let mut data = &bytes[256..];
    let mut runs = Vec::new();
    let mut total = 0usize;
    while !data.is_empty() {
        let len = read_varint::<u32>(&mut data)?
            .checked_add(1)
            .ok_or("Invalid chunk run")?;
        let value = read_varint::<u32>(&mut data)?;
        if value & 0x3c00 != 0 {
            return Err("Invalid chunk run".into());
        }
        total = total
            .checked_add(len as usize)
            .ok_or("Invalid chunk size")?;
        if total > 65536 {
            return Err("Invalid chunk size".into());
        }
        runs.push((len, value));
    }
    if total != 65536 {
        return Err("Invalid chunk size".into());
    }
    let mut chunk = Chunk::from_runs(runs);
    chunk.climate = climate;
    Ok(chunk)
}

pub fn encode_light(runs: &[(u32, u8)]) -> String {
    let mut buf = Vec::with_capacity(runs.len() * 2);
    for &(len, light) in runs {
        debug_assert!(len > 0 && light < 16);
        let packed = ((len - 1) << 4) | u32::from(light & 15);
        write_varint(&mut buf, packed);
    }
    encode_base64(&buf)
}

pub fn decode_light(data: &str) -> Result<LightSections, String> {
    let bytes = decode_base64(data)?;
    let mut data = &bytes[0..];
    let mut runs = Vec::new();
    let mut total = 0u32;
    while !data.is_empty() {
        let packed = read_varint::<u32>(&mut data)?;
        let light = (packed & 15) as u8;
        let len = (packed >> 4)
            .checked_add(1)
            .ok_or("Invalid authoritative chunk lighting")?;
        total = total
            .checked_add(len)
            .ok_or("Invalid authoritative chunk lighting")?;
        if total > 65536 {
            return Err("Invalid authoritative chunk lighting".into());
        }
        runs.push((len, light));
    }
    if total != 65536 {
        return Err("Invalid authoritative chunk lighting".into());
    }
    Ok(LightSections::from_runs(&runs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_and_light_wire_roundtrip_and_reject_corrupt_payloads() {
        let mut chunk = Chunk::empty();
        chunk.set_value(0, 0, 0, 2);
        chunk.set_value(15, 255, 15, 8 | (3 << 14));
        chunk.climate[0] = (12, 7);
        chunk.climate[255] = (3, 15);
        let encoded = encode_chunk(&chunk.network_runs(), &chunk.climate);
        let decoded = decode_chunk(&encoded).unwrap();
        assert_eq!(decoded.network_runs(), chunk.network_runs());
        assert_eq!(decoded.climate, chunk.climate);
        assert!(decode_chunk("!!!").is_err());
        assert!(decode_chunk("").is_err());

        let light_runs = vec![(65, 0), (1, 14), (1, 13), (65469, 15)];
        let encoded_light = encode_light(&light_runs);
        let decoded_light = decode_light(&encoded_light).unwrap();
        assert_eq!(decoded_light.to_runs(), light_runs);
        assert!(decode_light("").is_err());
        assert!(decode_base64("AA==").is_err());
        assert!(decode_base64("AB").is_err());
        assert_eq!(cell_coords(cell_index(13, 201, 7)), (13, 201, 7));
    }
}
