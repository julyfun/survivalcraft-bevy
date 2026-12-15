use sc_sim::authority::{Config, Core};
use sc_world::{
    catalog::Catalog,
    terrain::{Chunk, Terrain},
};
use bevy::{mesh::VertexAttributeValues, prelude::*};
fn collapse_source() -> serde_json::Value {
    serde_json::from_slice(sc_core::test_fixtures::include_json!("collapse24.json")).unwrap()
}
fn vector(v: &serde_json::Value) -> Vec3 {
    Vec3::from_array(serde_json::from_value(v.clone()).unwrap())
}
fn make_core(path: &std::path::Path) -> Core {
    Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival: true,
            save: path.join("world.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap()
}
fn light_world() -> Terrain {
    light_world_at(15)
}
fn light_world_at(level: u8) -> Terrain {
    let mut w = Terrain::new(42, true);
    for x in -1..=1 {
        for z in -1..=1 {
            let mut c = Chunk::empty();
            c.light = Some(sc_world::sections::LightSections::uniform(level));
            w.chunks.insert(IVec2::new(x, z), c);
        }
    }
    for x in -2..=2 {
        for z in -2..=2 {
            let p = IVec3::new(x, 64, z);
            w.edit(p, 3);
            w.chunks
                .get_mut(&sc_world::terrain::key(p))
                .unwrap()
                .light
                .as_mut()
                .unwrap()
                .set_index((64 + 256 * ((x & 15) + 16 * (z & 15))) as usize, 0);
        }
    }
    for y in 70..=72 {
        w.chunks
            .get_mut(&IVec2::ZERO)
            .unwrap()
            .light
            .as_mut()
            .unwrap()
            .set_index(y, 0);
    }
    w
}
#[test]
fn original_drop_colors_include_scene_light_and_preserve_only_source_emissive_vertices() {
    let d: serde_json::Value =
        serde_json::from_slice(sc_core::test_fixtures::include_json!("drop-lighting24.json"))
            .unwrap();
    let catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
    let mut cache = sc_render::dropped::DropMeshes::default();
    let mut meshes = Assets::<Mesh>::default();
    for c in d["cases"].as_array().unwrap() {
        let value = c["value"].as_u64().unwrap() as u32;
        let light = c["light"].as_u64().unwrap() as u8;
        let h = sc_render::dropped::lit_mesh(value, &catalog, &mut cache, &mut meshes, [1.; 4], light);
        let m = meshes.get(&h).unwrap();
        let VertexAttributeValues::Float32x4(colors) = m.attribute(Mesh::ATTRIBUTE_COLOR).unwrap()
        else {
            panic!()
        };
        let mut expected = Vec::new();
        for run in c["colors_rle"].as_array().unwrap() {
            expected.extend(std::iter::repeat_n(
                run[1].clone(),
                run[0].as_u64().unwrap() as usize,
            ));
        }
        assert_eq!(colors.len(), expected.len(), "value{value}");
        for (i, actual) in colors.iter().enumerate() {
            let s = Color::linear_rgba(actual[0], actual[1], actual[2], actual[3]).to_srgba();
            for (channel, v) in [s.red, s.green, s.blue, s.alpha].iter().enumerate() {
                assert!(
                    ((v * 255.).round() as i32 - expected[i][channel].as_i64().unwrap() as i32)
                        .abs()
                        <= 1,
                    "value{value} light{light} vertex{i} channel{channel}"
                );
            }
        }
    }
}
#[test]
fn pickable_light_interpolates_only_in_the_top_quarter_and_retains_missing_data() {
    let mut world = light_world();
    let p = IVec3::new(0, 80, 0);
    let light = world
        .chunks
        .get_mut(&IVec2::ZERO)
        .unwrap()
        .light
        .as_mut()
        .unwrap();
    light.set_index(80, 0);
    light.set_index(81, 15);
    for (fraction, expected) in [(0., 0), (0.74, 0), (0.75, 0), (0.875, 7), (0.99, 14)] {
        assert_eq!(
            sc_render::item_lighting::sample(&world, p.as_vec3() + Vec3::Y * fraction, 11),
            expected
        );
    }
    world.chunks.clear();
    assert_eq!(sc_render::item_lighting::sample(&world, p.as_vec3(), 11), 11);
}
#[test]
fn original_loose_support_destructibility_neighbor_trigger_and_motion_traces() {
    let d = collapse_source();
    for page in d["rule_pages"].as_array().unwrap() {
        let data = page[0].as_u64().unwrap() as u32;
        let mut id = 0;
        for run in page[1].as_array().unwrap() {
            let count = run[0].as_u64().unwrap();
            let mask = run[1].as_u64().unwrap();
            for _ in 0..count {
                if mask & 1 != 0 {
                    let value = id | (data << 14);
                    assert_eq!(
                        sc_sim::collapse::support(value),
                        mask & 2 != 0,
                        "support{value}"
                    );
                    assert_eq!(
                        sc_sim::collapse::destructible(value),
                        mask & 4 != 0,
                        "destruct{value}"
                    );
                }
                id += 1;
            }
        }
        assert_eq!(id, 1024);
    }
    for c in d["cases"].as_array().unwrap() {
        let dir = tempfile::tempdir().unwrap();
        let mut core = make_core(dir.path());
        for x in -2..=2 {
            for z in -2..=2 {
                core.simulation.terrain_mut().edit(IVec3::new(x, 64, z), 3);
            }
        }
        for (y, v) in [(70, 7), (71, 6), (72, 7)] {
            core.simulation.terrain_mut().edit(IVec3::new(0, y, 0), v);
        }
        if let Some(v) = c["support"].as_u64() {
            core.simulation
                .terrain_mut()
                .edit(IVec3::new(0, 69, 0), v as u32);
        }
        if let Some(v) = c["obstacle"].as_u64() {
            core.simulation
                .terrain_mut()
                .edit(IVec3::new(0, 67, 0), v as u32);
        }
        if !c["living"].as_bool().unwrap() {
            core.simulation
                .set_world_settings(Some(sc_world::world_browser::Settings {
                    environment: 1,
                    ..Default::default()
                }));
        }
        if let Some(y) = c["notify"].as_i64() {
            core.notify_loose(IVec3::new(1, y as i32, 0));
        }
        for tick in 1..=150 {
            core.simulation.set_tick(tick);
            core.update_moving_blocks().unwrap();
            if let Some(frame) = c["frames"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["tick"] == tick)
            {
                let sets = frame["sets"].as_array().unwrap();
                assert_eq!(
                    core.simulation.moving_active().count(),
                    sets.len(),
                    "{} tick{tick}",
                    c["name"]
                );
                for (actual, expected) in core.simulation.moving_active().zip(sets) {
                    assert!(
                        Vec3::from_array(actual.position).distance(vector(&expected["position"]))
                            < 0.00003,
                        "{} tick{tick} position {:?} {}",
                        c["name"],
                        actual.position,
                        expected["position"]
                    );
                    assert!(
                        (actual.speed - expected["speed"].as_f64().unwrap() as f32).abs() < 0.00001
                    );
                }
                for y in 64..=73 {
                    assert_eq!(
                        core.simulation.terrain().get(IVec3::new(0, y, 0)),
                        frame["column"][(y - 64) as usize].as_u64().unwrap() as u16,
                        "{} tick{tick} y{y}",
                        c["name"]
                    );
                }
            }
        }
    }
}
#[test]
fn original_moving_geometry_uses_velocity_side_anchor_and_shadow_halo() {
    let source = collapse_source();
    for case in source["meshes"].as_array().unwrap() {
        let world = light_world_at(case["sky"].as_u64().unwrap() as u8);
        let set = sc_world::moving_blocks::Set {
            id: 1,
            kind: sc_world::moving_blocks::Kind::LooseColumn,
            position: vector(&case["position"]).to_array(),
            velocity: vector(&case["velocity"]).to_array(),
            start: [0., 70., 0.],
            target: [0., -4., 0.],
            speed: 0.,
            acceleration: 10.,
            drag: 0.7,
            blocks: vec![
                sc_world::moving_blocks::Block {
                    offset: [0, 0, 0],
                    value: 7,
                },
                sc_world::moving_blocks::Block {
                    offset: [0, 1, 0],
                    value: 6,
                },
                sc_world::moving_blocks::Block {
                    offset: [0, 2, 0],
                    value: 7,
                },
            ],
        };
        let mesh = sc_render::moving_view::mesh(&world, &set, set.anchor()).unwrap();
        let VertexAttributeValues::Float32x3(points) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            panic!()
        };
        let VertexAttributeValues::Float32x3(normals) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap()
        else {
            panic!()
        };
        let VertexAttributeValues::Float32x4(colors) =
            mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap()
        else {
            panic!()
        };
        let normals_by_face = [
            [0., 0., 1.],
            [1., 0., 0.],
            [0., 0., -1.],
            [-1., 0., 0.],
            [0., 1., 0.],
            [0., -1., 0.],
        ];
        for sample in case["samples"].as_array().unwrap() {
            let point = [
                sample[0].as_f64().unwrap() as f32,
                sample[1].as_f64().unwrap() as f32,
                sample[2].as_f64().unwrap() as f32,
            ];
            let face = sample[3].as_u64().unwrap() as usize;
            let index = points
                .iter()
                .enumerate()
                .find(|(i, p)| **p == point && normals[*i] == normals_by_face[face])
                .unwrap()
                .0;
            let c = colors[index];
            let c = Color::linear_rgba(c[0], c[1], c[2], c[3]).to_srgba();
            let rgb = sample[4].as_u64().unwrap();
            for (i, v) in [c.red, c.green, c.blue].iter().enumerate() {
                assert!(
                    ((v * 255.).round() as i64 - ((rgb >> (16 - 8 * i)) & 255) as i64).abs() <= 1,
                    "point{point:?} face{face}"
                );
            }
        }
    }
}
#[test]
fn falling_state_survives_save_reload_and_rejects_inconsistent_legacy_headers() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = make_core(dir.path());
    c.simulation.terrain_mut().edit(IVec3::new(0, 70, 0), 7);
    c.simulation.terrain_mut().edit(IVec3::new(0, 71, 0), 6);
    c.edit(IVec3::new(1, 70, 0), 3);
    c.update_moving_blocks().unwrap();
    assert_eq!(c.simulation.moving_active().count(), 1);
    let expected = c.simulation.moving_active().next().unwrap().position;
    c.save().unwrap();
    let p = dir.path().join("world.server.json");
    let d: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    assert_eq!(d["version"], sc_sim::authority::SAVE_VERSION);
    let library = sc_server::world_library::Library {
        root: dir.path().into(),
    };
    let catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
    let draft = library.properties(&p, &catalog).unwrap();
    let mut rules = draft.rules.clone();
    rules.name = "Falling save".into();
    // Flat worlds permit Adventure/Creative properties; ordinary survival
    // mode administration is deliberately unavailable for these private courses.
    rules.mode = sc_world::world_rules::Mode::Adventure;
    library.apply_properties(&draft, rules, None, &catalog).unwrap();
    let mut reloaded = make_core(dir.path());
    assert_eq!(
        reloaded.simulation.moving_active().next().unwrap().position,
        expected
    );
    for tick in 1..=150 {
        c.simulation.set_tick(tick);
        reloaded.simulation.set_tick(tick);
        c.update_moving_blocks().unwrap();
        reloaded.update_moving_blocks().unwrap();
    }
    assert_eq!(
        c.simulation.terrain().value(IVec3::new(0, 65, 0)),
        reloaded.simulation.terrain().value(IVec3::new(0, 65, 0))
    );
    assert!(reloaded.simulation.moving_active().next().is_none());
    let mut bad = d;
    bad["version"] = 14.into();
    std::fs::write(&p, serde_json::to_vec(&bad).unwrap()).unwrap();
    let cfg = Config {
        natural_spawning: false,
        seed: 42,
        flat: true,
        survival: true,
        save: p,
        source: None,
    };
    assert!(Core::open(cfg, Catalog::load(std::path::Path::new("assets")).unwrap()).is_err());
}
#[test]
fn ordinary_mining_replicates_the_same_fall_to_local_and_tcp_clients() {
    use sc_world::protocol::{ClientMessage, Input, Intent, ServerMessage, Target, VERSION};
    use sc_server::server::{ClientIo, Runtime};
    use std::{
        sync::{Arc, atomic::AtomicBool},
        time::{Duration, Instant},
    };
    let dir = tempfile::tempdir().unwrap();
    let mut core = make_core(dir.path());
    core.simulation
        .set_spawn_point([2.5, 68. + sc_world::locomotion::EYE, 3.5]);
    let (id, token) = core.join("Miner".into(), None).unwrap();
    core.disconnect(id);
    core.local_owner = Some(id);
    core.simulation.terrain_mut().edit(IVec3::new(0, 69, 0), 3);
    for (y, v) in [(70, 7), (71, 6), (72, 7)] {
        core.simulation.terrain_mut().edit(IVec3::new(0, y, 0), v);
    }
    for x in -2..=2 {
        for z in -2..=4 {
            core.simulation.terrain_mut().edit(IVec3::new(x, 67, z), 3);
        }
    }
    let mut a = core.player(id).unwrap().saved();
    a.view.position = [0.5, 68. + sc_world::locomotion::EYE, 3.5];
    a.body = Some(sc_world::locomotion::Body {
        position: [0.5, 68., 3.5],
        ..default()
    });
    a.view.inventory.add_slot(0, 115, 1);
    core.put_player(a.view.id, a);
    let mut runtime = Runtime::new(
        core,
        Some("127.0.0.1:0".parse().unwrap()),
        Arc::new(AtomicBool::new(false)),
        None,
    )
    .unwrap();
    let mut local = runtime.attach_local();
    let mut remote = ClientIo::connect(runtime.address().unwrap()).unwrap();
    for (io, token) in [(&mut local, Some(token)), (&mut remote, None)] {
        io.send(&ClientMessage::Hello {
            capabilities: sc_world::extensions::capabilities(),
            version: VERSION,
            name: "Peer".into(),
            token,
            update_name: false,
            female: false,
            skin: String::new(),
            join_password: None,
        })
        .unwrap();
    }
    runtime.cycle();
    let mut remote_id = None;
    let deadline = Instant::now() + Duration::from_secs(3);
    while remote_id.is_none() && Instant::now() < deadline {
        runtime.poll_io();
        for m in remote.receive().unwrap() {
            if let ServerMessage::Welcome { player, .. } = m {
                remote_id = Some(player);
            }
        }
        if remote_id.is_none() {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    assert!(remote_id.is_some());
    local.receive().unwrap();
    type Frames = std::collections::BTreeMap<u64, serde_json::Value>;
    fn drain(io: &mut ClientIo, frames: &mut Frames, expected: u64) -> bool {
        let mut acknowledged = false;
        for m in io.receive().unwrap() {
            match m {
                ServerMessage::Result {
                    sequence, accepted, ..
                } if sequence == expected => {
                    assert!(accepted);
                    acknowledged = true;
                }
                ServerMessage::MovingBlocks {
                    tick,
                    active,
                    settled,
                } => {
                    frames.insert(tick, serde_json::to_value((active, settled)).unwrap());
                }
                _ => {}
            }
        }
        acknowledged
    }
    let mut local_frames = std::collections::BTreeMap::new();
    let mut remote_frames = std::collections::BTreeMap::new();
    let mut began = false;
    for sequence in 1..=110 {
        let p = IVec3::new(0, 69, 0);
        let delta = p.as_vec3() + Vec3::splat(0.5)
            - Vec3::from_array(runtime.core.player(id).unwrap().view.position);
        let input = Input {
            active: true,
            dig: runtime.core.simulation.terrain().get(p) != 0,
            yaw: (-delta.x).atan2(-delta.z),
            pitch: delta.y.atan2(delta.xz().length()),
            target: Some(Target {
                cell: p.to_array(),
                value: runtime.core.simulation.terrain().value(p),
                revision: runtime
                    .core
                    .simulation
                    .chunk_revisions()
                    .get(&IVec2::ZERO)
                    .copied()
                    .unwrap_or(0),
            }),
            ..default()
        };
        let tick = runtime.core.tick();
        local
            .send(&ClientMessage::Command {
                sequence,
                tick,
                intent: Intent::Input(input),
            })
            .unwrap();
        remote
            .send(&ClientMessage::Command {
                sequence,
                tick,
                intent: Intent::Input(Input {
                    active: false,
                    ..default()
                }),
            })
            .unwrap();
        // Both transports must register this input before the accelerated
        // simulation tick. TCP delivery is not synchronous with send().
        let mut acknowledged = [false; 2];
        let deadline = Instant::now() + Duration::from_secs(2);
        while !acknowledged.into_iter().all(|a| a) && Instant::now() < deadline {
            runtime.poll_io();
            acknowledged[0] |= drain(&mut local, &mut local_frames, sequence);
            acknowledged[1] |= drain(&mut remote, &mut remote_frames, sequence);
            if !acknowledged.into_iter().all(|a| a) {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        assert!(acknowledged.into_iter().all(|a| a));
        runtime.cycle();
        began |= runtime.core.simulation.moving_active().next().is_some();
        for (io, frames) in [
            (&mut local, &mut local_frames),
            (&mut remote, &mut remote_frames),
        ] {
            drain(io, frames, 0);
        }
        std::thread::sleep(Duration::from_millis(1));
    }

    let deadline = Instant::now() + Duration::from_secs(2);
    while remote_frames != local_frames && Instant::now() < deadline {
        runtime.poll_io();
        drain(&mut local, &mut local_frames, 0);
        drain(&mut remote, &mut remote_frames, 0);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(began, "ordinary mining must start a fall");
    assert!(runtime.core.simulation.moving_active().next().is_none());
    assert_eq!(
        runtime.core.simulation.terrain().get(IVec3::new(0, 68, 0)),
        7
    );
    assert!(local_frames.len() > 20);
    assert_eq!(local_frames, remote_frames);
    local
        .send(&ClientMessage::Command {
            sequence: 111,
            tick: runtime.core.tick(),
            intent: Intent::Save,
        })
        .unwrap();
    runtime.cycle();
    assert!(
        local
            .receive()
            .unwrap()
            .iter()
            .any(|m| matches!(m, ServerMessage::Saved { .. }))
    );
    drop(runtime);
    let restored = make_core(dir.path());
    assert_eq!(restored.simulation.terrain().get(IVec3::new(0, 68, 0)), 7);
    assert!(
        serde_json::from_value::<ClientMessage>(serde_json::json!({"MovingBlocks":{"active":[]}}))
            .is_err()
    );
}
