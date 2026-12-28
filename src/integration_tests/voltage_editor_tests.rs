use sc_electric::voltage_editor::*;
use sc_world::inventory::Slot;
fn snap(value: f32) -> u8 {
    sc_world::electric_parameter::Kind::Voltage.snap(value)
}
fn dragged(x: f32, width: f32, thumb: f32) -> u8 {
    sc_world::electric_parameter::Kind::Voltage.dragged(x, width, thumb)
}
fn edited_slot(old: Slot, level: u8, creative: bool) -> Option<Slot> {
    sc_world::electric_parameter::Parameter::Scalar(sc_world::electric_parameter::Kind::Voltage, level).edited_slot(old, creative)
}
use sc_electric::electricity::{CellFace, State, World};
use serde_json::{Value, json};
use std::collections::BTreeMap;
fn reference() -> Value {
    serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../tests/fixtures/voltage-editor24/reference.json.gz")[..],
    ))
    .unwrap()
}
fn u(v: &Value) -> u32 {
    v.as_u64().unwrap() as u32
}
fn f(v: &Value) -> f32 {
    v.as_f64().unwrap() as f32
}
#[test]
fn original_voltage_editor_inventory_cancel_stack_labels_quantization() {
    let r = reference();
    for row in r["items"].as_array().unwrap() {
        let old = Slot {
            value: u(&row["before"][0]),
            count: u(&row["before"][1]),
        };
        let next = if row["cancel"] == true {
            old
        } else {
            edited_slot(
                old,
                u(&row["level"]) as u8,
                row["creative"].as_bool().unwrap(),
            )
            .unwrap()
        };
        assert_eq!(
            [next.value, next.count],
            [u(&row["after"][0]), u(&row["after"][1])],
            "{row}"
        );
        assert_eq!(
            sc_electric::electricity::voltage_level(old.value),
            u(&row["initial_level"]) as u8
        );
    }
    for row in r["quantization"].as_array().unwrap() {
        assert_eq!(
            u32::from(snap(f(&row["requested"]))),
            f(&row["actual"]) as u32
        );
    }
    let locale = sc_i18n::i18n::I18n::new(Some("en-US"), None).unwrap();
    for row in r["levels"].as_array().unwrap() {
        let level = u(&row["level"]) as u8;
        let mut args = fluent_bundle::FluentArgs::new();
        args.set("volts", format!("{:.1}", volts(level)));
        args.set(
            "state",
            locale.text(if level >= 8 {
                "ui-voltage-high"
            } else {
                "ui-voltage-low"
            }),
        );
        assert_eq!(
            sc_i18n::i18n::without_isolation(&locale.format("ui-voltage-value", Some(&args))),
            row["text"].as_str().unwrap()
        );
    }
    let mut drag_frames = 0;
    for trace in r["drags"].as_array().unwrap() {
        let mut previous = u(&trace["initial"]) as u8;
        for (point, frame) in trace["points"]
            .as_array()
            .unwrap()
            .iter()
            .zip(trace["frames"].as_array().unwrap())
        {
            let actual = if frame["sliding"] == true {
                dragged(f(&point[0]), 320., 30.)
            } else {
                previous
            };
            assert_eq!(actual, u(&frame["level"]) as u8, "{}", trace["name"]);
            previous = actual;
            drag_frames += 1;
        }
    }
    assert_eq!(drag_frames, 11);
    assert!(
        edited_slot(
            Slot {
                value: 138,
                count: 8
            },
            16,
            false
        )
        .is_none()
    );
    assert!(edited_slot(Slot { value: 3, count: 8 }, 7, false).is_none());
    std::fs::write(
        "validation/voltage-editor-source-inventory.json",
        serde_json::to_vec_pretty(
            &json!({"items":384,"quantization":208,"labels":16,"editable_ids":10,"drag_frames":drag_frames,"differences":0}),
        )
        .unwrap(),
    )
    .unwrap();
}
#[derive(Default)]
struct Terrain {
    cells: BTreeMap<[i32; 3], u32>,
    changes: Vec<[i32; 3]>,
}
impl World for Terrain {
    fn loaded(&self, _: [i32; 3]) -> bool {
        true
    }
    fn value(&self, p: [i32; 3]) -> u32 {
        *self.cells.get(&p).unwrap_or(&0)
    }
    fn change(&mut self, p: [i32; 3], v: u32) {
        if self.value(p) != v {
            self.cells.insert(p, v);
            self.changes.push(p);
        }
    }
}
fn update(s: &mut State, w: &mut Terrain, dt: f32) {
    for p in std::mem::take(&mut w.changes) {
        s.changed(p);
    }
    s.update(w, dt);
    for p in std::mem::take(&mut w.changes) {
        s.changed(p);
    }
}
#[test]
fn original_voltage_editor_live_circuit_continuation() {
    let r = reference();
    let mut frames = 0;
    for row in r["world"].as_array().unwrap() {
        let mut s = State::default();
        let mut w = Terrain::default();
        let dt = f(&row["dt"]);
        for x in 0..4 {
            let v = match x {
                0 => u(&row["initial"]),
                3 => 139 | (4 << 14),
                _ => 133 | (16 << 14),
            };
            w.change([x, 65, 0], v);
            w.cells.insert([x, 64, 0], 3);
        }
        for _ in 0..10 {
            update(&mut s, &mut w, dt);
        }
        if u(&row["id"]) == 142 {
            s.press(CellFace::new([0, 65, 0], 4));
            update(&mut s, &mut w, dt);
        }
        assert_eq!(s.step, u(&row["before_step"]) as i32);
        for x in 0..4 {
            assert_eq!(w.value([x, 65, 0]), u(&row["before"][x as usize]));
        }
        if row["cancel"] != true {
            w.change(
                [0, 65, 0],
                sc_electric::electricity::set_voltage(w.value([0, 65, 0]), u(&row["level"])),
            );
        }
        assert_eq!(w.value([0, 65, 0]), u(&row["edited"]));
        for frame in row["frames"].as_array().unwrap() {
            update(&mut s, &mut w, dt);
            assert_eq!(s.step, u(&frame["step"]) as i32, "{row}");
            assert_eq!(s.remaining.to_bits(), f(&frame["remaining"]).to_bits());
            assert_eq!(
                s.simulated,
                u(&frame["simulated"]) as usize,
                "id {} level {} cancel {} frame {}",
                row["id"],
                row["level"],
                row["cancel"],
                frame["frame"]
            );
            for x in 0..4 {
                assert_eq!(
                    w.value([x, 65, 0]),
                    u(&frame["values"][x as usize]),
                    "id {} frame {}",
                    row["id"],
                    frame["frame"]
                );
            }
            assert_eq!(s.nodes.len(), frame["nodes"].as_array().unwrap().len());
            for node in frame["nodes"].as_array().unwrap() {
                let cells: Vec<[i32; 4]> = serde_json::from_value(node["cells"].clone()).unwrap();
                let p = cells[0];
                let n = &s.nodes[&s.by_face[&CellFace::new([p[0], p[1], p[2]], p[3] as u8)]];
                assert_eq!(
                    n.voltage.to_bits(),
                    f(&node["output"]).to_bits(),
                    "id {} frame {}",
                    row["id"],
                    frame["frame"]
                );
                assert_eq!(n.connections.len(), u(&node["connections"]) as usize);
            }
            frames += 1;
        }
    }
    assert_eq!(frames, 540);
    std::fs::write("validation/voltage-editor-source-world.json",serde_json::to_vec_pretty(&json!({"courses":18,"frames":frames,"float_bits_topology_queue_terrain_differences":0})).unwrap()).unwrap();
}

