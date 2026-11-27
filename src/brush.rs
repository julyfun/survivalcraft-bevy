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

pub(crate) fn decode(compressed: &[u8]) -> Brushes {
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(compressed)
        .read_to_end(&mut bytes)
        .expect("embedded brush data");
    assert_eq!(&bytes[..4], b"T24B");
    let mut pos = 4;
    let word = |pos: &mut usize| {
        let n = u32::from_le_bytes(bytes[*pos..*pos + 4].try_into().unwrap());
        *pos += 4;
        n as usize
    };
    let result = (0..word(&mut pos))
        .map(|_| {
            (0..word(&mut pos))
                .map(|_| {
                    (0..word(&mut pos))
                        .map(|_| {
                            let offset = IVec3::new(
                                bytes[pos] as i8 as i32,
                                bytes[pos + 1] as i8 as i32,
                                bytes[pos + 2] as i8 as i32,
                            );
                            pos += 3;
                            Cell {
                                offset,
                                value: word(&mut pos) as u32,
                            }
                        })
                        .collect()
                })
                .collect()
        })
        .collect();
    assert_eq!(pos, bytes.len());
    result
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
