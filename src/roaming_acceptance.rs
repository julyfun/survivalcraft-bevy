//! Mixed production transports. Only ordinary Input/Save after Runtime construction.
use super::*;
use serde_json::{Value, json};
pub(super) fn setup(survival: bool, tcp: bool) -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival,
            save: dir.path().join("roaming.server.json"),
            legacy: None,
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    crate::roaming_course::prepare(&mut c).unwrap();
    let tokens: Vec<_> = c.players.values().map(|p| p.token.clone()).collect();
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
    h.add(tcp, Some(tokens[0].clone())).unwrap();
    h.add(!tcp, Some(tokens[1].clone())).unwrap();
    h
}
pub(super) fn drive(h: &mut Harness, active: bool, label: &str, done: impl Fn(&Harness) -> bool) {
    for i in 0..2400 {
        if i % 4 == 0 {
            h.peers[0]
                .send(Intent::Input(Input {
                    active,
                    ..Default::default()
                }))
                .unwrap();
            h.peers[1].send(Intent::Input(Input::default())).unwrap();
        }
        h.pump().unwrap();
        if done(h) {
            return;
        }
    }
    std::fs::write("target/roaming-runtime-timeout.json",serde_json::to_vec_pretty(&json!({"label":label,"time":h.runtime.core.simulation.time().calendar.game_time,"creatures":h.runtime.core.creatures,"views":h.peers.iter().map(|p|&p.creatures).collect::<Vec<_>>()})).unwrap()).unwrap();
    panic!("roaming runtime timeout {label}");
}
pub(super) fn save(h: &mut Harness) -> Value {
    for p in 0..2 {
        inventory_command(h, p, Intent::Input(Input::default()), true).unwrap();
    }
    h.peers[0].saved = false;
    inventory_command(h, 0, Intent::Save, true).unwrap();
    h.wait(|h| h.peers[0].saved).unwrap();
    serde_json::from_slice(&std::fs::read(&h.runtime.core.config.save).unwrap()).unwrap()
}
pub(super) fn restart(h: Harness, tcp: bool) -> Harness {
    let cfg = h.runtime.core.config.clone();
    let cat = h.runtime.core.catalog.clone();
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
    h
}
#[test]
fn roaming_authority_bird_flies_fish_swims_two_replicas_pause_save12_and_actual_restart() {
    let mut rows = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let mut h = setup(survival, tcp);
            drive(&mut h, false, "warm", |h| {
                h.runtime.core.lighting.settled() && h.runtime.core.world.light_dirty.is_empty()
            });
            assert_eq!(h.runtime.core.simulation.time().calendar.game_time, 0.);
            drive(&mut h, true, "flight and swim", |h| {
                h.runtime
                    .core
                    .creatures
                    .iter()
                    .any(|c| c.view.model == "Seagull" && c.view.position[1] > 66.5)
                    && h.runtime.core.creatures.iter().any(|c| {
                        c.view.model == "Shark_Bull"
                            && (Vec3::from_array(c.view.position) - Vec3::new(0.5, 65., -22.5))
                                .length()
                                > 3.
                    })
            });
            let before = save(&mut h);
            assert_eq!(before["version"], 13);
            assert!(before["creatures"][0]["navigation"]["fly"].is_object());
            assert!(before["creatures"][1]["navigation"]["swim"].is_object());
            for p in &h.peers {
                assert_eq!(p.creatures.len(), 2);
                for c in &p.creatures {
                    let a = h
                        .runtime
                        .core
                        .creatures
                        .iter()
                        .find(|a| a.view.id == c.id)
                        .unwrap();
                    assert_eq!(c.position, a.view.position);
                }
            }
            let time = h.runtime.core.simulation.time().elapsed;
            let rng: Vec<_> = h
                .runtime
                .core
                .creatures
                .iter()
                .map(|c| {
                    let n = c.navigation.as_ref().unwrap();
                    n.fly.as_ref().or(n.swim.as_ref()).unwrap().random.state()
                })
                .collect();
            for _ in 0..80 {
                h.pump().unwrap();
            }
            assert_eq!(h.runtime.core.simulation.time().elapsed, time);
            let paused: Vec<_> = h
                .runtime
                .core
                .creatures
                .iter()
                .map(|c| {
                    let n = c.navigation.as_ref().unwrap();
                    n.fly.as_ref().or(n.swim.as_ref()).unwrap().random.state()
                })
                .collect();
            assert_eq!(rng, paused);
            h = restart(h, tcp);
            let after = save(&mut h);
            assert_eq!(before["next_creature"], after["next_creature"]);
            for (i, row) in after["creatures"].as_array().unwrap().iter().enumerate() {
                assert_eq!(
                    row["navigation"][if i == 0 { "fly" } else { "swim" }]["random"],
                    before["creatures"][i]["navigation"][if i == 0 { "fly" } else { "swim" }]["random"]
                );
            }
            assert!(h.runtime.core.creatures.iter().all(|c| {
                let n = c.navigation.as_ref().unwrap();
                let s = n.fly.as_ref().or(n.swim.as_ref()).unwrap();
                s.phase == crate::creature_roaming::Phase::Uninitialized && s.importance == 1.
            }));
            let initial: Vec<_> = h
                .runtime
                .core
                .creatures
                .iter()
                .map(|c| c.view.position)
                .collect();
            drive(&mut h, true, "resume", |h| {
                h.runtime.core.creatures.iter().enumerate().all(|(i, c)| {
                    (Vec3::from_array(c.view.position) - Vec3::from_array(initial[i])).length() > 1.
                })
            });
            assert!(h.runtime.core.creatures.iter().all(|c| c.view.health > 0.));
            save(&mut h);
            rows.push(json!({"survival":survival,"owner_tcp":tcp,"bird_airborne_and_fish_swimming":true,"two_replicas_exact":true,"pause_80_cycles_no_clock_or_roam_draws":true,"saved_random":rng,"actual_restart_retains_rng_ids_and_resets_only_transients":true,"both_resume_autonomously":true,"save_version":13,"post_runtime_injection":false}));
        }
    }
    std::fs::write(
        "validation/escape-roaming-runtime.json",
        serde_json::to_vec_pretty(&rows).unwrap(),
    )
    .unwrap();
}
