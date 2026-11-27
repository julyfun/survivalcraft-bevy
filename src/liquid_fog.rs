//! Original SubsystemSky liquid haze, byte color map and visibility parameters.
use crate::{
    terrain::{Terrain, key},
    water_view::{self, Depths},
};
use bevy::math::Vec3;
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Water,
    Magma,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fog {
    pub kind: Kind,
    pub color: [u8; 4],
    pub start: f32,
    pub density: f32,
    pub fog_density: f32,
    pub bottom: f32,
    pub top: f32,
    pub vertical: f32,
    pub sky_visible: bool,
}
pub fn water_color(temperature: i32, humidity: i32) -> [u8; 4] {
    let t = (temperature.clamp(0, 15) as f32 / 8.).clamp(0., 1.);
    let h = ((humidity.clamp(0, 15) - 4) as f32 / 10.).clamp(0., 1.);
    let ends = [
        [0_f32, 0., 120.],
        [0., 80., 100.],
        [0., 40., 85.],
        [0., 113., 97.],
    ];
    let mut color = [0; 4];
    for i in 0..3 {
        let a = (ends[0][i] + (ends[1][i] - ends[0][i]) * t) as u8;
        let b = (ends[2][i] + (ends[3][i] - ends[2][i]) * t) as u8;
        color[i] = (f32::from(a) + (f32::from(b) - f32::from(a)) * h) as u8;
    }
    color[3] = 255;
    color
}
pub fn parameters(
    depths: Depths,
    temperature: i32,
    humidity: i32,
    y: i32,
    sky: f32,
    enabled: bool,
) -> Option<Fog> {
    let (kind, color, density) = if depths.water > 0. {
        let raw = water_color(temperature + crate::thermal::height_adjustment(y), humidity);
        let humidity = 1. + (0.5 - 1.) * (humidity as f32 / 15.);
        let depth = 1. + (0.2 - 1.) * (0.075 * (depths.water - 2.)).clamp(0., 1.);
        let light = 0.33 + (1. - 0.33) * sky;
        let scale = 0.66 * depth * light;
        let color = [
            (f32::from(raw[0]) * scale) as u8,
            (f32::from(raw[1]) * scale) as u8,
            (f32::from(raw[2]) * scale) as u8,
            raw[3],
        ];
        (
            Kind::Water,
            color,
            0.25 + (0.1 - 0.25) * (humidity * depth * light),
        )
    } else if depths.magma > 0. {
        (Kind::Magma, [255, 80, 0, 255], 10.)
    } else {
        return None;
    };
    Some(Fog {
        kind,
        color,
        start: 0.,
        density: if enabled { density } else { 0. },
        fog_density: 0.,
        bottom: 0.,
        top: 1.,
        vertical: 1.,
        sky_visible: false,
    })
}
pub fn sample(world: &Terrain, eye: Vec3, time: f64) -> Option<Fog> {
    let p = eye.floor().as_ivec3();
    let depths = water_view::depths(world, eye);
    let (t, h) = world.chunks.get(&key(p)).map_or((0, 0), |c| {
        c.climate[((p.x & 15) + 16 * (p.z & 15)) as usize]
    });
    parameters(
        depths,
        (i32::from(t) + world.environment.season_temperature).max(0),
        (i32::from(h) + world.environment.season_humidity).max(0),
        p.y,
        world.environment.sky_at(time),
        true,
    )
}
impl Fog {
    pub fn haze(&self, distance: f32) -> f32 {
        (self.density * (distance - self.start)).clamp(0., 1.)
    }
}
pub fn verify() -> Result<serde_json::Value, String> {
    #[derive(Deserialize)]
    struct Probe {
        distance: f32,
        factor: f32,
    }
    #[derive(Deserialize)]
    struct Sample {
        id: u16,
        temperature: i32,
        humidity: i32,
        eye: [f32; 3],
        sky: f32,
        enabled: bool,
        water: f32,
        magma: f32,
        color: [u8; 4],
        start: f32,
        density: f32,
        fog_density: f32,
        bottom: f32,
        fog_top: f32,
        vertical: f32,
        sky_visible: bool,
        probes: Vec<Probe>,
    }
    #[derive(Deserialize)]
    struct Reference {
        palette: Vec<[u8; 4]>,
        samples: Vec<Sample>,
    }
    let data: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../tests/fixtures/liquidfog24/reference.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut probes = 0;
    let mut max_factor_error = 0_f32;
    for (i, color) in data.palette.iter().enumerate() {
        if water_color((i % 16) as i32, (i / 16) as i32) != *color {
            differences.push(format!("palette {i}"));
        }
    }
    for (i, s) in data.samples.iter().enumerate() {
        let fog = parameters(
            Depths {
                water: s.water,
                magma: s.magma,
            },
            s.temperature,
            s.humidity,
            s.eye[1].floor() as i32,
            s.sky,
            s.enabled,
        )
        .ok_or("Missing liquid fog")?;
        let expected = Fog {
            kind: if s.id == 92 { Kind::Magma } else { Kind::Water },
            color: s.color,
            start: s.start,
            density: s.density,
            fog_density: s.fog_density,
            bottom: s.bottom,
            top: s.fog_top,
            vertical: s.vertical,
            sky_visible: s.sky_visible,
        };
        if fog != expected {
            differences.push(format!("sample {i}: {fog:?} vs {expected:?}"));
        }
        for p in &s.probes {
            let error = (fog.haze(p.distance) - p.factor).abs();
            max_factor_error = max_factor_error.max(error);
            if error != 0. {
                differences.push(format!("sample {i} distance {} error {error}", p.distance));
            }
            probes += 1;
        }
    }
    Ok(
        serde_json::json!({"palette":data.palette.len(),"samples":data.samples.len(),"probes":probes,"maximum_factor_error":max_factor_error,"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_liquid_sky_parameters_and_haze() {
        let r = super::verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
