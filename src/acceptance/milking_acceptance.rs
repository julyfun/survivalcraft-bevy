//! Production Runtime input, two replicas and actual reload. All declarations
//! finish before Runtime::new; the running authority is only read here.
use super::*;
use sc_sim::authority::Creature;
use sc_world::{
    locomotion::{Body, BodyId},
    milking,
};
use serde_json::{Value, json};
fn setup(survival: bool, tcp: bool, declare: impl FnOnce(&mut Core)) -> (Harness, usize, usize) {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival,
            save: dir.path().join("milking.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    sc_validation::milking_course::prepare(&mut c).unwrap();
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
    let other = h.add(true, Some(tokens[1].clone())).unwrap();
    for peer in 0..h.peers.len() {
        inventory_command(&mut h, peer, Intent::Input(Input::default()), true).unwrap();
    }
    h.wait(|h| {
        h.peers
            .iter()
            .all(|p| p.creatures.iter().any(|a| a.id == 900))
    })
    .unwrap();
    (h, who, other)
}
fn input(h: &Harness, who: usize, slot: u8, use_item: bool, active: bool) -> Input {
    let eye = Vec3::from_array(h.peers[who].you.as_ref().unwrap().position);
    let cow = h.peers[who].creatures.iter().find(|a| a.id == 900).unwrap();
    let d = Vec3::from_array(cow.position) + Vec3::Y * 0.9 - eye;
    Input {
        active,
        use_item,
        selected: slot,
        yaw: (-d.x).atan2(-d.z),
        pitch: (d.y / d.length()).asin(),
        ..Default::default()
    }
}
fn command(h: &mut Harness, who: usize, slot: u8, use_item: bool, active: bool) {
    let i = input(h, who, slot, use_item, active);
    inventory_command(h, who, Intent::Input(i), true).unwrap();
}
fn synchronize(h: &mut Harness, who: usize, slot: u8) {
    let tick = h.runtime.core.tick();
    for _ in 0..60 {
        command(h, who, slot, false, true);
        if h.peers[who].tick > tick + 5 {
            return;
        }
    }
    panic!("milking snapshot timeout");
}
fn item(h: &Harness, who: usize, slot: usize) -> u32 {
    h.peers[who]
        .you
        .as_ref()
        .unwrap()
        .inventory
        .slot(slot)
        .value
        & 1023
}
fn milk(h: &mut Harness, who: usize, slot: u8, expected: u32) {
    command(h, who, slot, true, true);
    synchronize(h, who, slot);
    assert_eq!(item(h, who, slot as usize), expected);
}
fn save(h: &mut Harness) -> Value {
    for who in 0..h.peers.len() {
        command(h, who, 0, false, false);
    }
    h.peers[0].saved = false;
    inventory_command(h, 0, Intent::Save, true).unwrap();
    h.wait(|h| h.peers[0].saved).unwrap();
    serde_json::from_slice(&std::fs::read(&h.runtime.core.storage.save).unwrap()).unwrap()
}
fn restart(h: Harness, tcp: bool) -> Harness {
    let tokens: Vec<_> = h.peers.iter().map(|p| p.token.clone()).collect();
    let cfg = h.runtime.core.launch_config();
    let catalog = h.runtime.core.simulation.catalog().clone();
    let Harness {
        runtime,
        peers,
        _dir,
    } = h;
    drop(peers);
    drop(runtime);
    let c = Core::open(cfg, catalog).unwrap();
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
    h.add(true, Some(tokens[1].clone())).unwrap();
    for peer in 0..h.peers.len() {
        inventory_command(&mut h, peer, Intent::Input(Input::default()), true).unwrap();
    }
    h.wait(|h| {
        h.peers
            .iter()
            .all(|p| p.creatures.iter().any(|a| a.id == 900))
    })
    .unwrap();
    h
}
#[test]
fn milking_authority_competing_clients_drink_return_bucket_dry_save_actual_restart() {
    let mut cases = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let (mut h, who, other) = setup(survival, tcp, |c| c.edit(IVec3::new(0, 66, 2), 45));
            for peer in [who, other] {
                let i = input(&h, peer, 0, true, true);
                h.peers[peer].send(Intent::Input(i)).unwrap();
            }
            synchronize(&mut h, who, 0);
            synchronize(&mut h, other, 0);
            let winner = if item(&h, who, 0) == 110 { who } else { other };
            let loser = if winner == who { other } else { who };
            assert_eq!(item(&h, winner, 0), 110);
            assert_eq!(item(&h, loser, 0), 90);
            let ids: Vec<_> = [who, other]
                .into_iter()
                .map(|p| {
                    h.peers[p]
                        .material_sounds
                        .iter()
                        .filter(|s| s.name == "Audio/Milked")
                        .map(|s| s.id)
                        .collect::<Vec<_>>()
                })
                .collect();
            assert_eq!(ids[0], ids[1]);
            assert_eq!(ids[0].len(), 1);
            let cell = IVec3::new(0, 66, 2);
            h.wait(|h| h.peers[winner].chunks.contains_key(&key(cell)))
                .unwrap();
            let chunk = &h.peers[winner].chunks[&key(cell)];
            let mut index =
                cell.y as u32 + 256 * ((cell.x & 15) as u32 + 16 * (cell.z & 15) as u32);
            let mut value = None;
            for (count, word) in sc_world::terrain_wire::decode_chunk(&chunk.data).unwrap().network_runs() {
                if index < count {
                    value = Some(word);
                    break;
                }
                index -= count;
            }
            let eye = Vec3::from_array(h.peers[winner].you.as_ref().unwrap().position);
            let d = cell.as_vec3() + Vec3::splat(0.5) - eye;
            let attempt = Input {
                target: Some(Target {
                    cell: cell.to_array(),
                    value: value.unwrap(),
                    revision: chunk.revision,
                }),
                active: true,
                use_item: true,
                yaw: (-d.x).atan2(-d.z),
                pitch: (d.y / d.length()).asin(),
                ..Default::default()
            };
            inventory_command(&mut h, winner, Intent::Input(attempt), true).unwrap();
            synchronize(&mut h, winner, 0);
            assert!(h.peers[winner].chest.is_none());
            assert!(
                h.runtime
                    .core
                    .player(h.peers[winner].id)
                    .unwrap()
                    .open_bench
                    .is_none()
            );
            let a = h.peers[winner].you.as_ref().unwrap();
            let food = a.food;
            let feed = Intent::ClothingMove {
                from: 0,
                to: 49,
                source: a.inventory.slot(0),
                target: a.clothes.slot(1),
                single: true,
                split: false,
            };
            inventory_command(&mut h, winner, feed, true).unwrap();
            synchronize(&mut h, winner, 0);
            assert_eq!(item(&h, winner, 0), 90);
            assert!(!survival || h.peers[winner].you.as_ref().unwrap().food > food);
            milk(&mut h, winner, 0, 90);
            milk(&mut h, loser, 1, 90);
            let saved = save(&mut h);
            assert_eq!(saved["version"], sc_sim::authority::SAVE_VERSION);
            let stamp = saved["creatures"][0]["udder"]["last"].clone();
            h = restart(h, tcp);
            assert!(
                h.peers
                    .iter()
                    .all(|p| !p.material_sounds.iter().any(|s| s.name == "Audio/Milked"))
            );
            milk(&mut h, who, 0, 90);
            milk(&mut h, other, 1, 90);
            let after = save(&mut h);
            assert_eq!(after["creatures"][0]["udder"]["last"], stamp);
            cases.push(json!({"survival":survival,"tcp":tcp,"competing_clients_one_milk":true,"same_sound_event":true,"full_milk_does_not_open_chest":true,"drink_returns_bucket":true,"dry_does_not_consume":true,"save_version":sc_sim::authority::SAVE_VERSION,"actual_runtime_restart":true,"no_sound_replay":true,"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/milking-authority-lifecycle.json",
        serde_json::to_vec_pretty(&cases).unwrap(),
    )
    .unwrap();
}
#[test]
fn milking_authority_regenerates_only_with_simulation_and_after_actual_restart() {
    let mut cases = Vec::new();
    for tcp in [false, true] {
        let (mut h, who, _) = setup(true, tcp, |c| {
            c.simulation.time_mut().elapsed = 1000.;
            c.simulation.time_mut().calendar.game_time = 1000.;
            let resident_id = c.creatures().next().unwrap().view.id;
            c.configure_creature(resident_id, |creature| {
                creature.udder = Some(milking::State { last: 100.9 });
            });
        });
        let elapsed = h.runtime.core.simulation.time().elapsed;
        for _ in 0..40 {
            h.pump().unwrap();
        }
        assert_eq!(h.runtime.core.simulation.time().elapsed, elapsed);
        let before = save(&mut h);
        h = restart(h, tcp);
        assert_eq!(h.runtime.core.simulation.time().elapsed, elapsed);
        milk(&mut h, who, 0, 90);
        for _ in 0..100 {
            if h.runtime.core.simulation.time().elapsed >= 1000.95 {
                break;
            }
            command(&mut h, who, 0, false, true);
        }
        assert!(h.runtime.core.simulation.time().elapsed >= 1000.95);
        milk(&mut h, who, 0, 110);
        let after = save(&mut h);
        assert!(
            after["creatures"][0]["udder"]["last"].as_f64().unwrap()
                > before["creatures"][0]["udder"]["last"].as_f64().unwrap()
        );
        cases.push(json!({"tcp":tcp,"paused_clock_unchanged":true,"declared_almost_due_before_runtime":true,"actual_runtime_restart":true,"ordinary_ticks_complete_regeneration":true,"post_runtime_state_injection":false}));
    }
    std::fs::write(
        "validation/milking-authority-regeneration.json",
        serde_json::to_vec_pretty(&cases).unwrap(),
    )
    .unwrap();
}
fn guard(c: &Core, id: u64, model: &str, position: [f32; 3]) -> Creature {
    Creature {
        constant_spawn: false,
        udder: None,
        navigation: None,
        model_state: None,
        loot: None,
        life: None,
        body: Some(Body {
            position,
            profile: c.simulation.catalog().bodies[model],
            ..Default::default()
        }),
        home: [position[0], position[2]],
        view: CreatureView {
            id,
            model: model.into(),
            position,
            yaw: 0.,
            phase: 0.,
            speed: 0.,
            health: 1.,
            pose: None,
        },
    }
}
#[test]
fn milking_authority_full_and_dry_attempts_recruit_only_same_herd_without_retargeting_busy_guard() {
    let mut cases = Vec::new();
    for tcp in [false, true] {
        for dry in [false, true] {
            let (mut h, who, other) = setup(true, tcp, |c| {
                let mut rules = c.rules();
                rules.mode = sc_world::world_rules::Mode::Harmless;
                c.simulation.set_world_rules(Some(rules));
                if dry {
                    let resident_id = c.creatures().next().unwrap().view.id;
                    let elapsed = c.simulation.time().elapsed;
                    c.configure_creature(resident_id, |creature| {
                        creature.udder = Some(milking::State { last: elapsed });
                    });
                }
                for (id, model, pos) in [
                    (901, "Bull_Brown", [8.5, 65., 3.5]),
                    (902, "Bull_Black", [-8.5, 65., 3.5]),
                    (903, "Bull_Brown", [18.5, 65., 3.5]),
                ] {
                    c.import_creature(guard(c, id, model, pos));
                }
            });
            milk(&mut h, who, 0, if dry { 90 } else { 110 });
            let chase = |h: &Harness, id: u64| {
                h.runtime
                    .core
                    .creatures()
                    .find(|a| a.view.id == id)
                    .and_then(|a| a.navigation.as_ref())
                    .and_then(|n| n.chase.as_ref())
                    .and_then(|s| s.target)
            };
            assert_eq!(chase(&h, 901), Some(BodyId::Player(h.peers[who].id)));
            assert_eq!(chase(&h, 902), None);
            assert_eq!(chase(&h, 903), None);
            milk(&mut h, other, 0, 90);
            assert_eq!(chase(&h, 901), Some(BodyId::Player(h.peers[who].id)));
            let health = h.peers[who].you.as_ref().unwrap().health;
            for _ in 0..600 {
                if h.peers[who].you.as_ref().unwrap().health < health {
                    break;
                }
                command(&mut h, who, 0, false, true);
            }
            assert!(
                h.peers[who].you.as_ref().unwrap().health < health,
                "Recruited bull never attacked"
            );
            cases.push(json!({"tcp":tcp,"initially_dry":dry,"same_herd_recruited":true,"other_herd_and_far_ignored":true,"busy_guard_not_retargeted":true,"guard_normal_brain_attacks":true,"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/milking-authority-herd.json",
        serde_json::to_vec_pretty(&cases).unwrap(),
    )
    .unwrap();
}
