//! Production input and actual Runtime reload; running authority is read only.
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
            save: dir.path().join("animal-eating.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    sc_validation::animal_eating_course::prepare(&mut c).unwrap();
    for player_id in c.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        c.simulation
            .configure_player(player_id, |a| {
                a.view.inventory.remove_slot(0, 9999);
                a.view.inventory.add_slot(0, 19, 3);
            })
            .unwrap();
    }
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
    ready(&mut h);
    (h, who, other)
}
fn ready(h: &mut Harness) {
    for p in 0..h.peers.len() {
        inventory_command(h, p, Intent::Input(Input::default()), true).unwrap();
    }
    h.wait(|h| h.peers.iter().all(|p| p.creatures.len() == 1))
        .unwrap();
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
    let catalog = h.runtime.core.simulation.catalog().clone();
    let tokens: Vec<_> = h.peers.iter().map(|p| p.token.clone()).collect();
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
    ready(&mut h);
    h
}

fn input() -> Intent {
    Intent::Input(Input {
        active: true,
        yaw: std::f32::consts::PI,
        ..Default::default()
    })
}
fn eater(h: &Harness) -> &sc_world::animal_eating::State {
    h.runtime
        .core
        .creatures()
        .next()
        .unwrap()
        .navigation
        .as_ref()
        .unwrap()
        .eating
        .as_ref()
        .unwrap()
}
fn drive(h: &mut Harness, who: usize, label: &str, condition: impl Fn(&Harness) -> bool) {
    for _ in 0..1500 {
        inventory_command(h, who, input(), true).unwrap();
        if condition(h) {
            return;
        }
    }
    panic!(
        "Eating timeout {label}: state {:?}, body {:?}, drops {:?}",
        eater(h),
        h.runtime.core.creatures().next().unwrap().view,
        h.runtime.core.simulation.pickable_snapshot().items
    );
}
fn drop_one(h: &mut Harness, who: usize) -> u64 {
    let expected = h.peers[who].you.as_ref().unwrap().inventory.slot(0);
    inventory_command(
        h,
        who,
        Intent::WorldDrop {
            inventory: if h.runtime.core.simulation.survival() {
                WorldDropSource::Bag
            } else {
                WorldDropSource::Creative
            },
            slot: 0,
            expected,
            single: true,
            direction: [0., -0.25, 0.9375f32.sqrt()],
        },
        true,
    )
    .unwrap();
    drive(h, who, "drop event", |h| {
        !h.runtime
            .core
            .simulation
            .pickable_snapshot()
            .items
            .is_empty()
    });
    h.runtime.core.simulation.pickable_snapshot().items[0].id
}
fn eating(h: &Harness) -> bool {
    eater(h).phase == sc_world::animal_eating::Phase::Eat && eater(h).feed && eater(h).eat_time > 1.
}
fn gone(h: &Harness, id: u64) -> bool {
    h.runtime.core.simulation.pickables().all(|p| p.id != id)
}
fn count(h: &Harness, who: usize) -> u32 {
    h.peers[who].you.as_ref().unwrap().inventory.slot(0).count
}
#[test]
fn animal_eating_authority_real_drop_consume_two_replicas_actual_restart_modes_local_tcp() {
    let mut cases = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let (mut h, who, other) = setup(survival, tcp, |_| {});
            let before = count(&h, who);
            let id = drop_one(&mut h, who);
            drive(&mut h, who, "approach and feed", eating);
            let feeding = json!({"time":h.runtime.core.simulation.time().elapsed,"position":h.runtime.core.creatures().next().unwrap().view.position,"eat_time":eater(&h).eat_time,"food":h.runtime.core.simulation.pickable_snapshot().items});
            drive(&mut h, who, "consume", |h| {
                gone(h, id) && eater(h).satiation > 0.
            });
            let satiation = eater(&h).satiation;
            assert!(satiation >= 0.9);
            let saved = save(&mut h);
            let state = saved["creatures"][0]["navigation"]["eating"].clone();
            assert_eq!(state.as_object().unwrap().len(), 1);
            assert_eq!(saved["version"], sc_sim::authority::SAVE_VERSION);
            assert!(h.peers[who].pickables.iter().all(|p| p.id != id));
            assert!(h.peers[other].pickables.iter().all(|p| p.id != id));
            assert_eq!(count(&h, who), if survival { before - 1 } else { before });
            h = restart(h, tcp);
            assert_eq!(eater(&h).satiation, 0.);
            assert_eq!(eater(&h).current, None);
            assert_eq!(serde_json::to_value(eater(&h)).unwrap(), state);
            let second = drop_one(&mut h, who);
            drive(&mut h, who, "second meal after actual restart", |h| {
                gone(h, second) && eater(h).satiation > 0.
            });
            cases.push(json!({"survival":survival,"tcp":tcp,"feeding":feeding,"satiation_after_meal":satiation,"actual_runtime_restart":true,"random_preserved":true,"transient_satiation_reset":true,"second_meal":true,"replicas_agree":true,"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/eating-authority-consume.json",
        serde_json::to_vec_pretty(&cases).unwrap(),
    )
    .unwrap();
}
#[test]
fn animal_eating_authority_mid_meal_reload_and_static_diet_mismatch_and_horse_bread() {
    let mut cases = Vec::new();
    for tcp in [false, true] {
        let (mut h, who, _) = setup(true, tcp, |_| {});
        let id = drop_one(&mut h, who);
        drive(&mut h, who, "midmeal", eating);
        let before = eater(&h).eat_time;
        let saved = save(&mut h);
        assert_eq!(saved["pickables"]["items"][0]["count"], 1);
        h = restart(h, tcp);
        assert_eq!(eater(&h).satiation, 0.);
        drive(&mut h, who, "restart reacquire", eating);
        assert!(eater(&h).eat_time > 3.5);
        drive(&mut h, who, "restarted meal finish", |h| {
            gone(h, id) && eater(h).satiation > 0.
        });
        cases.push(json!({"tcp":tcp,"case":"midmeal-actual-runtime-restart","old_remaining":before,"fresh_timer_reacquired":true,"post_runtime_state_injection":false}));
        for horse in [false, true] {
            let (mut h, who, _) = setup(true, tcp, |c| {
                for player_id in c.simulation.player_ids().collect::<Vec<_>>().into_iter() {
                    c.simulation
                        .configure_player(player_id, |a| {
                            a.view.inventory.remove_slot(0, 9999);
                            a.view.inventory.add_slot(0, 177, 3);
                        })
                        .unwrap();
                }
                if horse {
                    let resident_id = c.creatures().next().unwrap().view.id;
                    c.configure_creature(resident_id, |creature| {
                        creature.view.model = "Horse_Bay".into();
                    });
                }
            });
            let id = drop_one(&mut h, who);
            if horse {
                drive(&mut h, who, "horse bread", |h| {
                    gone(h, id) && eater(h).satiation > 0.
                });
            } else {
                let time = h.runtime.core.simulation.time().elapsed;
                drive(&mut h, who, "wrong diet wait", |h| {
                    h.runtime.core.simulation.time().elapsed > time + 8.
                });
                assert_eq!(eater(&h).importance, 0.);
                assert_eq!(eater(&h).satiation, 0.);
                assert_eq!(eater(&h).current, None);
                assert!(!gone(&h, id));
            }
            cases.push(json!({"tcp":tcp,"case":if horse{"horse-bread-consumed"}else{"cow-bread-rejected"},"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/eating-authority-diet-reload.json",
        serde_json::to_vec_pretty(&cases).unwrap(),
    )
    .unwrap();
}
#[test]
fn animal_eating_authority_player_pickup_clears_animal_target_without_satiation() {
    let mut cases = Vec::new();
    for tcp in [false, true] {
        let (mut h, who, _) = setup(true, tcp, |_| {});
        let id = drop_one(&mut h, who);
        drive(&mut h, who, "pickup meal", eating);
        for _ in 0..150 {
            if gone(&h, id) {
                break;
            }
            let p = h
                .runtime
                .core
                .simulation
                .pickables()
                .find(|p| p.id == id)
                .cloned()
                .unwrap();
            let d = Vec3::from_array(p.position)
                - Vec3::from_array(h.peers[who].you.as_ref().unwrap().position);
            let i = Input {
                active: true,
                yaw: (-d.x).atan2(-d.z),
                axes: [0., 0., -1.],
                ..Default::default()
            };
            inventory_command(&mut h, who, Intent::Input(i), true).unwrap();
        }
        assert!(gone(&h, id));
        save(&mut h);
        assert_eq!(count(&h, who), 3);
        assert_eq!(eater(&h).satiation, 0.);
        assert_eq!(eater(&h).current, None);
        cases.push(json!({"tcp":tcp,"ordinary_forward_walk":true,"player_recovered_count":3,"animal_satiation":0,"removed_callback_cleared_target":true,"post_runtime_state_injection":false}));
    }
    std::fs::write(
        "validation/eating-authority-pickup.json",
        serde_json::to_vec_pretty(&cases).unwrap(),
    )
    .unwrap();
}
