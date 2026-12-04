//! Immutable brush kernels exported from the original fixed-seed constructors.
use crate::terrain::Chunk;
use bevy::math::{IVec2, IVec3};
use std::io::Read;

pub(crate) struct Cell {
    pub offset: IVec3,
    pub value: u32,
}
pub(crate) type Brush = Vec<Cell>;
pub(crate) type Brushes = Vec<Vec<Brush>>;

fn take<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], &'static str> {
    let (word, rest) = input
        .split_first_chunk::<N>()
        .ok_or("Truncated brush data")?;
    *input = rest;
    Ok(*word)
}

fn count(input: &mut &[u8], minimum_size: usize) -> Result<usize, &'static str> {
    let count = u32::from_le_bytes(take(input)?) as usize;
    if count > input.len() / minimum_size {
        return Err("Brush count exceeds the remaining data");
    }
    Ok(count)
}

pub(crate) fn decode(compressed: &[u8], groups: usize) -> Result<Brushes, String> {
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(compressed)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Cannot decompress brush data: {error}"))?;
    let mut input = bytes.as_slice();
    if take::<4>(&mut input)? != *b"T24B" || count(&mut input, 4)? != groups {
        return Err("Invalid brush header or group count".into());
    }
    let mut result = Vec::with_capacity(groups);
    for _ in 0..groups {
        let brushes = count(&mut input, 4)?;
        if brushes == 0 {
            return Err("Empty brush group".into());
        }
        let mut group = Vec::with_capacity(brushes);
        for _ in 0..brushes {
            let cells = count(&mut input, 7)?;
            let mut brush = Vec::with_capacity(cells);
            for _ in 0..cells {
                let [x, y, z] = take(&mut input)?.map(|component| i32::from(component as i8));
                let value = u32::from_le_bytes(take(&mut input)?);
                brush.push(Cell {
                    offset: IVec3::new(x, y, z),
                    value,
                });
            }
            group.push(brush);
        }
        result.push(group);
    }
    if !input.is_empty() {
        return Err("Trailing brush data".into());
    }
    Ok(result)
}

pub(crate) fn paint(
    chunk: &mut Chunk,
    key: IVec2,
    center: IVec3,
    brush: &Brush,
    only: Option<u16>,
) {
    let center = center - IVec3::new(key.x * 16, 0, key.y * 16);
    for cell in brush {
        let p = center + cell.offset;
        if (0..16).contains(&p.x)
            && (0..256).contains(&p.y)
            && (0..16).contains(&p.z)
            && only.is_none_or(|id| chunk.id(p.x, p.y, p.z) == id && chunk.data(p.x, p.y, p.z) == 0)
        {
            chunk.set_value(p.x, p.y, p.z, cell.value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn brush_decoder_reads_signed_cells_and_rejects_truncated_or_trailing_data() {
        let compress = |bytes: &[u8]| {
            let mut zip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            zip.write_all(bytes).unwrap();
            zip.finish().unwrap()
        };
        let mut raw = b"T24B".to_vec();
        for count in [1_u32; 3] {
            raw.extend(count.to_le_bytes());
        }
        raw.extend([255, 0, 127]);
        raw.extend(123_456_u32.to_le_bytes());
        let brushes = decode(&compress(&raw), 1).unwrap();
        assert_eq!(brushes[0][0][0].offset, IVec3::new(-1, 0, 127));
        assert_eq!(brushes[0][0][0].value, 123_456);
        assert!(decode(&compress(&raw[..raw.len() - 1]), 1).is_err());
        assert!(decode(&compress(&raw), 2).is_err());
        raw.push(0);
        assert!(decode(&compress(&raw), 1).is_err());
    }
}
