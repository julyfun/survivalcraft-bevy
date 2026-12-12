//! Running Runtime is read only; all gameplay uses production local/TCP intents.
use super::*;
use serde_json::{Value, json};
fn setup(survival: bool, tcp: bool, declare: impl FnOnce(&mut Core)) -> (Harness, usize, usize) {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival,
            save: dir.path().join("eggs.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    sc_validation::eggs_course::prepare(&mut c).unwrap();
    declare(&mut c);
    c.save().unwrap();
    let tokens: Vec<_> = c.players().map(|a| a.token.clone()).collect();
    let runtime = Runtime::new(
        c,
        Some("127.0.0.1:0".parse().unwrap()),
        Arc::new(AtomicBool::new(false)),
        None,
    )
    .unwrap();
    let mut h = Harness {
        runtime,
        peers: Vec::new(),
        _dir: dir,
    };
    let who = h.add(tcp, Some(tokens[0].clone())).unwrap();
    let other = h.add(!tcp, Some(tokens[1].clone())).unwrap();
    for p in 0..2 {
        inventory_command(&mut h, p, Intent::Input(Input::default()), true).unwrap();
    }
    (h, who, other)
}
fn input(slot: u8, aim: bool) -> Input {
    Input {
        selected: slot,
        active: true,
        aim,
        yaw: 0.,
        pitch: -0.35,
        ..Default::default()
    }
}
fn drive(
    h: &mut Harness,
    who: usize,
    request: Input,
    label: &str,
    done: impl Fn(&Harness) -> bool,
) {
    let mut trace = Vec::new();
    for i in 0..1600 {
        inventory_command(h, who, Intent::Input(request.clone()), true).unwrap();
        if i < 12 || i % 50 == 0 {
            trace.push(json!({"tick":h.runtime.core.tick(),"dt":h.runtime.core.simulation.step_delta(),"elapsed":h.runtime.core.simulation.time().elapsed,"creatures":h.runtime.core.simulation.saved_creatures(),"inventory":h.peers[who].you.as_ref().map(|p|&p.inventory),"projectiles":h.runtime.core.simulation.projectiles().collect::<Vec<_>>(),"transient":h.runtime.core.creatures().map(|c|c.navigation.as_ref().map(|n|format!("lay={:?} behavior={:?} random_feed={:?}",n.laying,n.behavior,n.random_feed))).collect::<Vec<_>>()}));
        }
        if done(h) {
            return;
        }
    }
    std::fs::write(
        format!("target/eggs-debug-{label}.json"),
        serde_json::to_vec_pretty(&trace).unwrap(),
    )
    .unwrap();
    panic!(
        "Egg course {label}: tick {}, creatures {}, items {}, aim {:?}, selected {:?}",
        h.runtime.core.tick(),
        h.runtime.core.simulation.creature_count(),
        h.runtime.core.simulation.pickable_count(),
        h.peers[who].you.as_ref().and_then(|p| p.aim.as_ref()),
        h.peers[who].you.as_ref().map(|p| p.selected)
    );
}
fn throw(h: &mut Harness, who: usize, slot: u8) {
    inventory_command(h, who, Intent::Input(input(slot, false)), true).unwrap();
    let attacks = h.peers[who]
        .you
        .as_ref()
        .unwrap()
        .ranged
        .as_ref()
        .map_or(0, |s| s.attacks);
    let mut request = input(slot, true);
    request.aim_started = true;
    inventory_command(h, who, Intent::Input(request), true).unwrap();
    drive(h, who, input(slot, true), "aim", |h| {
        h.peers[who]
            .you
            .as_ref()
            .unwrap()
            .aim
            .as_ref()
            .is_some_and(|a| a.slot == slot)
    });
    inventory_command(h, who, Intent::Input(input(slot, false)), true).unwrap();
    drive(h, who, input(slot, false), "throw", |h| {
        h.peers[who]
            .you
            .as_ref()
            .unwrap()
            .ranged
            .as_ref()
            .is_some_and(|s| s.attacks == attacks + 1)
    });
}
fn save(h: &mut Harness) -> Value {
    for p in 0..h.peers.len() {
        inventory_command(h, p, Intent::Input(Input::default()), true).unwrap();
    }
    h.peers[0].saved = false;
    inventory_command(h, 0, Intent::Save, true).unwrap();
    h.wait(|h| h.peers[0].saved).unwrap();
    serde_json::from_slice(&std::fs::read(&h.runtime.core.storage.save).unwrap()).unwrap()
}
fn restart(h: Harness, tcp: bool) -> Harness {
    let cfg = h.runtime.core.launch_config();
    let cat = h.runtime.core.simulation.catalog().clone();
    let tokens: Vec<_> = h.peers.iter().map(|p| p.token.clone()).collect();
    let Harness {
        runtime,
        peers,
        _dir,
    } = h;
    drop(peers);
    drop(runtime);
    let c = Core::open(cfg, cat).unwrap();
    let runtime = Runtime::new(
        c,
        Some("127.0.0.1:0".parse().unwrap()),
        Arc::new(AtomicBool::new(false)),
        None,
    )
    .unwrap();
    let mut h = Harness {
        runtime,
        peers: Vec::new(),
        _dir,
    };
    h.add(tcp, Some(tokens[0].clone())).unwrap();
    h.add(!tcp, Some(tokens[1].clone())).unwrap();
    for p in 0..2 {
        inventory_command(&mut h, p, Intent::Input(Input::default()), true).unwrap();
    }
    h
}
#[test]
fn eggs_runtime_throw_hatch_cooked_no_spawn_drop_no_hatch_and_actual_reload_modes_transports() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let (mut h, who, other) = setup(survival, tcp, |c| c.simulation.clear_creatures());
            throw(&mut h, who, 0);
            drive(&mut h, who, input(0, false), "raw collision hatch", |h| {
                h.peers.iter().all(|p| p.creatures.len() == 1)
                    && h.runtime.core.simulation.projectiles().next().is_none()
            });
            let first = h.peers[who].creatures[0].id;
            assert_eq!(h.peers[who].creatures[0].model, "Ostrich");
            assert_eq!(
                h.runtime
                    .core
                    .creatures()
                    .next()
                    .unwrap()
                    .model_state
                    .as_ref()
                    .unwrap()
                    .spawn_duration,
                0.25
            );
            let before = save(&mut h);
            assert_eq!(before["version"], sc_sim::authority::SAVE_VERSION);
            let random = before["blast"]["state"]["egg_random"].clone();
            let throwing = before["blast"]["state"]["throw_random"].clone();
            assert!(!random.is_null() && !throwing.is_null());
            let next = before["next_creature"].as_u64().unwrap();
            assert_eq!(next, first + 1);
            h = restart(h, tcp);
            assert_eq!(
                h.runtime
                    .core
                    .creatures()
                    .next()
                    .unwrap()
                    .model_state
                    .as_ref()
                    .unwrap()
                    .spawn_duration,
                2.
            );
            assert_eq!(h.runtime.core.simulation.next_creature(), Some(next));
            assert_eq!(
                serde_json::to_value(&h.runtime.core.simulation.blast_runtime().egg_random)
                    .unwrap(),
                random
            );
            assert_eq!(
                serde_json::to_value(&h.runtime.core.simulation.weapon_randoms().throwing).unwrap(),
                throwing
            );
            throw(&mut h, who, 1);
            drive(&mut h, who, input(1, false), "cooked disintegration", |h| {
                h.runtime.core.simulation.projectiles().next().is_none()
            });
            assert_eq!(h.runtime.core.simulation.creature_count(), 1);
            assert_eq!(
                serde_json::to_value(&h.runtime.core.simulation.blast_runtime().egg_random)
                    .unwrap(),
                random
            );
            throw(&mut h, who, 0);
            drive(&mut h, who, input(0, false), "next hatch", |h| {
                h.peers.iter().all(|p| p.creatures.len() == 2)
            });
            assert!(h.peers[other].creatures.iter().any(|a| a.id == next));
            let count = h.peers[who].you.as_ref().unwrap().inventory.slot(0).count;
            assert_eq!(count, if survival { 2 } else { 9999 });
            let expected = h.peers[who].you.as_ref().unwrap().inventory.slot(0);
            inventory_command(
                &mut h,
                who,
                Intent::WorldDrop {
                    inventory: if survival {
                        WorldDropSource::Bag
                    } else {
                        WorldDropSource::Creative
                    },
                    slot: 0,
                    expected,
                    single: true,
                    direction: [0., -0.25, -0.9375f32.sqrt()],
                },
                true,
            )
            .unwrap();
            let until = h.runtime.core.tick() + 150;
            drive(
                &mut h,
                who,
                input(0, false),
                "ground egg does not hatch",
                |h| h.runtime.core.tick() >= until,
            );
            assert_eq!(h.runtime.core.simulation.creature_count(), 2);
            let final_save = save(&mut h);
            assert_eq!(final_save["next_creature"], next + 1);
            reports.push(json!({"survival":survival,"tcp_owner":tcp,"raw_projectile_hatched":true,"cooked_and_ground_pickable_did_not_hatch":true,"actual_runtime_restart":true,"random_streams_preserved":true,"spawn_duration_resets_025_to_2_on_load":true,"monotonic_ids":[first,next],"both_replicas_observed":true,"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/eggs-authority-throw-reload.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
#[test]
fn eggs_runtime_natural_laying_pickup_furnace_cooking_modes_transports() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let (mut h, who, other) = setup(survival, tcp, |_| {});
            let value = sc_world::eggs::laid_value(35);
            drive(&mut h, who, input(0, false), "natural egg", |h| {
                h.peers[who]
                    .pickables
                    .iter()
                    .any(|p| p.value == value && !p.removed)
            });
            let laid = h.peers[who]
                .pickables
                .iter()
                .find(|p| p.value == value && !p.removed)
                .unwrap()
                .clone();
            assert!(h.peers[other].pickables.iter().any(|p| p.id == laid.id));
            assert!(
                h.runtime
                    .core
                    .creatures()
                    .next()
                    .unwrap()
                    .navigation
                    .as_ref()
                    .unwrap()
                    .laying
                    .is_some()
            );
            let desired = Vec3::from_array(laid.position);
            for _ in 0..450 {
                if h.peers[who]
                    .you
                    .as_ref()
                    .unwrap()
                    .inventory
                    .counts()
                    .get(&value)
                    .copied()
                    .unwrap_or(0)
                    > 0
                {
                    break;
                }
                let eye = Vec3::from_array(h.peers[who].you.as_ref().unwrap().position);
                let d = desired - eye;
                let req = Input {
                    active: true,
                    yaw: (-d.x).atan2(-d.z),
                    axes: [0., 0., -1.],
                    ..Default::default()
                };
                inventory_command(&mut h, who, Intent::Input(req), true).unwrap();
            }
            assert!(
                h.peers[who]
                    .you
                    .as_ref()
                    .unwrap()
                    .inventory
                    .counts()
                    .get(&value)
                    .copied()
                    .unwrap_or(0)
                    > 0
            );
            let eye = Vec3::from_array(h.peers[who].you.as_ref().unwrap().position);
            let cell = IVec3::new(2, 65, -2);
            let d = cell.as_vec3() + Vec3::splat(0.5) - eye;
            let mut req = Input {
                active: true,
                yaw: (-d.x).atan2(-d.z),
                pitch: (d.y / d.length()).asin(),
                ..Default::default()
            };
            inventory_command(&mut h, who, Intent::Input(req.clone()), true).unwrap();
            let furnace_look = req.clone();
            req.use_item = true;
            req.target = Some(h.target(cell));
            inventory_command(&mut h, who, Intent::Input(req), true).unwrap();
            h.wait(|h| h.peers[who].furnace.is_some()).unwrap();
            let slot = h.peers[who]
                .you
                .as_ref()
                .unwrap()
                .inventory
                .slots
                .iter()
                .position(|s| s.value == value && s.count > 0)
                .unwrap() as u8;
            let move_egg = container_intent(
                &h.runtime.core,
                h.peers[who].id,
                Some(cell.to_array()),
                slot,
                26,
                false,
                false,
            );
            inventory_command(&mut h, who, move_egg, true).unwrap();
            let water = container_intent(
                &h.runtime.core,
                h.peers[who].id,
                Some(cell.to_array()),
                11,
                27,
                false,
                false,
            );
            inventory_command(&mut h, who, water, true).unwrap();
            let fuel = container_intent(
                &h.runtime.core,
                h.peers[who].id,
                Some(cell.to_array()),
                10,
                sc_world::furnace::FUEL as u8,
                true,
                false,
            );
            inventory_command(&mut h, who, fuel, true).unwrap();
            let cooked = (value & !(2 << 14)) | (1 << 14);
            drive(&mut h, who, furnace_look, "cooking collected egg", |h| {
                h.runtime.core.simulation.furnaces_snapshot()[&cell.to_array()]
                    .slot(3)
                    .value
                    == cooked
            });
            assert_eq!(
                h.runtime.core.simulation.furnaces_snapshot()[&cell.to_array()]
                    .slot(4)
                    .value,
                91
            );
            let bag = &h.peers[who].you.as_ref().unwrap().inventory;
            let target_slot = (0..26)
                .find(|&i| bag.slot(i).count == 0 && bag.capacity(i, cooked) > 0)
                .unwrap() as u8;
            let take = container_intent(
                &h.runtime.core,
                h.peers[who].id,
                Some(cell.to_array()),
                sc_world::crafting_table::RESULT as u8,
                target_slot,
                false,
                false,
            );
            inventory_command(&mut h, who, take, true).unwrap();
            assert_eq!(
                h.peers[who]
                    .you
                    .as_ref()
                    .unwrap()
                    .inventory
                    .slot(target_slot as usize)
                    .value,
                cooked
            );
            let saved = save(&mut h);
            assert!(!saved["creatures"][0]["navigation"]["laying"]["random"].is_null());
            reports.push(json!({"survival":survival,"tcp_owner":tcp,"declared_bird_id":sc_validation::eggs_course::BIRD,"natural_laying_pickable":laid,"both_replicas_observed_drop":true,"ordinary_movement_pickup":true,"collected_laid_egg_cooked_in_real_furnace":true,"container_transfer_result":cooked,"target_slot":target_slot,"returned_water_bucket":true,"source_cooked_data_clears_laid":true,"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/eggs-authority-natural-cooking.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
#[test]
fn eggs_runtime_population_cap_includes_both_online_players_and_only_notifies_owner() {
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let (mut h, who, other) = setup(false, tcp, |c| {
            c.simulation.clear_creatures();
            for i in 0..42 {
                c.import_creature(sc_sim::authority::Creature {
                    constant_spawn: false,
                    udder: None,
                    navigation: None,
                    model_state: None,
                    loot: None,
                    life: None,
                    body: None,
                    home: [25. + i as f32, 25.],
                    view: CreatureView {
                        id: 1000 + i,
                        model: "Bass_Sea".into(),
                        position: [25. + i as f32, 65., 25.],
                        yaw: 0.,
                        phase: 0.,
                        speed: 0.,
                        health: 1.,
                        pose: None,
                    },
                });
            }
        });
        assert_eq!(h.runtime.core.simulation.connected().len(), 2);
        throw(&mut h, who, 0);
        drive(&mut h, who, input(0, false), "44 to 45", |h| {
            h.peers.iter().all(|p| p.creatures.len() == 43)
        });
        throw(&mut h, who, 0);
        drive(&mut h, who, input(0, false), "cap notice", |h| {
            !h.peers[who].creature_notices.is_empty()
        });
        assert_eq!(h.runtime.core.simulation.creature_count(), 43);
        assert_eq!(
            h.peers[who].creature_notices,
            vec![sc_world::eggs::Notice::TooManyCreatures]
        );
        assert!(h.peers[other].creature_notices.is_empty());
        reports.push(json!({"tcp_owner":tcp,"creatures":43,"online_players":2,"next_hatch_blocked_at_45":true,"only_owner_receives_typed_notice":true,"post_runtime_state_injection":false}));
    }
    std::fs::write(
        "validation/eggs-authority-cap.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}

#[test]
fn eggs_runtime_bomb_throw_registration_original_creation_time_reload_and_real_explosion() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for (slot, id) in [(5, 201), (6, 228)] {
            let (mut h, who, other) = setup(survival, true, |c| c.simulation.clear_creatures());
            throw(&mut h, who, slot);
            let p = h
                .runtime
                .core
                .simulation
                .projectiles()
                .find(|p| p.value & 1023 == id)
                .unwrap()
                .clone();
            assert_eq!(p.stop, 2);
            let trail = p.trail.as_ref().unwrap();
            assert_eq!(trail.size, 0.33);
            assert_eq!(trail.offset, [0., 0.25, 0.1]);
            assert!(!p.incendiary);
            let until = p.creation_time + 2.;
            drive(&mut h, who, input(slot, false), "bomb before save", |h| {
                h.runtime.core.simulation.time().elapsed >= until
            });
            assert!(
                h.runtime
                    .core
                    .simulation
                    .projectiles()
                    .any(|q| q.id == p.id)
            );
            save(&mut h);
            h = restart(h, true);
            let loaded = h
                .runtime
                .core
                .simulation
                .projectiles()
                .find(|q| q.id == p.id)
                .unwrap();
            assert_eq!(loaded.creation_time, p.creation_time);
            assert_eq!(loaded.stop, 2);
            assert!(loaded.trail.is_some());
            assert_eq!(loaded.owner, None);
            let until = p.creation_time + 4.9;
            drive(
                &mut h,
                who,
                input(slot, false),
                "bomb strict preexpiry",
                |h| h.runtime.core.simulation.time().elapsed >= until,
            );
            assert!(
                h.runtime
                    .core
                    .simulation
                    .projectiles()
                    .any(|q| q.id == p.id && !q.removed)
            );
            assert!(
                !h.peers[other]
                    .blasts
                    .iter()
                    .any(|e| matches!(e, sc_world::blast::Effect::Explosion { .. }))
            );
            drive(&mut h, who, input(slot, false), "bomb explosion", |h| {
                h.peers.iter().all(|p| {
                    p.blasts
                        .iter()
                        .any(|e| matches!(e, sc_world::blast::Effect::Explosion { .. }))
                })
            });
            assert!(h.runtime.core.simulation.time().elapsed - p.creation_time > 5.);
            assert!(h.runtime.core.simulation.time().elapsed - p.creation_time < 5.25);
            assert!(
                h.runtime
                    .core
                    .simulation
                    .projectiles()
                    .all(|q| q.id != p.id)
            );
            reports.push(json!({"survival":survival,"tcp_owner":true,"block":id,"actual_runtime_restart":true,"registration_stop_do_nothing":true,"loaded_trail_registered":true,"original_creation_time_preserved":true,"strict_five_second_fuse":true,"both_peers_receive_real_explosion":true,"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/eggs-authority-bomb.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}

#[test]
fn eggs_runtime_collision_frame_atomic_save_retires_projectile_without_replaying_hatch() {
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let (mut h, who, _) = setup(true, tcp, |c| c.simulation.clear_creatures());
        throw(&mut h, who, 0);
        h.wait(|h| h.runtime.core.simulation.creature_count() == 1)
            .unwrap();
        let removed: Vec<_> = h
            .runtime
            .core
            .simulation
            .projectiles()
            .filter(|p| p.removed)
            .map(|p| p.id)
            .collect();
        assert_eq!(removed.len(), 1);
        let saved: Value =
            serde_json::from_slice(&std::fs::read(&h.runtime.core.storage.save).unwrap()).unwrap();
        assert_eq!(saved["version"], sc_sim::authority::SAVE_VERSION);
        assert_eq!(saved["blast"]["retired"], json!(removed));
        assert_eq!(saved["blast"]["entities"].as_array().unwrap().len(), 1);
        h = restart(h, tcp);
        assert!(h.runtime.core.simulation.projectiles().next().is_none());
        let until = h.runtime.core.tick() + 90;
        drive(
            &mut h,
            who,
            input(0, false),
            "retired collision does not replay",
            |h| h.runtime.core.tick() >= until,
        );
        assert_eq!(h.runtime.core.simulation.creature_count(), 1);
        assert_eq!(h.runtime.core.simulation.next_creature(), Some(2));
        reports.push(json!({"tcp_owner":tcp,"automatic_save_on_collision_frame":true,"actual_runtime_restart":true,"retired_projectiles":removed,"hatch_not_replayed":true,"post_runtime_state_injection":false}));
    }
    std::fs::write(
        "validation/eggs-authority-atomic-save.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}

#[test]
fn eggs_runtime_normal_right_button_interacts_with_furnace_before_aim_for_all_held_throwables() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            for slot in [0, 1, 3, 4, 5, 6] {
                let (mut h, who, _) = setup(survival, tcp, |c| c.simulation.clear_creatures());
                let inventory = h.peers[who].you.as_ref().unwrap().inventory.clone();
                let cell = IVec3::new(2, 65, -2);
                let eye = Vec3::from_array(h.peers[who].you.as_ref().unwrap().position);
                let d = cell.as_vec3() + Vec3::splat(0.5) - eye;
                let request = Input {
                    active: true,
                    selected: slot,
                    yaw: (-d.x).atan2(-d.z),
                    pitch: (d.y / d.length()).asin(),
                    ..Default::default()
                };
                inventory_command(&mut h, who, Intent::Input(request.clone()), true).unwrap();
                let press = Input {
                    aim: true,
                    aim_started: true,
                    use_item: true,
                    target: Some(h.target(cell)),
                    ..request.clone()
                };
                inventory_command(&mut h, who, Intent::Input(press), true).unwrap();
                h.wait(|h| h.peers[who].furnace.is_some()).unwrap();
                let until = h.runtime.core.tick() + 12;
                drive(
                    &mut h,
                    who,
                    Input {
                        aim: true,
                        ..request
                    },
                    "held mouse after interact",
                    |h| h.runtime.core.tick() >= until,
                );
                assert!(h.runtime.core.simulation.projectiles().next().is_none());
                assert!(h.peers[who].you.as_ref().unwrap().aim.is_none());
                assert_eq!(h.peers[who].you.as_ref().unwrap().inventory, inventory);
                inventory_command(&mut h, who, Intent::CloseCrafting, true).unwrap();
                throw(&mut h, who, slot);
                assert_eq!(
                    h.peers[who]
                        .you
                        .as_ref()
                        .unwrap()
                        .ranged
                        .as_ref()
                        .unwrap()
                        .attacks,
                    1
                );
                reports.push(json!({"survival":survival,"tcp_owner":tcp,"slot":slot,"ordinary_right_button_use_before_aim":true,"held_mouse_does_not_throw_through_container":true,"release_then_throw_after_closing":true,"post_runtime_state_injection":false}));
            }
        }
    }
    std::fs::write(
        "validation/eggs-authority-use-before-aim.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
