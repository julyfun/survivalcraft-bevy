//! Original 2.4.40.8 stance, static recovery, ledge and camera traces.
#[cfg(test)]
use crate::{
    locomotion::{Body, Control},
    terrain::{Chunk, Terrain},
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
    blocks: Vec<Rule>,
    cases: Vec<Case>,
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
    ticks: usize,
    walk: [f32; 2],
    vertical: f32,
    yaw: f32,
    toggles: Vec<usize>,
    jump_tick: i32,
    start: [f32; 3],
    initial_crouch: f32,
    obstacles: Vec<[i32; 7]>,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Frame {
    tick: usize,
    position: [f32; 3],
    velocity: [f32; 3],
    standing: Option<u32>,
    crouch: f32,
    target: f32,
    crushed: f32,
    eye: [f32; 3],
}
#[derive(Serialize)]
#[cfg(test)]
pub struct Report {
    pub name: String,
    frames: usize,
    max_position_error: f32,
    max_velocity_error: f32,
    max_eye_error: f32,
    max_crouch_error: f32,
    max_target_error: f32,
    max_crushed_time_error: f32,
    standing_mismatches: usize,
    pub final_feet: [f32; 3],
    pub final_crouch: f32,
    pub final_crushed_time: f32,
}
#[cfg(test)]
impl Report {
    #[cfg(test)]
    pub fn matches(&self) -> bool {
        [
            self.max_position_error,
            self.max_velocity_error,
            self.max_eye_error,
            self.max_crouch_error,
            self.max_target_error,
            self.max_crushed_time_error,
        ]
        .into_iter()
        .all(|e| e <= 0.00002)
            && self.standing_mismatches == 0
    }
}
#[cfg(test)]
pub fn verify() -> Result<Vec<Report>, String> {
    let r: Reference =
        serde_json::from_slice(include_bytes!("../tests/fixtures/stance24/reference.json"))
            .map_err(|e| e.to_string())?;
    if r.format != "ST24/1"
        || r.version != "2.4.40.8"
        || r.assemblies.get("Survivalcraft.exe").map(String::as_str)
            != Some("74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71")
    {
        return Err("Wrong stance reference".into());
    }
    let mut reports = Vec::new();
    for case in r.cases {
        let mut world = Terrain::new(42, true);
        world.collidable.fill(false);
        for rule in &r.blocks {
            world.collidable[rule.id] = rule.collidable;
            world.friction[rule.id] = rule.friction;
            world.no_smooth_rise[rule.id] = rule.no_smooth_rise;
        }
        for x in -2..=3 {
            for z in -2..=2 {
                world.chunks.insert(IVec2::new(x, z), Chunk::empty());
            }
        }
        for x in -32..64 {
            for z in -32..48 {
                world.edit(IVec3::new(x, 64, z), 3);
            }
        }
        for [x0, y0, z0, x1, y1, z1, value] in case.obstacles {
            for x in x0..=x1 {
                for y in y0..=y1 {
                    for z in z0..=z1 {
                        world.edit(IVec3::new(x, y, z), value as u32);
                    }
                }
            }
        }
        let mut body = Body {
            position: case.start,
            standing: Some(3),
            crouch: case.initial_crouch,
            target_crouch: case.initial_crouch,
            ..Default::default()
        };
        let mut report = Report {
            name: case.name,
            frames: case.frames.len(),
            max_position_error: 0.,
            max_velocity_error: 0.,
            max_eye_error: 0.,
            max_crouch_error: 0.,
            max_target_error: 0.,
            max_crushed_time_error: 0.,
            standing_mismatches: 0,
            final_feet: case.start,
            final_crouch: 0.,
            final_crushed_time: 0.,
        };
        if case.frames.len() != case.ticks {
            return Err("Incomplete stance trace".into());
        }
        for frame in case.frames {
            body.step(
                &world,
                &Control {
                    axes: [case.walk[0], case.vertical, -case.walk[1]],
                    yaw: case.yaw,
                    jump: frame.tick as i32 == case.jump_tick,
                    toggle_crouch: case.toggles.contains(&frame.tick),
                    ..Default::default()
                },
                r.dt,
            );
            let eye = body.eye_with_yaw(case.yaw).to_array();
            for (a, eye_component) in eye.iter().enumerate() {
                report.max_position_error = report
                    .max_position_error
                    .max((body.position[a] - frame.position[a]).abs());
                report.max_velocity_error = report
                    .max_velocity_error
                    .max((body.velocity[a] - frame.velocity[a]).abs());
                report.max_eye_error = report
                    .max_eye_error
                    .max((*eye_component - frame.eye[a]).abs());
            }
            report.max_crouch_error = report
                .max_crouch_error
                .max((body.crouch - frame.crouch).abs());
            report.max_target_error = report
                .max_target_error
                .max((body.target_crouch - frame.target).abs());
            report.max_crushed_time_error = report
                .max_crushed_time_error
                .max((body.crushed - frame.crushed).abs());
            report.standing_mismatches += usize::from(body.standing != frame.standing);
        }
        report.final_feet = body.position;
        report.final_crouch = body.crouch;
        report.final_crushed_time = body.crushed;
        reports.push(report);
    }
    Ok(reports)
}
pub fn prepare_course(core: &mut crate::authority::Core) {
    crate::movement_parity::prepare_course(core);
    for x in -4..=20 {
        for z in -4..=14 {
            core.edit(IVec3::new(x, 64, z), 3);
            for y in 65..=69 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    for x in 3..=10 {
        for z in -2..=2 {
            core.edit(IVec3::new(x, 66, z), 3);
        }
    }
    // A parallel route offers 1.5m headroom under upper slabs.
    for x in 3..=10 {
        for z in 5..=7 {
            core.edit(IVec3::new(x, 66, z), 52 | (1 << 14));
        }
    }
    // Clearly visible test ledge, with a three-metre drop.
    for x in 13..=19 {
        for z in -3..=3 {
            for y in 62..=64 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    core.simulation
        .set_spawn_point([0.5, 65. + crate::locomotion::EYE, 0.5]);
    let course_spawn = core.simulation.spawn_point();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.configure_player(player_id, |actor| {
            actor.view.position = course_spawn;
            actor.view.yaw = -std::f32::consts::FRAC_PI_2;
            actor.view.pitch = -0.05;
            actor.view.crouch = 0.;
            actor.body = None;
        });
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_stance_recovery_and_eyes() {
        let r = super::verify().unwrap();
        let bad: Vec<_> = r.iter().filter(|r| !r.matches()).collect();
        assert!(
            bad.is_empty(),
            "{}",
            serde_json::to_string_pretty(&bad).unwrap()
        );
        let find = |name| r.iter().find(|r| r.name == name).unwrap();
        assert_eq!(find("standing_narrow_blocked").final_feet[0], 1.75);
        assert!(find("narrow_one_metre").final_feet[0] > 12.);
        assert_eq!(find("crouch_edge_x").final_feet[0], 2.17);
        assert_eq!(find("embedded_ceiling_forces_crouch").final_crouch, 1.);
        assert!(find("fully_crushed").final_crushed_time > 1.9);
    }
}
