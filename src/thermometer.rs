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
            include_bytes!("data/thermometer24.json.gz").as_slice(),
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
#[cfg(feature = "client")]
pub fn prepare_course(core: &mut crate::authority::Core) -> Result<(), String> {
    use bevy::math::IVec3;
    crate::campfire_parity::prepare_course(core)?;
    for x in -4..=6 {
        for y in 65..=67 {
            for z in -2..=2 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    core.simulation.clear_tables();
    core.simulation.clear_furnaces();
    core.simulation
        .restore_meters(Some(crate::meters::State::default()))
        .unwrap_or_else(|error| core.simulation_error = Some(error));
    // Two north-facing gauges: the right one receives a campfire's heat ray.
    core.edit(IVec3::new(3, 65, 0), 209 | (15 << 14));
    for x in [-2, 2] {
        core.edit(IVec3::new(x, 65, -1), 3);
        core.edit(IVec3::new(x, 65, 0), 120);
    }
    core.simulation
        .set_spawn_point([0.5, 65. + crate::locomotion::EYE, 3.5]);
    let course_spawn = core.simulation.spawn_point();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |a| {
            a.view.position = course_spawn;
            a.view.yaw = 0.;
            a.view.pitch = -0.15;
            a.body = None;
            a.view.inventory = crate::inventory::Inventory::default();
            a.view.inventory.add_slot(0, 120, 8);
            a.view.inventory.add_slot(1, 3, 16);
            a.view.inventory.add_slot(2, 105, 8);
            a.view.selected = 3;
        })?;
    }
    core.update_meters();
    core.save()
}
