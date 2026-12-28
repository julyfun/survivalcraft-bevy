//! Headless regression comparison against recorded terrain snapshots.
use sc_world::{
    generation,
    terrain::Chunk,
};
use sc_world::geography::Geography;
use bevy::math::IVec2;
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use std::{io::Read, path::Path};

#[derive(Deserialize)]
struct Manifest {
    format: String,
    version: String,
    cases: Vec<Case>,
}
#[derive(Deserialize)]
struct Case {
    seed: i32,
    chunk: [i32; 2],
    pass: u8,
    file: String,
}
#[derive(Debug, Serialize)]
pub struct Difference {
    world: [i32; 3],
    field: &'static str,
    expected: u32,
    actual: u32,
}
#[derive(Debug, Serialize)]
pub struct Report {
    seed: i32,
    chunk: [i32; 2],
    pub pass: u8,
    expected_digest: String,
    actual_digest: String,
    content_differences: usize,
    data_differences: usize,
    climate_differences: usize,
    // Light is inspected separately: it is not stored in the current Chunk model.
    reference_nonzero_light_cells: usize,
    first_difference: Option<Difference>,
}
impl Report {
    pub fn matches(&self) -> bool {
        self.first_difference.is_none()
    }
}

pub fn fixture_path() -> std::path::PathBuf {
    Path::new(env!("SC_WORKSPACE_ROOT")).join("tests/fixtures/terrain24")
}

pub fn verify(path: &Path) -> Result<Vec<Report>, Box<dyn std::error::Error>> {
    let manifest: Manifest = match std::fs::File::open(path.join("manifest.json.gz")) {
        Ok(file) => serde_json::from_reader(GzDecoder::new(file))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            serde_json::from_reader(std::fs::File::open(path.join("manifest.json"))?)?
        }
        Err(error) => return Err(error.into()),
    };
    if manifest.format != "T24P/1" || manifest.version != "2.4.40.8" {
        return Err("Unsupported terrain reference version".into());
    }
    let mut reports = Vec::new();
    for case in manifest.cases {
        let mut bytes = Vec::new();
        GzDecoder::new(std::fs::File::open(path.join(&case.file))?).read_to_end(&mut bytes)?;
        if bytes.len() != 20 + 65536 * 4 + 512 || &bytes[..4] != b"T24P" {
            return Err(format!("Invalid snapshot {}", case.file).into());
        }
        let words = bytes.as_chunks::<4>().0;
        let word = |index| u32::from_le_bytes(words[index]);
        if word(1) != case.seed as u32
            || word(2) != case.chunk[0] as u32
            || word(3) != case.chunk[1] as u32
            || word(4) != u32::from(case.pass)
            || !(1..=4).contains(&case.pass)
        {
            return Err(format!("Snapshot metadata mismatch {}", case.file).into());
        }
        let geo = Geography::new(case.seed as u32, Default::default());
        let actual = generation::continent_through_pass(
            &geo,
            case.seed as u32,
            IVec2::from_array(case.chunk),
            case.pass,
        );
        reports.push(compare(&case, &bytes, &actual));
    }
    Ok(reports)
}

