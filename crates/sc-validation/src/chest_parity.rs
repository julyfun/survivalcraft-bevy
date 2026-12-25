//! Replay reference chest inventory operations and UI slot transfers.
use sc_world::{
    chest::Chest,
    crafting_table::Stores,
    inventory::Inventory,
};
use serde_json::{Value, json};
pub fn verify() -> Result<Value, String> {
    let source: Value = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "chest24/reference.json"
    ))
    .map_err(|e| e.to_string())?;
    let catalog = sc_world::catalog::Catalog {
        blocks: Default::default(),
        recipes: Vec::new(),
        creatures: sc_world::creatures::test_defs()?.clone(),
    };
    let mut differences = Vec::new();
    if source["handled_blocks"] != json!([45]) || source["declared_behaviors"] != json!("") {
        differences.push("Original implicit chest behavior registration changed".into());
    }
    let mut maximum = 0f32;
    let mut frames = 0;
    for case in source["cases"].as_array().unwrap() {
        let mut chest = Chest::new(0, 42);
        let mut bag = Inventory::default();
        let mut drops = Vec::new();
        for frame in case["frames"].as_array().unwrap() {
            let op = frame["op"].as_array().unwrap();
            let n = |i: usize| op[i].as_u64().unwrap() as usize;
            let name = op[0].as_str().unwrap();
            let mut error = Value::Null;
            let mut item = Value::Null;
            let mut sounds = Vec::new();
            let result = match name {
                "add" | "bagadd" => {
                    let ok = if name == "add" {
                        chest.add(n(1), n(2) as u32, n(3) as u32)
                    } else {
                        bag.add_slot(n(1), n(2) as u32, n(3) as u32)
                    };
                    if ok {
                        json!(true)
                    } else {
                        error = json!("Cannot add slot items.");
                        Value::Null
                    }
                }
                "remove" => json!(chest.remove(n(1), n(2) as u32)),
                "acquire" => json!(chest.acquire(n(1) as u32, n(2) as u32)),
                "drag" | "move" => json!(
                    Stores {
                        bag: &mut bag,
                        table: &mut chest,
                        catalog: &catalog,
                        level: 1.
                    }
                    .transfer(n(1), n(2), n(3) == 1, name == "move")
                ),
                "fill" => {
                    for i in 0..16 {
                        chest.remove(i, u32::MAX);
                        assert!(chest.add(i, n(1) as u32, n(2) as u32));
                    }
                    json!(true)
                }
                "hit" | "projectile" => {
                    let count = if name == "hit" { n(2) as u32 } else { 1 };
                    let mut removed = n(3) != 0;
                    let mut remaining = count;
                    if !removed {
                        let left = chest.acquire(n(1) as u32, count);
                        if left < count {
                            sounds.push(json!({"name":"Audio/PickableCollected","volume":1.,"pitch":0.,"time":f64::from(1f32/120.)}));
                        }
                        if left == 0 {
                            removed = true;
                        } else if name == "hit" {
                            remaining = left;
                        }
                    }
                    item = json!({"removed":removed,"count":remaining});
                    json!(true)
                }
                "reload" => {
                    chest = chest.saved();
                    json!(true)
                }
                "drop" => {
                    for (s, v) in chest.drop_all() {
                        drops.push(json!({"value":s.value,"count":s.count,"position":[0.5,65.5,1.5],"velocity":v}));
                    }
                    json!(true)
                }
                _ => return Err(format!("Unknown source op: {name}")),
            };
            let actual = json!({"op":op,"result":result,"error":error,"item":item,"bag":(0..26).map(|i|{let s=bag.slot(i);[s.value,s.count]}).collect::<Vec<_>>(),"chest":(0..16).map(|i|{let s=chest.slot(i);[s.value,s.count]}).collect::<Vec<_>>(),"raw":chest.slots.iter().map(|s|[s.value,s.count]).collect::<Vec<_>>(),"drops":drops,"sounds":sounds});
            crate::creature_behavior_parity::compare(
                &actual,
                frame,
                &format!("{}.frame{frames}", case["name"]),
                &mut maximum,
                &mut differences,
            );
            frames += 1;
        }
    }
    for p in source["placements"].as_array().unwrap() {
        let v = serde_json::from_value::<[f32; 3]>(p["forward"].clone()).unwrap();
        let actual = sc_world::shapes::placement(
            p["item"].as_i64().unwrap() as u32,
            3,
            p["face"].as_u64().unwrap() as usize,
            0.5,
            bevy::math::Vec3::from_array(v),
        );
        if actual.0 != p["value"].as_i64().unwrap() as u32 || actual.1 {
            differences.push(format!("Placement {p}"));
        }
    }
    for p in source["textures"].as_array().unwrap() {
        if sc_world::chest::face_texture(
            p["value"].as_i64().unwrap() as u32,
            p["face"].as_u64().unwrap() as usize,
        ) != p["slot"].as_u64().unwrap() as u32
        {
            differences.push(format!("Texture {p}"));
        }
    }
    let report = json!({"cases":source["cases"].as_array().unwrap().len(),"frames":frames,"slots":source["slots"],"placements":source["placements"].as_array().unwrap().len(),"textures":source["textures"].as_array().unwrap().len(),"maximum_error":maximum,"differences":differences});
    std::fs::write(
        sc_core::test_fixtures::workspace_path("validation/chest-source-report.json"),
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    Ok(report)
}
pub fn prepare_course(core: &mut sc_sim::authority::Core) -> Result<(), String> {
    crate::crafting_parity::prepare_course(core)?;
    let p = bevy::math::IVec3::new(0, 65, 1);
    core.edit(p, 45);
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |a| {
            a.view.inventory.add_slot(6, 37, 1);
            a.view.inventory.add_slot(12, 45, 1);
        })?;
    }
    core.save()
}

#[cfg(test)]
mod tests {
    #[test]
    fn original_chest_slots_transfer_reload_hits_and_drop() {
        let r = super::verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
