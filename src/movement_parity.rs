//! Runtime comparison of the original assembly's dry-land movement traces.
#[cfg(test)]
use crate::{
    locomotion::{Body, Control},
    terrain::Terrain,
};
#[cfg(test)]
use bevy::math::IVec2;
use bevy::math::IVec3;
#[cfg(test)]
use serde::{Deserialize, Serialize};
#[derive(Deserialize)]
#[cfg(test)]
struct Reference {
    format: String,
    version: String,
    assemblies: std::collections::BTreeMap<String, String>,
    dt: f32,
    cases: Vec<Case>,
    blocks: Vec<Rule>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Rule {
    id: usize,
    collidable: bool,
    friction: f32,
    no_smooth_rise: bool,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Case {
    name: String,
    offset: i32,
    start_x: f32,
    floor_id: u32,
    stop_tick: u32,
    jump_extra: Vec<u32>,
    ticks: u32,
    walk: [f32; 2],
    jump_tick: i32,
    obstacles: Vec<[i32; 7]>,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Frame {
    tick: u32,
    position: [f32; 3],
    velocity: [f32; 3],
    standing: Option<u32>,
}
#[derive(Serialize)]
#[cfg(test)]
pub struct Report {
    name: String,
    frames: usize,
    max_position_error: f32,
    max_velocity_error: f32,
    standing_mismatches: usize,
    max_feet_height: f32,
    stepped_on_one_metre: bool,
}
#[cfg(test)]
impl Report {
    #[cfg(test)]
    pub fn matches(&self) -> bool {
        self.max_position_error <= 0.00002
            && self.max_velocity_error <= 0.00002
            && self.standing_mismatches == 0
    }
}
#[cfg(test)]
pub fn verify() -> Result<Vec<Report>, String> {
    verify_bytes(include_bytes!(
        "../tests/fixtures/movement24/reference.json"
    ))
}
#[cfg(test)]
pub fn verify_shapes() -> Result<Vec<Report>, String> {
    verify_bytes(include_bytes!("../tests/fixtures/shapes24/reference.json"))
}
#[cfg(test)]
fn verify_bytes(bytes: &[u8]) -> Result<Vec<Report>, String> {
    let reference: Reference = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if reference.format != "M24/1"
        || reference.version != "2.4.40.8"
        || reference
            .assemblies
            .get("Survivalcraft.exe")
            .map(String::as_str)
            != Some("74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71")
    {
        return Err("Wrong movement reference format".into());
    }
    let mut reports = Vec::new();
    for case in reference.cases {
        let mut world = Terrain::new(42, true);
        world.collidable.fill(false);
        for r in &reference.blocks {
            world.collidable[r.id] = r.collidable;
            world.friction[r.id] = r.friction;
            world.no_smooth_rise[r.id] = r.no_smooth_rise;
        }
        for x in -2..=3 {
            for z in -2..=2 {
                world
                    .chunks
                    .insert(IVec2::new(x, z), crate::terrain::Chunk::empty());
            }
        }
        for x in -32..64 {
            for z in -32..48 {
                world.edit(IVec3::new(x, 64, z), case.floor_id);
            }
        }
        for [x0, y0, z0, x1, y1, z1, v] in &case.obstacles {
            for x in *x0..=*x1 {
                for y in *y0..=*y1 {
                    for z in *z0..=*z1 {
                        world.edit(IVec3::new(x + case.offset, y, z), *v as u32);
                    }
                }
            }
        }
        let mut body = Body {
            position: [case.start_x + case.offset as f32, 65., 0.5],
            velocity: [0.; 3],
            standing: Some(case.floor_id),
            ..Default::default()
        };
        let mut report = Report {
            name: case.name.clone(),
            frames: case.frames.len(),
            max_position_error: 0.,
            max_velocity_error: 0.,
            standing_mismatches: 0,
            max_feet_height: 65.,
            stepped_on_one_metre: false,
        };
        if case.frames.len() != case.ticks as usize {
            return Err("Incomplete movement trace".into());
        }
        for frame in case.frames {
            let input = Control {
                axes: if frame.tick > case.stop_tick {
                    [0.; 3]
                } else {
                    [case.walk[0], 0., -case.walk[1]]
                },
                jump: frame.tick as i32 == case.jump_tick || case.jump_extra.contains(&frame.tick),
                ..Default::default()
            };
            body.step(&world, &input, reference.dt);
            for i in 0..3 {
                report.max_position_error = report
                    .max_position_error
                    .max((body.position[i] - frame.position[i]).abs());
                report.max_velocity_error = report
                    .max_velocity_error
                    .max((body.velocity[i] - frame.velocity[i]).abs());
            }
            if body.standing != frame.standing {
                report.standing_mismatches += 1;
            }
            report.max_feet_height = report.max_feet_height.max(body.position[1]);
            if body.position[1] >= 66. - 0.00002 && body.standing.is_some() {
                report.stepped_on_one_metre = true;
            }
        }
        reports.push(report);
    }
    Ok(reports)
}
// Isolated, repeatable playable course. Main gives it a distinct save name.
pub fn prepare_course(core: &mut crate::authority::Core) {
    // Existing reference courses specify dry weather; weather courses opt in.
    core.simulation.time_mut().weather = crate::weather::State::new(core.simulation.seed());
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.terrain_mut().weather = core.simulation.time().weather.view();
    core.simulation.set_naked_spawn(true);
    core.simulation.terrain_mut().chunks.clear();
    core.simulation.terrain_mut().edits.clear();
    core.simulation.terrain_mut().dirty.clear();
    core.simulation.chunk_revisions_mut().clear();
    core.simulation.set_revision(0);
    core.simulation.clear_creatures();
    core.simulation.clear_tables();
    core.simulation.clear_furnaces();
    core.simulation.clear_furnace_chunks();
    core.simulation
        .restore_meters(Some(crate::meters::State::default()))
        .unwrap_or_else(|error| core.simulation_error = Some(error));
    core.simulation.clear_deferred_blasts();
    *core.simulation.body_space_mut() = Default::default();
    *core.simulation.fluid_samples_mut() = Default::default();
    *core.simulation.spread_state_mut() = Default::default();
    core.simulation
        .restore_pickables(crate::pickables::Pickables::new(core.simulation.seed()))
        .unwrap_or_else(|error| core.simulation_error = Some(error));
    core.simulation.clear_body_contacts();
    core.simulation
        .set_spawn_point([0.5, 65. + crate::locomotion::EYE, 0.5]);
    core.simulation.time_mut().elapsed = 300.;
    for x in -4..=18 {
        for z in -4..=14 {
            core.edit(IVec3::new(x, 64, z), 3);
        }
    }
    for x in 2..=7 {
        for z in -2..=2 {
            core.edit(IVec3::new(x, 65, z), 3);
        }
    }
    for x in 2..=7 {
        for z in 6..=9 {
            for y in 65..=66 {
                core.edit(IVec3::new(x, y, z), 3);
            }
        }
    }
    for x in 10..=14 {
        for z in -1..=3 {
            core.edit(IVec3::new(x, 67, z), 3);
        }
    }
    let course_spawn = core.simulation.spawn_point();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.configure_player(player_id, |actor| {
            actor.vitals = Default::default();
            actor.view.vitals = (&actor.vitals).into();
            actor.vital_sounds = None;
            let clothing = crate::clothing::State::new(actor.view.id as u32);
            actor.view.clothes = (&clothing).into();
            actor.clothing = Some(clothing);
            actor.clothing_motion = false;
            actor.open_bench = None;
            actor.view.position = course_spawn;
            actor.view.yaw = -std::f32::consts::FRAC_PI_2;
            actor.view.pitch = -0.12;
            actor.view.flying = false;
            actor.view.crouch = 0.;
            actor.view.health = 1.;
            actor.view.food = 0.9;
            actor.view.air = 1.;
            actor.body = None;
            actor.view.mining = None;
        });
    }
    core.simulation.request_save(true);
}

#[cfg(test)]
mod tests {
    #[test]
    fn original_slab_and_stair_movement() {
        let reports = super::verify_shapes().unwrap();
        let bad: Vec<_> = reports.iter().filter(|r| !r.matches()).collect();
        assert!(
            bad.is_empty(),
            "{}",
            serde_json::to_string_pretty(&bad).unwrap()
        );
    }
    #[test]
    fn original_movement_frames_match() {
        let r = super::verify().unwrap();
        let bad: Vec<_> = r.iter().filter(|r| !r.matches()).collect();
        assert!(
            bad.is_empty(),
            "{}",
            serde_json::to_string_pretty(&bad).unwrap()
        );
        for name in [
            "jump_one",
            "jump_one_boundary",
            "jump_one_touching",
            "jump_one_late",
            "jump_one_negative",
            "jump_one_z",
        ] {
            assert!(
                r.iter()
                    .find(|r| r.name == name)
                    .unwrap()
                    .stepped_on_one_metre
            );
        }
        for name in ["step_one_no_jump", "jump_two", "head_bump", "jump_flat"] {
            assert!(
                !r.iter()
                    .find(|r| r.name == name)
                    .unwrap()
                    .stepped_on_one_metre
            );
        }
    }
}
