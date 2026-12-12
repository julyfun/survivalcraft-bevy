use bevy::math::{IVec2, IVec3, Vec3};
use serde::Deserialize;
#[derive(Deserialize)]
struct Source {
    format: String,
    red: Vec<Red>,
    cameras: Vec<Camera>,
    drops: Drops,
    creative: Creative,
}
#[derive(Deserialize)]
struct Creative {
    before: Vec<u32>,
    after: Vec<u32>,
    created: usize,
}
#[derive(Deserialize)]
struct Red {
    factor: f32,
    inner: f32,
    vertices: Vec<Vertex>,
}
#[derive(Deserialize)]
struct Vertex {
    p: [f32; 3],
    color: [u8; 4],
}
#[derive(Deserialize)]
struct Camera {
    name: String,
    boxes: Vec<[i32; 7]>,
    target: [f32; 3],
    best: [f32; 3],
}
#[derive(Deserialize)]
struct Clothes {
    layers: [Vec<u32>; 4],
}
#[derive(Deserialize)]
struct Drops {
    initial: Clothes,
    after: Clothes,
    items: Vec<Drop>,
    inventory_random: u64,
}
#[derive(Deserialize)]
struct Drop {
    value: u32,
    count: u32,
    position: [f32; 3],
    velocity: [f32; 3],
}
pub fn verify() -> Result<serde_json::Value, String> {
    let source: Source = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "health24/presentation.json"
    ))
    .map_err(|e| e.to_string())?;
    if source.format != "HEALTH-PRESENTATION24/1" {
        return Err("Health presentation identity".into());
    }
    let mut differences = Vec::new();
    let mut vertices = 0;
    let mut maximum = 0_f32;
    for r in &source.red {
        for v in &r.vertices {
            let center = v.p[0] == 590. && v.p[1] == 360.;
            let factor = if center { r.inner } else { r.factor };
            let expected = [255., 64., 0., 255.].map(|c| (c * factor) as u8);
            if expected != v.color {
                differences.push(format!("red {} {:?}", r.factor, v.p));
            }
            vertices += 1;
        }
    }
    let mut camera_results = Vec::new();
    for c in &source.cameras {
        let mut world = sc_world::terrain::Terrain::new(42, true);
        for x in -1..=1 {
            for z in -1..=1 {
                world.ensure(IVec2::new(x, z));
            }
        }
        for b in &c.boxes {
            for x in b[0]..=b[3] {
                for y in b[1]..=b[4] {
                    for z in b[2]..=b[5] {
                        world.edit(IVec3::new(x, y, z), b[6] as u32);
                    }
                }
            }
        }
        let actual = sc_render::health_view::best_position(&world, Vec3::from_array(c.target));
        let error = (actual - Vec3::from_array(c.best)).abs().max_element();
        maximum = maximum.max(error);
        if error > 0.000002 {
            differences.push(format!(
                "death camera {}: {actual:?} != {:?}",
                c.name, c.best
            ));
        }
        camera_results.push(serde_json::json!({"case":c.name,"actual":actual.to_array(),"expected":c.best,"maximum_error":error}));
    }
    let mut inventory = sc_world::inventory::Inventory::default();
    inventory.add_slot(0, 9, 7);
    inventory.add_slot(10, 3, 4);
    let mut random = sc_core::noise::Random::new(42);
    let mut drops = sc_sim::health_server::drop_inventory(&mut inventory, &mut random);
    let mut clothes = sc_world::clothing::State::new(42);
    for i in 0..4 {
        clothes.set(i, source.drops.initial.layers[i].clone());
    }
    drops.extend(sc_sim::health_server::drop_clothes(
        &mut clothes,
        &mut sc_core::noise::Random::new(42),
    ));
    if random.state() != source.drops.inventory_random
        || clothes.layers != source.drops.after.layers
        || drops.len() != source.drops.items.len()
        || inventory.slots.iter().any(|s| s.count > 0)
    {
        differences.push("death inventory/clothing removal or RNG".into());
    }
    let mut creative = sc_world::inventory::Inventory::creative();
    for (i, value) in source.creative.before.iter().copied().enumerate() {
        if value != 0 {
            creative.add_slot(i, value, 1);
        }
    }
    let before = creative.clone();
    let mut creative_random = sc_core::noise::Random::new(42);
    let random_before = creative_random.state();
    let creative_drops = sc_sim::health_server::drop_inventory(&mut creative, &mut creative_random);
    if creative != before
        || !creative_drops.is_empty()
        || creative_random.state() != random_before
        || source.creative.before != source.creative.after
        || source.creative.created != 0
    {
        differences.push("creative DropAllItems no-op".into());
    }
    let mut drop_error = 0_f32;
    for ((slot, velocity), d) in drops.iter().zip(&source.drops.items) {
        let error = Vec3::from_array(*velocity).abs_diff_eq(Vec3::from_array(d.velocity), 0.000002);
        drop_error = drop_error.max(
            (Vec3::from_array(*velocity) - Vec3::from_array(d.velocity))
                .abs()
                .max_element(),
        );
        if slot.value != d.value
            || slot.count != d.count
            || !error
            || d.position != [0.5, 65.885, 0.5]
        {
            differences.push(format!("death drop {}", d.value));
        }
    }
    Ok(
        serde_json::json!({"red_cases":source.red.len(),"original_overlay_vertices":vertices,"camera_cases":camera_results,"maximum_camera_error":maximum,"original_death_drops":drops.len(),"creative_drop_all_no_op":creative==before && creative_drops.is_empty(),"maximum_drop_velocity_error":drop_error,"inventory_rng_matches":random.state()==source.drops.inventory_random,"outermost_garments_only":clothes.layers==source.drops.after.layers,"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn reference_death_camera_overlay_and_drops() {
        let r = super::verify().unwrap();
        std::fs::write(
            sc_core::test_fixtures::workspace_path("validation/health-presentation-source-report.json"),
            serde_json::to_string_pretty(&r).unwrap(),
        )
        .unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
