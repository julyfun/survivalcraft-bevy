//! Reference death-drop dispatch across every player inventory family.
use sc_world::{
    catalog::Catalog,
    inventory::Inventory,
};
use sc_sim::health_server::PlayerInventories;
use sc_core::noise::Random;
use bevy::math::Vec3;
use serde_json::{Value, json};
use std::{io::Read, path::Path};
fn source() -> Value {
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(
        include_bytes!("../../tests/fixtures/death-inventory24/reference.json.gz").as_slice(),
    )
    .read_to_end(&mut raw)
    .unwrap();
    serde_json::from_slice(&raw).unwrap()
}
fn inventory(slots: &Value, creative: bool) -> Inventory {
    let mut inv = if creative {
        Inventory::creative()
    } else {
        Inventory::default()
    };
    for (i, s) in slots.as_array().unwrap().iter().enumerate() {
        if s[1].as_u64().unwrap() > 0 {
            assert!(inv.add_slot(
                i,
                s[0].as_u64().unwrap() as u32,
                s[1].as_u64().unwrap() as u32
            ));
        }
    }
    inv
}
fn slots(inv: &Inventory) -> Value {
    json!(
        (0..26)
            .map(|i| {
                let s = inv.slot(i);
                [s.value, s.count]
            })
            .collect::<Vec<_>>()
    )
}
#[test]
fn death_inventory_original_dispatch_both_families_order_crafting_and_rng() {
    let source = source();
    let cat = Catalog::load(Path::new("assets")).unwrap();
    let mut total = 0;
    let mut maximum = 0_f32;
    for c in source["cases"].as_array().unwrap() {
        let mut normal = inventory(&c["initial"]["normal"], false);
        let mut creative = inventory(&c["initial"]["creative"], true);
        let mut clothes = sc_world::clothing::State::new(42);
        for (i, layer) in c["initial"]["clothes"]["layers"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
        {
            clothes.set(i, serde_json::from_value(layer.clone()).unwrap());
        }
        let mut table =
            sc_world::crafting_table::Table::new(2, 0, c["table_seed"].as_u64().unwrap() as u32);
        for (i, s) in c["initial"]["table"].as_array().unwrap().iter().enumerate() {
            if i != table.result_index() && s[1].as_u64().unwrap() > 0 {
                table.slots[i] = sc_world::inventory::Slot {
                    value: s[0].as_u64().unwrap() as u32,
                    count: s[1].as_u64().unwrap() as u32,
                };
            }
        }
        table.refresh(&cat, 1.);
        assert_eq!(
            json!(
                table
                    .slots
                    .iter()
                    .map(|s| [s.value, s.count])
                    .collect::<Vec<_>>()
            ),
            c["initial"]["table"]
        );
        let mut rng = Random::new(c["normal_seed"].as_u64().unwrap() as u32);
        let mut clothes_rng = Random::new(c["clothing_seed"].as_u64().unwrap() as u32);
        let (active, inactive) = if c["mode"] == 0 {
            (&mut creative, &mut normal)
        } else {
            (&mut normal, &mut creative)
        };
        let drops = PlayerInventories {
            active,
            inactive: Some(inactive),
            crafting: &mut table,
            clothing: Some(&mut clothes),
        }
        .drop_all(&cat, &mut rng, &mut clothes_rng);
        let expected = c["drops"].as_array().unwrap();
        assert_eq!(drops.len(), expected.len());
        for ((slot, velocity), d) in drops.iter().zip(expected) {
            assert_eq!(
                json!([slot.value, slot.count]),
                json!([d["value"], d["count"]])
            );
            let v: [f32; 3] = serde_json::from_value(d["velocity"].clone()).unwrap();
            let error = (Vec3::from_array(*velocity) - Vec3::from_array(v))
                .abs()
                .max_element();
            maximum = maximum.max(error);
            assert!(error < 0.000002, "{c} velocity {velocity:?} {v:?}");
            let point: [f32; 3] = serde_json::from_value(d["position"].clone()).unwrap();
            assert_eq!(point, [0.5, (65_f32 + (65_f32 + 1.77)) / 2., 0.5]);
        }
        assert_eq!(slots(&normal), c["after"]["normal"]);
        assert_eq!(slots(&creative), c["after"]["creative"]);
        assert_eq!(json!(clothes.layers), c["after"]["clothes"]["layers"]);
        assert_eq!(
            json!(
                table
                    .slots
                    .iter()
                    .map(|s| {
                        if s.count == 0 {
                            [0, 0]
                        } else {
                            [s.value, s.count]
                        }
                    })
                    .collect::<Vec<_>>()
            ),
            c["after"]["table"]
        );
        assert_eq!(rng.state(), c["random"]["normal"].as_u64().unwrap());
        assert_eq!(table.random_state(), c["random"]["table"].as_u64().unwrap());
        assert_eq!(c["random"]["global_counter"], 44);
        assert_eq!(c["health"], 0.);
        assert_eq!(c["cause"], "Choked");
        assert_eq!(c["death_time"], 100.);
        assert_eq!(c["particles"], 1);
        assert_eq!(c["drops"], c["second_drops"]);
        total += drops.len();
    }
    assert_eq!(total, 180);
    std::fs::write("validation/death-inventory-source-report.json",serde_json::to_vec_pretty(&json!({"cases":24,"drops":total,"maximum_velocity_error":maximum,"slot_or_rng_differences":0,"original_death_dispatch":true,"creative_and_furniture_no_ops":true,"both_template_orders":true})).unwrap()).unwrap();
}
#[test]
fn death_inventory_implicit_empty_normal_component_consumes_original_rng() {
    let cat = Catalog::load(Path::new("assets")).unwrap();
    let mut creative = Inventory::creative();
    assert!(creative.add_slot(1, 9, 1));
    let before = creative.clone();
    let mut table = Default::default();
    let mut rng = Random::new(42);
    let out = PlayerInventories {
        active: &mut creative,
        inactive: None,
        crafting: &mut table,
        clothing: None,
    }
    .drop_all(&cat, &mut rng, &mut Random::new(43));
    let source = source();
    let expected = source["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["normal_empty"] == true)
        .unwrap();
    assert_eq!(rng.state(), expected["random"]["normal"].as_u64().unwrap());
    assert_eq!(creative, before);
    assert!(out.is_empty());
}
