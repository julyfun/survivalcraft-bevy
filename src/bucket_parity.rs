//! Original bucket and miner ray output, including inventory and destruction callbacks.
use crate::craft::Inventory;
#[cfg(test)]
use crate::{
    bucket, catalog::Catalog, raycast, raycast::Mode, spread::Spread, spread::WashDrop,
    terrain::Chunk, terrain::RayHit, terrain::Terrain,
};
use bevy::math::IVec3;
#[cfg(test)]
use bevy::math::{IVec2, Vec3};
#[cfg(test)]
use serde::{Deserialize, Serialize};
#[derive(Deserialize)]
#[cfg(test)]
struct Reference {
    format: String,
    version: String,
    metadata: Vec<Metadata>,
    rays: Vec<Ray>,
    cases: Vec<Case>,
    attached_boxes: Vec<Attached>,
    bucket_meshes: Vec<crate::item_models::Model>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Attached {
    id: u32,
    data: u32,
    boxes: Vec<[f32; 6]>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Metadata {
    id: usize,
    digging_transparent: bool,
    placement_transparent: bool,
    interactive: bool,
    gatherable: bool,
    cross: bool,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Ray {
    name: String,
    eye: [f32; 3],
    direction: [f32; 3],
    creative: bool,
    boxes: Vec<[i32; 7]>,
    mode: String,
    result: Expected,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Expected {
    kind: String,
    #[serde(default)]
    cell: [i32; 3],
    #[serde(default)]
    face: usize,
    #[serde(default)]
    distance: f32,
    #[serde(default)]
    point: [f32; 3],
}
#[derive(Deserialize)]
#[cfg(test)]
struct Other {
    position: [f32; 3],
    size: [f32; 3],
}
#[derive(Deserialize)]
#[cfg(test)]
struct Case {
    name: String,
    eye: [f32; 3],
    direction: [f32; 3],
    item: u32,
    boxes: Vec<[i32; 7]>,
    other: Option<Other>,
    gather: Expected,
    interaction: Expected,
    handled: bool,
    after_cells: Vec<[i32; 4]>,
    slot_value: u32,
    slot_count: u32,
    drops: Vec<WashDrop>,
}
#[derive(Serialize)]
#[cfg(test)]
pub struct Report {
    pub rays: usize,
    pub bucket_cases: usize,
    pub attached_variants: usize,
    pub item_meshes: usize,
    pub max_ray_error: f32,
    first_differences: Vec<String>,
}
#[cfg(test)]
impl Report {
    #[cfg(test)]
    pub fn matches(&self) -> bool {
        self.first_differences.is_empty()
    }
}
#[cfg(test)]
fn world(boxes: &[[i32; 7]], catalog: &Catalog) -> Terrain {
    let mut world = Terrain::new(42, true);
    for cx in -2..=2 {
        for cz in -2..=2 {
            world.chunks.insert(IVec2::new(cx, cz), Chunk::empty());
        }
    }
    for (&id, b) in &catalog.blocks {
        world.ray_flags[id as usize] = b.ray_flags;
        world.collidable[id as usize] = b.collidable;
    }
    for &[x0, y0, z0, x1, y1, z1, v] in boxes {
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    world.edit(IVec3::new(x, y, z), v as u32);
                }
            }
        }
    }
    world
}
#[cfg(test)]
fn check_ray(result: Option<&RayHit>, body: bool, expected: &Expected) -> Result<f32, String> {
    let kind = if body {
        "body"
    } else if result.is_some() {
        "terrain"
    } else {
        "miss"
    };
    if kind != expected.kind {
        return Err(format!("kind {kind}/{}", expected.kind));
    }
    let mut error = 0f32;
    if let Some(hit) = result {
        if hit.cell.to_array() != expected.cell || hit.face != expected.face {
            return Err(format!(
                "cell/face {:?}:{}/{:?}:{}",
                hit.cell, hit.face, expected.cell, expected.face
            ));
        }
        error = (hit.distance - expected.distance).abs();
        error = error.max(hit.point.distance(Vec3::from_array(expected.point)));
        if error > 0.00002 {
            return Err(format!("distance/point error {error}"));
        }
    }
    Ok(error)
}
#[cfg(test)]
pub fn verify() -> Result<Report, String> {
    let r: Reference =
        serde_json::from_slice(include_bytes!("../tests/fixtures/buckets24/reference.json"))
            .map_err(|e| e.to_string())?;
    if r.format != "BK24/1" || r.version != "2.4.40.8" {
        return Err("Wrong original bucket oracle".into());
    }
    let catalog = Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?;
    for m in r.metadata {
        let expected = u8::from(!m.digging_transparent)
            | u8::from(!m.placement_transparent || m.interactive) << 1
            | u8::from(m.gatherable) << 2;
        if let Some(b) = catalog.blocks.get(&(m.id as u16))
            && b.ray_flags != expected
        {
            return Err(format!("Ray metadata {} differs", m.id));
        }
        if m.cross != raycast::cross(m.id as u16) {
            return Err(format!("Cross class {} differs", m.id));
        }
    }
    let mut report = Report {
        rays: r.rays.len(),
        bucket_cases: r.cases.len(),
        attached_variants: r.attached_boxes.len(),
        item_meshes: r.bucket_meshes.len(),
        max_ray_error: 0.,
        first_differences: Vec::new(),
    };
    if crate::item_models::originals() != r.bucket_meshes {
        report
            .first_differences
            .push("original item mesh positions/UV/color/indices/scale differ".into());
    }
    for entry in r.attached_boxes {
        if crate::shapes::boxes(entry.id | entry.data << 14) != entry.boxes {
            report
                .first_differences
                .push(format!("attached boxes {}:{}", entry.id, entry.data));
        }
    }
    for ray in r.rays {
        let world = world(&ray.boxes, &catalog);
        let mode = match ray.mode.as_str() {
            "Digging" => Mode::Digging,
            "Gathering" => Mode::Gathering,
            _ => Mode::Interaction,
        };
        let hit = raycast::cast(
            &world,
            Vec3::from_array(ray.eye),
            Vec3::from_array(ray.direction),
            mode,
            raycast::reach(!ray.creative),
        );
        match check_ray(hit.as_ref(), false, &ray.result) {
            Ok(e) => report.max_ray_error = report.max_ray_error.max(e),
            Err(e) => {
                if report.first_differences.len() < 12 {
                    report
                        .first_differences
                        .push(format!("ray {}: {e}", ray.name));
                }
            }
        }
    }
    for case in r.cases {
        let mut world = world(&case.boxes, &catalog);
        let mut state = Spread::default();
        let eye = Vec3::from_array(case.eye);
        let dir = Vec3::from_array(case.direction);
        let bd = case.other.and_then(|b| {
            let p = Vec3::from_array(b.position);
            let size = Vec3::from_array(b.size);
            raycast::body_distance(
                eye,
                dir,
                p - Vec3::new(size.x / 2., 0., size.z / 2.),
                p + Vec3::new(size.x / 2., size.y, size.z / 2.),
                5.,
            )
        });
        let (gather, bg) =
            raycast::select(raycast::cast(&world, eye, dir, Mode::Gathering, 5.), bd);
        let (interaction, bi) =
            raycast::select(raycast::cast(&world, eye, dir, Mode::Interaction, 5.), bd);
        let mut errors = Vec::new();
        for (actual, body, expected) in [
            (gather.as_ref(), bg, &case.gather),
            (interaction.as_ref(), bi, &case.interaction),
        ] {
            if let Err(e) = check_ray(actual, body, expected) {
                errors.push(e);
            }
        }
        let mut inventory = Inventory::default();
        inventory.add(case.item, 1);
        let outcome = bucket::apply(
            &mut world,
            &catalog,
            &mut state,
            &mut inventory,
            bucket::Request {
                slot: 0,
                item: case.item,
                gather: gather.as_ref(),
                interaction: interaction.as_ref(),
                body_gather: bg,
                body_interaction: bi,
            },
        );
        if outcome.handled != case.handled {
            errors.push(format!("handled {}/{}", outcome.handled, case.handled));
        }
        let actual = inventory.item(0).unwrap_or(0);
        if actual != case.slot_value
            || inventory.counts().get(&actual).copied().unwrap_or(0) != case.slot_count
        {
            errors.push(format!(
                "inventory {:?}/{}:{}",
                inventory, case.slot_value, case.slot_count
            ));
        }
        for [x, y, z, v] in case.after_cells {
            if world.value(IVec3::new(x, y, z)) != v as u32 {
                errors.push(format!(
                    "cell {x},{y},{z}: {:#x}/{v:#x}",
                    world.value(IVec3::new(x, y, z))
                ));
                break;
            }
        }
        if state.drops != case.drops {
            errors.push(format!("drops {:?}/{:?}", state.drops, case.drops));
        }
        if !errors.is_empty() {
            report
                .first_differences
                .push(format!("bucket {}: {}", case.name, errors.join("; ")));
        }
    }
    Ok(report)
}
pub fn prepare_course(core: &mut crate::authority::Core) -> Result<(), String> {
    crate::movement_parity::prepare_course(core);
    for x in -6..=14 {
        for z in -8..=6 {
            core.edit(IVec3::new(x, 64, z), 3);
            for y in 65..=73 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    for x in [0, 5, 10] {
        for dx in -1..=1 {
            for z in -4..=-2 {
                if dx != 0 || z != -3 {
                    core.edit(IVec3::new(x + dx, 65, z), 3);
                }
            }
        }
    }
    *core.simulation.spread_state_mut() = Default::default();
    core.simulation.time_mut().elapsed = 0.;
    core.edit(IVec3::new(0, 65, -3), 18);
    core.edit(IVec3::new(10, 65, -3), 92);
    core.simulation
        .set_spawn_point([0.5, 66. + crate::locomotion::EYE, -1.5]);
    if core.simulation.player_count() == 0 {
        let (id, _) = core.join("Player".into(), None)?;
        core.disconnect(id);
        core.local_owner = Some(id);
    }
    let course_spawn = core.simulation.spawn_point();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |a| {
            a.view.position = course_spawn;
            a.view.yaw = 0.;
            a.view.pitch = -0.95;
            a.body = None;
            a.view.inventory = Inventory::default();
            for item in [90, 91, 93] {
                a.view.inventory.add(item, 1);
            }
            a.view.selected = 0;
        })?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn original_bucket_use_and_miner_rays() {
        let r = super::verify().unwrap();
        std::fs::write(
            "validation/buckets24-report.json",
            serde_json::to_vec_pretty(&r).unwrap(),
        )
        .unwrap();
        assert!(r.matches(), "{}", serde_json::to_string_pretty(&r).unwrap());
    }
}
