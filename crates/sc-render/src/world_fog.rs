//! Original point opacity for drawn pickables/projectiles (not a fog-color mix).
use crate::air_fog::Fog;
use bevy::math::Vec3;
pub fn item_alpha(
    fog: &Fog,
    eye: Vec3,
    point: Vec3,
    direction: Vec3,
    pickable: bool,
    visibility: f32,
) -> Option<u8> {
    let delta = point - eye;
    let distance = sc_world::explosions::length(delta);
    if pickable {
        let range = visibility.min(48.);
        let forward = direction.dot(delta);
        if distance > range || forward < -0.5 || forward > range {
            return None;
        }
        let factor = (1. - fog.factor(eye.to_array(), point.to_array(), true))
            * (0.25 * (range - distance)).clamp(0., 1.);
        Some((255. * factor) as u8)
    } else {
        if distance >= visibility {
            return None;
        }
        Some((255. * (1. - fog.factor(eye.to_array(), point.to_array(), true))) as u8)
    }
}
pub fn verify() -> Result<serde_json::Value, String> {
    #[derive(serde::Deserialize)]
    struct Draw {
        projectile: bool,
        vertices: usize,
        alpha: Option<u8>,
    }
    #[derive(serde::Deserialize)]
    struct Sample {
        input: crate::air_fog::Input,
        point: [f32; 3],
        draws: Vec<Draw>,
    }
    #[derive(serde::Deserialize)]
    struct Reference {
        samples: Vec<Sample>,
    }
    let data: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        &sc_core::test_fixtures::include_fixture_bytes!("worldfog24/reference.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut visible_draws = 0;
    let mut culled_draws = 0;
    for (i, s) in data.samples.iter().enumerate() {
        let fog = crate::air_fog::parameters(&s.input);
        for d in &s.draws {
            let alpha = item_alpha(
                &fog,
                Vec3::from_array(s.input.eye),
                Vec3::from_array(s.point),
                Vec3::from_array(s.input.direction),
                !d.projectile,
                s.input.visibility,
            );
            if d.vertices > 0 {
                visible_draws += 1;
                if alpha != d.alpha {
                    differences.push(format!(
                        "sample {i} projectile {}: {alpha:?} != {:?}",
                        d.projectile, d.alpha
                    ));
                }
            } else {
                culled_draws += 1;
                if !d.projectile && alpha.is_some() {
                    differences.push(format!("sample {i} pickable range cull"));
                }
            }
        }
    }
    Ok(
        serde_json::json!({"samples":data.samples.len(),"visible_draws":visible_draws,"culled_draws":culled_draws,"scope":"Real original queued draw alpha. Original pickable range culls checked; projectile frustum omissions are counted, not claimed reproduced by this opacity function.","differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_world_item_fog_opacity() {
        let r = super::verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
