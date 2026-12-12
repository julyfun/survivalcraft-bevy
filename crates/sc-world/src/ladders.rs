//! Original ladder geometry and exact packed-value face transparency tables.
use crate::shapes::BlockShape;
use serde::Deserialize;
use std::sync::OnceLock;
fn geometry() -> Result<&'static [BlockShape; 2], &'static serde_json::Error> {
    static DATA: OnceLock<Result<[BlockShape; 2], serde_json::Error>> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(include_str!("../../../data/ladder-shapes24.json")))
        .as_ref()
}

pub fn block(id: u16) -> Option<&'static BlockShape> {
    if !matches!(id, 59 | 213) {
        return None;
    }
    geometry().ok()?.iter().find(|b| b.id == id)
}
#[derive(Deserialize, PartialEq)]
pub struct Faces {
    pub id: u16,
    pub period: u32,
    pub runs: Vec<[u32; 2]>,
}
fn profiles() -> Result<&'static Vec<Faces>, &'static String> {
    static DATA: OnceLock<Result<Vec<Faces>, String>> = OnceLock::new();
    DATA.get_or_init(|| {
        let profiles: Vec<Faces> =
            serde_json::from_str(include_str!("../../../data/face-transparency24.json"))
                .map_err(|error| format!("Cannot load face transparency: {error}"))?;
        for p in &profiles {
            if p.period == 0
                || p.runs.last().is_none_or(|run| run[0] != p.period)
                || p.runs.windows(2).any(|runs| runs[0][0] >= runs[1][0])
            {
                return Err(format!(
                    "Invalid face transparency table for block {}",
                    p.id
                ));
            }
        }
        Ok(profiles)
    })
    .as_ref()
}

pub fn validate_metadata() -> Result<(), String> {
    geometry().map_err(|error| format!("Cannot load ladder geometry: {error}"))?;
    profiles().map(|_| ()).map_err(String::clone)
}

pub fn face_transparent(value: u32, face: usize) -> Option<bool> {
    if face >= 6 {
        return None;
    }
    let id = (value & 1023) as u16;
    let Some(p) = profiles().ok()?.iter().find(|p| p.id == id) else {
        return Some(true);
    };
    let data = (value >> 14) % p.period;
    let i = p.runs.partition_point(|r| r[0] <= data);
    let mask = p.runs.get(i)?[1];
    if mask & (1 << (face + 6)) != 0 {
        return None;
    }
    Some(mask & (1 << face) != 0)
}

pub fn verify_faces() -> Result<serde_json::Value, String> {
    #[derive(Deserialize)]
    struct Reference {
        face_profiles: Vec<Faces>,
    }
    let source: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        &sc_core::test_fixtures::include_fixture_bytes!("ladders24/reference.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut queries = 0;
    let mut invalid = 0u64;
    if profiles().map_err(String::clone)? != &source.face_profiles {
        differences.push("Source transparency table differs".to_string());
    }
    for p in &source.face_profiles {
        let mut run = 0;
        for data in 0..p.period {
            if data >= p.runs[run][0] {
                run += 1;
            }
            let mask = p.runs[run][1];
            for face in 0..6 {
                let wanted = if mask & (1 << (face + 6)) != 0 {
                    invalid += u64::from(262144 / p.period);
                    None
                } else {
                    Some(mask & (1 << face) != 0)
                };
                let actual = face_transparent(u32::from(p.id) | (data << 14), face);
                if actual != wanted && differences.len() < 20 {
                    differences.push(format!("face {} data {data} face {face}", p.id));
                }
                queries += 1;
            }
        }
        for face in 0..6 {
            let wanted = face_transparent(u32::from(p.id) | ((262143 % p.period) << 14), face);
            if face_transparent(u32::from(p.id) | (262143 << 14), face) != wanted {
                differences.push(format!("high data {}", p.id));
            }
        }
    }
    Ok(
        serde_json::json!({"registered_blocks":source.face_profiles.len(),"source_calls":source.face_profiles.len()*262144*6,"source_invalid_index_exceptions":invalid,"replayed_period_queries":queries,"differences":differences}),
    )
}
pub fn verify_device() -> Result<serde_json::Value, String> {
    #[derive(Deserialize)]
    struct Sample {
        input: f32,
        volume: f32,
        pitch: f32,
    }
    #[derive(Deserialize)]
    struct Reference {
        cases: Vec<Sample>,
    }
    let source: Reference =
        serde_json::from_slice(sc_core::test_fixtures::include_json!("ladders24/device.json"))
            .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    for (i, s) in source.cases.iter().enumerate() {
        if crate::material_audio::engine_volume(s.input) != s.volume
            || crate::material_audio::engine_pitch(s.input) != s.pitch
        {
            differences.push(i);
        }
    }
    Ok(
        serde_json::json!({"setter_pairs":source.cases.len(),"differences":differences,"original_device_playback":false}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_audio_device_volume_and_pitch_setters() {
        let report = super::verify_device().unwrap();
        assert_eq!(report["differences"], serde_json::json!([]), "{report}");
    }

    #[test]
    fn original_packed_face_transparency_periods() {
        let report = super::verify_faces().unwrap();
        assert_eq!(report["differences"], serde_json::json!([]), "{report}");
    }
}
