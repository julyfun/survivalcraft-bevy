//! Interaction expectations produced by original Block.Raycast / GetPlacementValue.
#[cfg(test)]
use crate::{
    shapes,
    terrain::{Chunk, Terrain},
};
use bevy::math::IVec3;
#[cfg(test)]
use bevy::math::{IVec2, Vec3};
#[cfg(test)]
use serde::Deserialize;
#[derive(Deserialize)]
#[cfg(test)]
struct Reference {
    blocks: Vec<Block>,
    placements: Vec<Placement>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Block {
    id: u16,
    variants: Vec<Variant>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Variant {
    data: u32,
    rays: Vec<Ray>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Ray {
    start: [f32; 3],
    direction: [f32; 3],
    distance: Option<f32>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Placement {
    item: u32,
    target: u32,
    face: usize,
    height: f32,
    forward: [f32; 3],
    value: u32,
    merge: bool,
}
#[cfg(test)]
pub fn verify() -> Result<serde_json::Value, String> {
    let reader = flate2::read::GzDecoder::new(
        &include_bytes!("../tests/fixtures/shapes24/interactions.json.gz")[..],
    );
    let reference: Reference = serde_json::from_reader(reader).map_err(|e| e.to_string())?;
    let mut world = Terrain::new(42, true);
    world.chunks.insert(IVec2::ZERO, Chunk::empty());
    let cell = IVec3::new(0, 70, 0);
    let mut rays = 0;
    let mut misses = 0;
    let mut variants = 0;
    for block in reference.blocks {
        for v in block.variants {
            let value = u32::from(block.id) | (v.data << 14);
            if shapes::variant(value).is_none() {
                return Err(format!("Missing original shape {value}"));
            }
            world.edit(cell, value);
            variants += 1;
            for ray in v.rays {
                let start = cell.as_vec3() + Vec3::from_array(ray.start);
                let hit = world.ray_hit(start, Vec3::from_array(ray.direction));
                let actual = hit.as_ref().map(|h| h.point.distance(start));
                if hit.as_ref().is_some_and(|h| h.cell != cell)
                    || match (actual, ray.distance) {
                        (None, None) => false,
                        (Some(a), Some(b)) => (a - b).abs() > 0.00002,
                        _ => true,
                    }
                {
                    return Err(format!(
                        "Original ray mismatch id {} variant {} start {:?}: {actual:?} != {:?}",
                        block.id, v.data, ray.start, ray.distance
                    ));
                }
                rays += 1;
                misses += usize::from(actual.is_none());
            }
        }
    }
    let count = reference.placements.len();
    for p in reference.placements {
        let actual = shapes::placement(
            p.item,
            p.target,
            p.face,
            p.height,
            Vec3::from_array(p.forward),
        );
        if actual != (p.value, p.merge) {
            return Err(format!(
                "Original placement mismatch item {} target {} face {} height {}: {actual:?} != {:?}",
                p.item,
                p.target,
                p.face,
                p.height,
                (p.value, p.merge)
            ));
        }
    }
    Ok(
        serde_json::json!({"variants":variants,"original_ray_cases":rays,"rays_through_empty_shape":misses,"original_placement_cases":count,"all_matched":true}),
    )
}
/// An isolated playable gallery; never edits the user's regular world save.
pub fn prepare_course(core: &mut crate::authority::Core) {
    crate::movement_parity::prepare_course(core);
    for x in -5..=28 {
        for z in -12..=18 {
            core.edit(IVec3::new(x, 64, z), 3);
            for y in 65..=70 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    // Continuous ascending route. Original rotation 3 has its high edge toward +X.
    for z in -1..=1 {
        core.edit(IVec3::new(2, 65, z), 49 | (3 << 14));
        core.edit(IVec3::new(3, 65, z), 3);
        core.edit(IVec3::new(3, 66, z), 49 | (3 << 14));
        for x in 4..=7 {
            for y in 65..=66 {
                core.edit(IVec3::new(x, y, z), 3);
            }
        }
    }
    // Twenty-four separated stair variants retain their explicit corner data.
    for data in 0..24 {
        core.edit(
            IVec3::new(10 + 2 * (data % 8), 65, -6 + 3 * (data / 8)),
            49 | ((data as u32) << 14),
        );
    }
    // All nine slab materials, lower and upper, and a painted wooden stair.
    for (i, id) in [52, 53, 54, 55, 70, 75, 95, 136, 259]
        .into_iter()
        .enumerate()
    {
        for top in 0..2 {
            core.edit(
                IVec3::new(2 + 2 * i as i32, 65, 6 + 2 * top),
                id | ((top as u32) << 14),
            );
        }
    }
    core.edit(IVec3::new(4, 65, 4), 49 | ((32 | (14 << 6)) << 14));
    // Two perpendicular straight stairs must form an outer corner on the server.
    core.edit(IVec3::new(6, 65, 4), 49);
    core.edit(IVec3::new(6, 65, 3), 49 | (1 << 14));
    // Observation platform, with a walkable three-metre staircase down toward +Z.
    for x in -5..=-2 {
        for z in -12..=-10 {
            for y in 65..=67 {
                core.edit(IVec3::new(x, y, z), 3);
            }
        }
    }
    for (z, y) in [(-9, 67), (-8, 66), (-7, 65)] {
        for x in -4..=-3 {
            for support in 65..y {
                core.edit(IVec3::new(x, support, z), 3);
            }
            core.edit(IVec3::new(x, y, z), 49);
        }
    }
    core.simulation
        .set_spawn_point([-3.5, 68. + crate::locomotion::EYE, -10.5]);
    let course_spawn = core.simulation.spawn_point();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.configure_player(player_id, |actor| {
            actor.view.position = course_spawn;
            actor.view.yaw = -2.;
            actor.view.pitch = -0.35;
            actor.body = None;
        });
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_shapes_ray_and_placement() {
        super::verify().unwrap();
    }
}
