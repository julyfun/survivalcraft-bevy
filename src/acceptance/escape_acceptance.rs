//! Mixed production transports. Only ordinary Input/Save after Runtime construction.
use super::*;
use sc_world::creatures::escape;
use serde_json::{Value, json};
fn setup(survival: bool, tcp: bool) -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival,
            save: dir.path().join("escape.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    sc_validation::roaming_course::prepare_escape(&mut c).unwrap();
    if !survival {
        // A low-power held item reaches the fish without killing it.
        let observer = c.players().nth(1).unwrap().view.id;
        c.simulation
            .configure_player(observer, |p| {
                assert!(p.view.inventory.add_slot(0, 3, 1));
            })
            .unwrap();
    }
    let tokens: Vec<_> = c.players().map(|p| p.token.clone()).collect();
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
fn drive(h: &mut Harness, active: bool, label: &str, done: impl Fn(&Harness) -> bool) {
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
    std::fs::write("target/escape-runtime-timeout.json",serde_json::to_vec_pretty(&json!({"label":label,"time":h.runtime.core.simulation.time().calendar.game_time,"creatures":h.runtime.core.simulation.saved_creatures(),"views":h.peers.iter().map(|p|&p.creatures).collect::<Vec<_>>()})).unwrap()).unwrap();
    panic!("roaming runtime timeout {label}");
}
fn save(h: &mut Harness) -> Value {
    for p in 0..2 {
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
    h
}
#[test]
fn escape_authority_bird_alarm_chain_actual_melee_fish_flee_pause_save13_and_restart() {
    let mut rows = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let mut h = setup(survival, tcp);
            drive(&mut h, false, "warm", |h| {
                h.runtime.core.simulation.lighting().settled()
                    && h.runtime.core.simulation.terrain().light_dirty.is_empty()
            });
            assert_eq!(h.runtime.core.simulation.time().elapsed, 0.);
            let initial: Vec<_> = h
                .runtime
                .core
                .creatures()
                .map(|c| c.view.position)
                .collect();
            let mut second_bird_safe_before_noise = false;
            let mut both_running = false;
            for i in 0..240 {
                if i % 4 == 0 {
                    h.peers[0]
                        .send(Intent::Input(Input {
                            active: true,
                            ..Default::default()
                        }))
                        .unwrap();
                    h.peers[1].send(Intent::Input(Input::default())).unwrap();
                }
                h.pump().unwrap();
                let phases: Vec<_> = h
                    .runtime
                    .core
                    .creatures()
                    .take(2)
                    .map(|c| {
                        c.navigation
                            .as_ref()
                            .and_then(|n| n.fly_escape.as_ref())
                            .map(|s| s.phase)
                    })
                    .collect();
                if phases
                    == [
                        Some(escape::FlyPhase::Danger),
                        Some(escape::FlyPhase::Looking),
                    ]
                {
                    second_bird_safe_before_noise = true;
                }
                if phases
                    .iter()
                    .all(|s| *s == Some(escape::FlyPhase::Running))
                {
                    both_running = true;
                    break;
                }
            }
            assert!(
                second_bird_safe_before_noise,
                "Back-facing bird must remain calm before wing noise"
            );
            assert!(both_running);
            assert!(
                h.peers
                    .iter()
                    .all(|p| p.material_sounds.iter().any(|s| s.name.contains("Wings")))
            );
            let mut damaged = false;
            for tick in 0..240 {
                let target = h.peers[1]
                    .creatures
                    .iter()
                    .find(|c| c.model == "Bass_Freshwater")
                    .unwrap();
                let eye = Vec3::from_array(h.peers[1].you.as_ref().unwrap().position);
                let delta = Vec3::from_array(target.position) + Vec3::Y * 0.25 - eye;
                if tick % 3 == 0 {
                    h.peers[1]
                        .send(Intent::Input(Input {
                            active: true,
                            dig: survival,
                            fire_weapon: !survival,
                            yaw: (-delta.x).atan2(-delta.z),
                            pitch: (delta.y / delta.length()).asin(),
                            ..Default::default()
                        }))
                        .unwrap();
                    h.peers[0]
                        .send(Intent::Input(Input {
                            active: true,
                            ..Default::default()
                        }))
                        .unwrap();
                }
                h.pump().unwrap();
                if h.runtime.core.creatures().nth(2).unwrap().view.health < 1. {
                    damaged = true;
                    break;
                }
            }
            assert!(damaged, "Normal melee must injure the fish");
            h.peers[1].send(Intent::Input(Input::default())).unwrap();
            drive(&mut h, true, "fish escaping", |h| {
                h.runtime
                    .core
                    .creatures()
                    .nth(2)
                    .unwrap()
                    .navigation
                    .as_ref()
                    .and_then(|n| n.swim_escape.as_ref())
                    .is_some_and(|s| s.phase == escape::SwimPhase::Swimming)
                    && (Vec3::from_array(h.runtime.core.creatures().nth(2).unwrap().view.position)
                        - Vec3::from_array(initial[2]))
                    .length()
                        > 2.
            });
            assert!(h.runtime.core.creatures().all(|c| c.view.health > 0.));
            let before = save(&mut h);
            assert_eq!(before["version"], sc_sim::authority::SAVE_VERSION);
            for p in &h.peers {
                for c in h.runtime.core.creatures() {
                    assert!(p.replicated(&c.view));
                }
            }
            for (i, c) in before["creatures"].as_array().unwrap().iter().enumerate() {
                let tag = if i < 2 { "fly_escape" } else { "swim_escape" };
                assert_eq!(
                    c["navigation"][tag]
                        .as_object()
                        .unwrap()
                        .keys()
                        .collect::<Vec<_>>(),
                    vec!["random"]
                );
            }
            let elapsed = h.runtime.core.simulation.time().elapsed;
            let random: Vec<_> = h
                .runtime
                .core
                .creatures()
                .enumerate()
                .map(|(i, c)| {
                    let n = c.navigation.as_ref().unwrap();
                    if i < 2 {
                        n.fly_escape.as_ref().unwrap().random.state()
                    } else {
                        n.swim_escape.as_ref().unwrap().random.state()
                    }
                })
                .collect();
            for _ in 0..80 {
                h.pump().unwrap();
            }
            assert_eq!(h.runtime.core.simulation.time().elapsed, elapsed);
            let paused: Vec<_> = h
                .runtime
                .core
                .creatures()
                .enumerate()
                .map(|(i, c)| {
                    let n = c.navigation.as_ref().unwrap();
                    if i < 2 {
                        n.fly_escape.as_ref().unwrap().random.state()
                    } else {
                        n.swim_escape.as_ref().unwrap().random.state()
                    }
                })
                .collect();
            assert_eq!(random, paused);
            h = restart(h, tcp);
            let after = save(&mut h);
            assert_eq!(before["next_creature"], after["next_creature"]);
            assert_eq!(before["elapsed"], after["elapsed"]);
            for (i, c) in after["creatures"].as_array().unwrap().iter().enumerate() {
                let tag = if i < 2 { "fly_escape" } else { "swim_escape" };
                assert_eq!(before["creatures"][i]["view"]["id"], c["view"]["id"]);
                assert_eq!(
                    before["creatures"][i]["body"]["position"],
                    c["body"]["position"]
                );
                assert_eq!(
                    before["creatures"][i]["navigation"][tag],
                    c["navigation"][tag]
                );
                let n = h
                    .runtime
                    .core
                    .creatures()
                    .nth(i)
                    .unwrap()
                    .navigation
                    .as_ref()
                    .unwrap();
                if i < 2 {
                    assert_eq!(
                        n.fly_escape.as_ref().unwrap().phase,
                        escape::FlyPhase::Looking
                    );
                } else {
                    assert!(n.swim_escape.as_ref().unwrap().attacker.is_none());
                    assert_eq!(
                        n.swim_escape.as_ref().unwrap().phase,
                        escape::SwimPhase::Inactive
                    );
                }
            }
            let positions: Vec<_> = h
                .runtime
                .core
                .creatures()
                .map(|c| c.view.position)
                .collect();
            drive(&mut h, true, "resume", |h| {
                h.runtime.core.creatures().enumerate().all(|(i, c)| {
                    (Vec3::from_array(c.view.position) - Vec3::from_array(positions[i])).length()
                        > 1.
                })
            });
            save(&mut h);
            rows.push(json!({"survival":survival,"owner_tcp":tcp,"bird_proximity_and_wing_alarm_chain":true,"back_facing_bird_initially_calm_then_noise_only_alarm":true,"normal_melee_injures_and_fish_flees":true,"both_replicas_exact":true,"pause_80_cycles_retains_rng_and_clock":true,"actual_restart_retains_rng_ids_positions_and_resets_transients":true,"all_resume_moving":true,"save_version":sc_sim::authority::SAVE_VERSION,"post_runtime_injection":false}));
        }
    }
    std::fs::write(
        "validation/escape-authority-runtime.json",
        serde_json::to_vec_pretty(&rows).unwrap(),
    )
    .unwrap();
}
