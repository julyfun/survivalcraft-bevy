//! Original gauge geometry for all four wall faces and every integer fluid height.
use serde::Deserialize;
use std::sync::OnceLock;
#[derive(Deserialize)]
pub struct Gauge {
    pub data: u32,
    pub reading: i32,
    pub boxes: Vec<[f32; 6]>,
    pub vertices: Vec<[f32; 9]>,
    pub indices: Vec<u32>,
}
#[derive(Deserialize)]
struct Reference {
    cases: Vec<Gauge>,
}
fn data() -> Result<&'static Reference, &'static String> {
    static DATA: OnceLock<Result<Reference, String>> = OnceLock::new();
    DATA.get_or_init(|| {
        let data: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
            include_bytes!("../../../data/thermometer24.json.gz").as_slice(),
        ))
        .map_err(|error| format!("Cannot load thermometer geometry: {error}"))?;
        if data.cases.len() != 84
            || data.cases.iter().enumerate().any(|(index, gauge)| {
                gauge.data as usize != index / 21 || gauge.reading as usize != index % 21
            })
        {
            return Err("Thermometer geometry does not cover all faces and readings".into());
        }
        Ok(data)
    })
    .as_ref()
}

pub fn validate_metadata() -> Result<(), String> {
    data().map(|_| ()).map_err(String::clone)
}

pub fn gauge(data_bits: u32, reading: i32) -> Option<&'static Gauge> {
    let table = data().ok()?;
    let face = (data_bits < 4).then_some(data_bits as usize)?;
    table.cases.get(face * 21 + reading.clamp(0, 20) as usize)
}
pub fn boxes(value: u32) -> Option<&'static [[f32; 6]]> {
    (value & 1023 == 120).then(|| gauge(value >> 14, 8).map_or(&[][..], |g| g.boxes.as_slice()))
}