#[test]
fn voltage_editor_wire_rejects_extra_data_and_unrepresentable_level() {
    use sc_world::protocol::Intent;
    let valid = json!({"EditVoltage":{"target":{"Item":{"slot":4,"expected":{"value":138,"count":8}}},"level":7}});
    assert!(serde_json::from_value::<Intent>(valid.clone()).is_ok());
    for level in [json!(-1), json!(256), json!(7.5), json!("7")] {
        let mut bad = valid.clone();
        bad["EditVoltage"]["level"] = level;
        assert!(serde_json::from_value::<Intent>(bad).is_err());
    }
    let mut bad = valid.clone();
    bad["EditVoltage"]["target"]["Item"]["world_value"] = json!(0);
    assert!(serde_json::from_value::<Intent>(bad).is_err());
    let mut bad = valid;
    bad["EditVoltage"]["target"]["Item"]["expected"]["position"] = json!([0, 0, 0]);
    assert!(serde_json::from_value::<Intent>(bad).is_err());
}

#[test]
fn voltage_editor_gui_world_priority_unsupported_editor_and_body_occlusion() {
    use bevy::{ecs::system::RunSystemOnce, prelude::*};
    for (block, body, expected) in [
        (141, false, Some(15)),
        (186, false, Some(7)),
        (188, false, Some(7)),
        (141, true, Some(7)),
        (0, false, Some(7)),
    ] {
        let catalog = sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap();
        let mut terrain = sc_world::terrain::Terrain::new(42, true);
        terrain.ensure(IVec2::ZERO);
        terrain.edit(
            IVec3::new(0, 65, 0),
            block | (if block == 141 { 8 << 14 } else { 0 }),
        );
        let mut game = sc_client::Session::from_welcome(&sc_client::client::Welcome::menu());
        game.playing = true;
        game.started = true;
        game.selected = 0;
        assert!(
            game.inventory
                .add_slot(0, sc_electric::electricity::set_voltage(138, 7), 8)
        );
        let mut client = sc_client::client::Client::dormant();
        client.connected = true;
        if body {
            let mut other = sc_client::client::Welcome::menu().you;
            other.position = [0.5, 65. + sc_world::locomotion::EYE, 1.5];
            client.others.push(sc_world::protocol::RemotePlayerView::from(&other));
        }
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::KeyG);
        let mut world = bevy::prelude::World::new();
        world.insert_resource(game);
        world.insert_resource(client);
        world.insert_resource(keys);
        world.init_resource::<sc_client::options::Options>();
        world.insert_resource(terrain);
        world.insert_resource(catalog);
        world.init_resource::<sc_ui_hud::edit_ui::State>();
        world.init_resource::<sc_ui_hud::creative_ui::CategoryDialog>();
        world.init_resource::<sc_ui_hud::vital_stats_ui::DialogState>();
        world.init_resource::<sc_client::bridge::ChatInputState>();
        world.spawn((
            sc_client::Player::default(),
            Transform::from_xyz(0.5, 65. + sc_world::locomotion::EYE, 2.5)
                .looking_at(Vec3::new(0.5, 65.1, 0.5), Vec3::Y),
        ));
        world
            .run_system_once(sc_ui_hud::edit_ui::navigation)
            .unwrap();
        assert_eq!(
            world.resource::<sc_ui_hud::edit_ui::State>().level(),
            expected,
            "block {block}, body {body}"
        );
        assert!(
            !world
                .resource::<ButtonInput<KeyCode>>()
                .just_pressed(KeyCode::KeyG)
        );
        assert_eq!(
            world.resource::<sc_client::Session>().inventory.slot(0).value,
            sc_electric::electricity::set_voltage(138, 7)
        );
        if block == 141 && !body {
            {
                let mut game = world.resource_mut::<sc_client::Session>();
                game.page = sc_client::Page::Stats;
                game.playing = false;
            }
            {
                let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
                keys.clear();
                keys.press(KeyCode::Escape);
            }
            world.init_resource::<bevy::input::mouse::AccumulatedMouseScroll>();
            world.spawn((
                sc_ui_hud::vital_stats_ui::Scroll,
                ComputedNode::default(),
                ScrollPosition::default(),
            ));
            world
                .run_system_once(sc_ui_hud::vital_stats_ui::navigation)
                .unwrap();
            assert_eq!(
                world.resource::<sc_client::Session>().page,
                sc_client::Page::Stats,
                "Escape must reach the inner voltage dialog first"
            );
        }
    }
}
