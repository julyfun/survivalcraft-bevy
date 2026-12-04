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
pub fn gauge(data: u32, reading: i32) -> Option<&'static Gauge> {
    static DATA: OnceLock<Reference> = OnceLock::new();
    let table = DATA.get_or_init(|| {
        serde_json::from_reader(flate2::read::GzDecoder::new(
            include_bytes!("data/thermometer24.json.gz").as_slice(),
        ))
        .expect("original thermometer geometry")
    });
    table
        .cases
        .get(data as usize * 21 + reading.clamp(0, 20) as usize)
}
pub fn boxes(value: u32) -> Option<&'static [[f32; 6]]> {
    (value & 1023 == 120).then(|| gauge(value >> 14, 8).map_or(&[][..], |g| g.boxes.as_slice()))
}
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
    core.spawn = [0.5, 65. + crate::locomotion::EYE, 3.5];
    let course_spawn = core.spawn;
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