fn compare(case: &Case, bytes: &[u8], actual: &Chunk) -> Report {
    let words = bytes.as_chunks::<4>().0;
    let mut report = Report {
        seed: case.seed,
        chunk: case.chunk,
        pass: case.pass,
        expected_digest: String::new(),
        actual_digest: String::new(),
        content_differences: 0,
        data_differences: 0,
        climate_differences: 0,
        reference_nonzero_light_cells: 0,
        first_difference: None,
    };
    let mut expected_hash = 0xcbf29ce484222325u64;
    let mut actual_hash = expected_hash;
    let hash = |value: u32, state: &mut u64| {
        for byte in value.to_le_bytes() {
            *state = (*state ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
    };
    for z in 0..16 {
        for x in 0..16 {
            for y in 0..256 {
                let offset = 5 + (y + 256 * (x + 16 * z)) as usize;
                let expected = u32::from_le_bytes(words[offset]);
                let value = u32::from(actual.id(x, y, z)) | (actual.data(x, y, z) << 14);
                hash(expected & !0x3c00, &mut expected_hash);
                hash(value, &mut actual_hash);
                report.reference_nonzero_light_cells += usize::from(expected & 0x3c00 != 0);
                for (field, a, b, count) in [
                    (
                        "contents",
                        expected & 1023,
                        value & 1023,
                        &mut report.content_differences,
                    ),
                    (
                        "data",
                        expected >> 14,
                        value >> 14,
                        &mut report.data_differences,
                    ),
                ] {
                    if a != b {
                        *count += 1;
                        report.first_difference.get_or_insert(Difference {
                            world: [case.chunk[0] * 16 + x, y, case.chunk[1] * 16 + z],
                            field,
                            expected: a,
                            actual: b,
                        });
                    }
                }
            }
            let offset = 20 + 65536 * 4 + 2 * (x + 16 * z) as usize;
            let (temperature, humidity) = actual.climate[(x + 16 * z) as usize];
            for (field, a, b) in [
                ("temperature", bytes[offset], temperature),
                ("humidity", bytes[offset + 1], humidity),
            ] {
                hash(u32::from(a), &mut expected_hash);
                hash(u32::from(b), &mut actual_hash);
                if a != b {
                    report.climate_differences += 1;
                    report.first_difference.get_or_insert(Difference {
                        world: [case.chunk[0] * 16 + x, 0, case.chunk[1] * 16 + z],
                        field,
                        expected: u32::from(a),
                        actual: u32::from(b),
                    });
                }
            }
        }
    }
    report.expected_digest = format!("fnv1a64:{expected_hash:016x}");
    report.actual_digest = format!("fnv1a64:{actual_hash:016x}");
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_world::terrain::Terrain;

    #[test]
    fn original_all_four_passes_match_every_field() {
        let reports = verify(&fixture_path()).unwrap();
        assert_eq!(reports.len(), 624);
        let failures: Vec<_> = reports.iter().filter(|r| !r.matches()).collect();
        assert!(
            failures.is_empty(),
            "{}",
            serde_json::to_string_pretty(&failures).unwrap()
        );
        assert!(reports.iter().all(|r| r.reference_nonzero_light_cells == 0));
    }

    #[test]
    fn gameplay_chunks_do_not_depend_on_loading_order() {
        let keys = [
            IVec2::new(-1, -1),
            IVec2::new(0, -1),
            IVec2::new(-1, 0),
            IVec2::ZERO,
            IVec2::new(-9, 0),
            IVec2::new(32, 32),
            IVec2::new(-8, 0),
            IVec2::new(-9, 1),
            IVec2::new(-8, 1),
            IVec2::new(-1, -9),
            IVec2::new(0, -9),
            IVec2::new(-9, -9),
            IVec2::new(0, 32),
            IVec2::new(0, 72),
            IVec2::new(0, 105),
            IVec2::new(2, 111),
            IVec2::new(3, 34),
            IVec2::new(3, 77),
            IVec2::new(3, 84),
            IVec2::new(11, 65),
            IVec2::new(8, 125),
            IVec2::new(11, 123),
            IVec2::new(29, 58),
            IVec2::new(33, 64),
            IVec2::new(49, 144),
            IVec2::new(128, 241),
        ];
        for seed in [9217, 0, 42, u32::MAX, i32::MAX as u32, i32::MIN as u32] {
            let mut forward = Terrain::new(seed, false);
            let mut reverse = Terrain::new(seed, false);
            for key in keys {
                forward.ensure(key);
            }
            for key in keys.into_iter().rev() {
                reverse.ensure(key);
            }
            for key in keys {
                let a = &forward.chunks[&key];
                let b = &reverse.chunks[&key];
                assert_eq!(a.climate, b.climate);
                for z in 0..16 {
                    for x in 0..16 {
                        for y in 0..256 {
                            assert_eq!(
                                (a.id(x, y, z), a.data(x, y, z)),
                                (b.id(x, y, z), b.data(x, y, z)),
                                "seed={seed} chunk={key} local=({x},{y},{z})"
                            );
                        }
                    }
                }
            }
        }
    }
}
