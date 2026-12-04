//! Frame-by-frame execution against the installed original's F24/1 traces.
#[cfg(test)]
use crate::{
    body_parity::reference_profiles,
    fluids::Fluids,
    locomotion::{Body, Control},
    terrain::{Chunk, Terrain},
};
#[cfg(test)]
use bevy::math::{IVec2, IVec3};
#[cfg(test)]
use serde::{Deserialize, Serialize};
#[derive(Deserialize)]
#[cfg(test)]
struct Reference {
    format: String,
    version: String,
    dt: f32,
    levels: Vec<Level>,
    queries: Vec<Query>,
    vertices: Vec<Vertex>,
    cases: Vec<Case>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Query {
    cell: [i32; 3],
    time: f64,
    height: Option<f32>,
    fluid: Option<u16>,
    flow: Option<[f32; 2]>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Vertex {
    values: [u32; 9],
    corners: [f32; 4],
    texture_offset: i32,
    top_uv: [[i16; 2]; 4],
    top_y: [f32; 4],
    top_indices: [u32; 6],
}
#[derive(Deserialize)]
#[cfg(test)]
struct Level {
    id: u16,
    level: u32,
    height: f32,
    friction: f32,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Case {
    name: String,
    template: String,
    ticks: usize,
    position: [f32; 3],
    velocity: [f32; 3],
    walk: [f32; 2],
    pitch: f32,
    idle: bool,
    grounded: bool,
    crouch: f32,
    bottom: i32,
    top: i32,
    fluid: u32,
    level: i32,
    gradient: String,
    edge: bool,
    mixed: bool,
    jumps: Vec<usize>,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Frame {
    tick: usize,
    time: f64,
    position: [f32; 3],
    velocity: [f32; 3],
    standing: Option<u32>,
    depth: f32,
    factor: f32,
    fluid: Option<u16>,
    crouch: f32,
}
#[derive(Serialize)]
#[cfg(test)]
pub struct Report {
    pub name: String,
    frames: usize,
    max_position_error: f32,
    max_velocity_error: f32,
    max_depth_error: f32,
    max_factor_error: f32,
    max_crouch_error: f32,
    state_mismatches: usize,
    first_difference: Option<String>,
}
#[cfg(test)]
impl Report {
    #[cfg(test)]
    pub fn matches(&self) -> bool {
        self.max_position_error <= 0.00002
            && self.max_velocity_error <= 0.00002
            && self.max_depth_error <= 0.00002
            && self.max_factor_error <= 0.000002
            && self.max_crouch_error == 0.
            && self.state_mismatches == 0
    }
}
#[cfg(test)]
pub fn verify() -> Result<Vec<Report>, String> {
    let reference: Reference =
        serde_json::from_slice(include_bytes!("../tests/fixtures/fluids24/reference.json"))
            .map_err(|e| e.to_string())?;
    if reference.format != "F24/1" || reference.version != "2.4.40.8" {
        return Err("Wrong fluid reference".into());
    }
    let catalog =
        crate::catalog::Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?;
    for l in reference.levels {
        if crate::fluids::level_height(l.id as u32 | l.level << 14) != Some(l.height)
            || catalog.blocks[&l.id].friction != l.friction
        {
            return Err(format!(
                "Original fluid level/friction {}:{} differs",
                l.id, l.level
            ));
        }
    }
    for v in reference.vertices {
        let actual = crate::fluids::surface_shape(v.values).ok_or("Missing fluid surface shape")?;
        if actual.heights != v.corners || actual.texture_offset != v.texture_offset {
            return Err(format!(
                "Fluid surface differs {:?}: {:?}/{:?}, texture {}/{}",
                v.values, actual.heights, v.corners, actual.texture_offset, v.texture_offset
            ));
        }
        let slot = (catalog.blocks[&((v.values[4] & 1023) as u16)].tile as i32
            + actual.texture_offset) as u32;
        for i in 0..4 {
            let u = if i == 0 || i == 3 { 0.001 } else { 0.999 };
            let tex_v = if i < 2 { 0.001 } else { 0.999 };
            let uv = crate::fluids::atlas_uv(slot, u, tex_v, true);
            if uv != v.top_uv[i].map(|n| n as f32 / 32767.) || 65. + actual.heights[i] != v.top_y[i]
            {
                return Err(format!(
                    "Original generated fluid vertex {i} differs: UV {:?}/{:?}, y {}/{}",
                    uv,
                    v.top_uv[i],
                    65. + actual.heights[i],
                    v.top_y[i]
                ));
            }
        }
        let mut triangles = [0; 6];
        for (dst, src) in triangles.chunks_mut(3).zip(v.top_indices.chunks(3)) {
            dst.copy_from_slice(&[3 - src[0], 3 - src[2], 3 - src[1]]);
        }
        if triangles != crate::fluids::TOP_TRIANGLES {
            return Err("Original water quad diagonal differs".into());
        }
    }
    let mut world = Terrain::new(42, true);
    for cx in -3..=3 {
        for cz in -3..=3 {
            let mut chunk = Chunk::empty();
            for x in 0..16 {
                for z in 0..16 {
                    for y in 65..=68 {
                        chunk.set_value(x, y, z, 18 | if y == 68 { 16 << 14 } else { 0 });
                    }
                }
            }
            world.chunks.insert(IVec2::new(cx, cz), chunk);
        }
    }
    for (p, v) in [
        (IVec3::new(0, 65, 0), 232),
        (IVec3::new(0, 68, 0), 92 | 16 << 14),
        (IVec3::new(1, 68, 0), 18 | 23 << 14),
        (IVec3::new(2, 68, 0), 18 | 31 << 14),
        (IVec3::new(3, 254, 0), 18),
        (IVec3::new(3, 255, 0), 18),
    ] {
        world.edit(p, v);
    }
    let mut fluids = Fluids::default();
    for (i, q) in reference.queries.into_iter().enumerate() {
        let p = IVec3::from_array(q.cell);
        let s = crate::fluids::surface(&world, p);
        let flow = fluids.flow(&world, p, q.time).map(|v| v.to_array());
        if s.map(|v| v.0) != q.height || s.map(|v| v.1) != q.fluid || flow != q.flow {
            return Err(format!(
                "Fluid query {i} at {:?}: surface {:?}/{:?}, flow {:?}/{:?}",
                q.cell,
                s,
                (q.height, q.fluid),
                flow,
                q.flow
            ));
        }
    }
    let mut reports = Vec::new();
    for c in reference.cases {
        let mut world = Terrain::new(42, true);
        for (&id, b) in &catalog.blocks {
            world.collidable[id as usize] = b.collidable;
            world.friction[id as usize] = b.friction;
            world.no_smooth_rise[id as usize] = b.no_smooth_rise;
        }
        for cx in -3..=3 {
            for cz in -3..=3 {
                let mut chunk = Chunk::empty();
                for x in 0..16 {
                    for z in 0..16 {
                        chunk.set(x, 64, z, 3);
                        let wx = cx * 16 + x;
                        let wz = cz * 16 + z;
                        for y in c.bottom..=c.top {
                            if c.edge && wx > 2 {
                                continue;
                            }
                            let level = match c.gradient.as_str() {
                                "x" => ((wx + 1000) % 8).clamp(0, 6),
                                "diagonal" => ((wx + wz + 2000) % 8).clamp(0, 6),
                                _ => c.level,
                            };
                            let data = level | if y == c.top { 16 } else { 0 };
                            let id = if c.mixed && y >= 67 { 92 } else { c.fluid };
                            chunk.set_value(x, y, z, id | (data as u32) << 14);
                        }
                    }
                }
                world.chunks.insert(IVec2::new(cx, cz), chunk);
            }
        }
        let mut body = Body {
            position: c.position,
            velocity: c.velocity,
            profile: *reference_profiles()?
                .get(&c.template)
                .ok_or_else(|| format!("Missing reference fluid body {}", c.template))?,
            standing: if c.grounded { Some(3) } else { None },
            crouch: c.crouch,
            target_crouch: c.crouch,
            ..Default::default()
        };
        let mut fluids = Fluids::default();
        let mut report = Report {
            name: c.name,
            frames: c.frames.len(),
            max_position_error: 0.,
            max_velocity_error: 0.,
            max_depth_error: 0.,
            max_factor_error: 0.,
            max_crouch_error: 0.,
            state_mismatches: 0,
            first_difference: None,
        };
        if report.frames != c.ticks {
            return Err("Incomplete fluid trace".into());
        }
        for f in c.frames {
            let input = Control {
                axes: [c.walk[0], 0., -c.walk[1]],
                pitch: c.pitch,
                jump: c.jumps.contains(&f.tick),
                walk_order: !c.idle,
                fluid_phase: 17.,
                ..Default::default()
            };
            body.drive(&world, &input, reference.dt);
            body.integrate(&world, &input, reference.dt, &mut [], &mut fluids, f.time);
            let mut difference = false;
            for axis in 0..3 {
                let p = (body.position[axis] - f.position[axis]).abs();
                let v = (body.velocity[axis] - f.velocity[axis]).abs();
                report.max_position_error = report.max_position_error.max(p);
                report.max_velocity_error = report.max_velocity_error.max(v);
                difference |= p > 0.00002 || v > 0.00002;
            }
            report.max_depth_error = report
                .max_depth_error
                .max((body.immersion_depth - f.depth).abs());
            report.max_factor_error = report
                .max_factor_error
                .max((body.immersion_factor - f.factor).abs());
            report.max_crouch_error = report.max_crouch_error.max((body.crouch - f.crouch).abs());
            if body.standing != f.standing || body.immersion_fluid != f.fluid {
                report.state_mismatches += 1;
                difference = true;
            }
            if (body.immersion_factor - f.factor).abs() > 0.000002 {
                difference = true;
            }
            if difference && report.first_difference.is_none() {
                report.first_difference = Some(format!(
                    "tick {}: pos {:?}/{:?}, vel {:?}/{:?}, immersion {:?}/{:?}",
                    f.tick,
                    body.position,
                    f.position,
                    body.velocity,
                    f.velocity,
                    (
                        body.immersion_depth,
                        body.immersion_factor,
                        body.immersion_fluid
                    ),
                    (f.depth, f.factor, f.fluid)
                ));
            }
        }
        reports.push(report);
    }
    Ok(reports)
}
pub fn prepare_course(core: &mut crate::authority::Core) {
    crate::movement_parity::prepare_course(core);
    for x in -6..=22 {
        for z in -6..=14 {
            core.edit(bevy::math::IVec3::new(x, 64, z), 3);
            for y in 65..=74 {
                core.edit(bevy::math::IVec3::new(x, y, z), 0);
            }
        }
    }
    for x in -2..=10 {
        for z in -4..=4 {
            for y in 65..=68 {
                let wall = x == -2 || x == 10 || z == -4 || z == 4;
                core.edit(
                    bevy::math::IVec3::new(x, y, z),
                    if wall {
                        3
                    } else {
                        18 | if y == 68 { 16 << 14 } else { 0 }
                    },
                );
            }
        }
    }
    for x in -6..=-3 {
        for z in -4..=4 {
            for y in 65..=68 {
                core.edit(bevy::math::IVec3::new(x, y, z), 3);
            }
        }
    }
    // A second, shallow pool and a stepped current make level height and drift visible.
    for x in 13..=19 {
        for z in -3..=3 {
            core.edit(
                bevy::math::IVec3::new(x, 65, z),
                18 | ((16 + (x - 13).min(6)) as u32) << 14,
            );
        }
    }
    core.simulation
        .set_spawn_point([-3.5, 69. + crate::locomotion::EYE, 0.5]);
    let course_spawn = core.simulation.spawn_point();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.configure_player(player_id, |a| {
            a.view.position = course_spawn;
            a.body = None;
        });
    }
}
#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn original_fluid_frames() {
        let reports = super::verify().unwrap();
        std::fs::write(
            "validation/fluids24-report.json",
            serde_json::to_vec_pretty(&reports).unwrap(),
        )
        .unwrap();
        let bad: Vec<_> = reports.iter().filter(|r| !r.matches()).collect();
        assert!(
            bad.is_empty(),
            "{}",
            serde_json::to_string_pretty(&bad).unwrap()
        );
    }
}
