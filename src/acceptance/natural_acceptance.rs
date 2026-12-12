//! Private initial scenes; after Runtime construction, only ordinary client intents change gameplay.
use super::*;
use serde_json::{Value, json};
fn setup(survival: bool, tcp: bool) -> (Harness, u64) {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Core::open(
        Config {
            natural_spawning: true,
            seed: 42,
            flat: true,
            survival,
            save: dir.path().join("natural.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    assert!(
        (c.simulation.creature_count() == 0),
        "Fresh worlds must not create synthetic resident animals"
    );
    c.simulation
        .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 0.5]);
    c.simulation.time_mut().calendar.mode = 1;
    c.simulation.time_mut().weather.enabled = false;
    let id = c
        .spawn_creature("Cow_Brown", Vec3::new(70.5, 65., 0.5), 0., 2.)
        .unwrap();
    c.configure_creature(id, |cow| {
        cow.view.health = 0.35;
        cow.udder = Some(sc_world::milking::State { last: 0. });
    });
    // Declared previously visited animal chunk, before ownership transfers to Runtime.
    // The original drops unvisited descriptors from saves; this case verifies the visited path.
    let mut population = sc_world::natural_population::State::new(42);
    population.chunks.insert(
        [4, 0],
        sc_world::natural_population::Chunk {
            spawned: true,
            visited: Some(0.),
            stored: Vec::new(),
        },
    );
    *c.simulation.population_state_mut() = Some(population);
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
    h.add(tcp, None).unwrap();
    h.add(!tcp, None).unwrap();
    (h, id)
}
fn drive(h: &mut Harness, request: Input, done: impl Fn(&Harness) -> bool) {
    for i in 0..2400 {
        if i % 4 == 0 {
            h.peers[0].send(Intent::Input(request.clone())).unwrap();
            h.peers[1].send(Intent::Input(Input::default())).unwrap();
        }
        h.pump().unwrap();
        if done(h) {
            return;
        }
    }
    std::fs::write("target/natural-runtime-timeout.json",serde_json::to_vec_pretty(&json!({"time":h.runtime.core.simulation.time().calendar.game_time,"creatures":h.runtime.core.simulation.saved_creatures(),"players":h.peers.iter().map(|p|&p.you).collect::<Vec<_>>(),"chunks":h.runtime.core.simulation.population_state().as_ref().map(super::super::natural_population::State::save)})).unwrap()).unwrap();
    panic!(
        "Natural runtime timeout at time {}",
        h.runtime.core.simulation.time().calendar.game_time
    )
}
fn save(h: &mut Harness) -> Value {
    for i in 0..2 {
        inventory_command(h, i, Intent::Input(Input::default()), true).unwrap();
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
fn natural_authority_spawn_ready_gate_descent_fade_storage_return_and_actual_restart_local_tcp() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let (mut h, old) = setup(survival, tcp);
            drive(&mut h, Input::default(), |h| {
                h.runtime.core.simulation.lighting().settled()
                    && h.runtime.core.simulation.terrain().light_dirty.is_empty()
            });
            assert_eq!(h.runtime.core.simulation.time().calendar.game_time, 0.);
            assert_eq!(
                h.runtime
                    .core
                    .simulation
                    .population_state()
                    .as_ref()
                    .unwrap()
                    .next,
                [1.; 4]
            );
            let active = Input {
                active: true,
                ..Default::default()
            };
            drive(&mut h, active.clone(), |h| {
                h.runtime
                    .core
                    .creatures()
                    .find(|c| c.view.id == old)
                    .is_some_and(|c| c.life.as_ref().is_some_and(|l| l.despawn_time.is_some()))
            });
            let fading = h
                .runtime
                .core
                .creatures()
                .find(|c| c.view.id == old)
                .unwrap();
            let stored_position = fading.body.as_ref().unwrap().position;
            let fade_start = fading.life.as_ref().unwrap().despawn_time.unwrap();
            assert!(
                h.runtime
                    .core
                    .simulation
                    .population_state()
                    .as_ref()
                    .unwrap()
                    .chunks
                    .values()
                    .any(|c| c.stored.iter().any(|d| d.template == "Cow_Brown"))
            );
            drive(&mut h, active.clone(), |h| {
                h.runtime.core.simulation.time().elapsed > 6.1
            });
            assert!(!h.runtime.core.creatures().any(|c| c.view.id == old));
            assert!(h.runtime.core.simulation.time().elapsed >= fade_start + 2.);
            let new_natural: Vec<_> = h.runtime.core.creatures().map(|c| c.view.id).collect();
            assert!(
                !new_natural.is_empty(),
                "Production population loop must create animals without scene injection"
            );
            let before = save(&mut h);
            assert_eq!(before["version"], sc_sim::authority::SAVE_VERSION);
            let data = before["natural"].clone();
            h = restart(h, tcp);
            let after = save(&mut h);
            assert_eq!(after["natural"], data);
            assert_eq!(before["next_creature"], after["next_creature"]);
            assert!(h.runtime.core.creatures().all(|c| c.view.id != old));
            let request = Input {
                active: true,
                axes: [1., 0., 0.],
                yaw: 0.,
                ..Default::default()
            };
            let minimum = h.runtime.core.simulation.next_creature().unwrap();
            drive(&mut h, request, |h| {
                h.runtime.core.creatures().any(|c| {
                    c.view.id >= minimum
                        && c.view.model == "Cow_Brown"
                        && (c.view.position[0] - stored_position[0]).abs() < 2.
                })
            });
            let recreated = h
                .runtime
                .core
                .creatures()
                .find(|c| {
                    c.view.id >= minimum
                        && c.view.model == "Cow_Brown"
                        && (c.view.position[0] - stored_position[0]).abs() < 2.
                })
                .unwrap();
            assert!(recreated.view.health > 0.99);
            assert!(recreated.udder.as_ref().is_none_or(|s| s.last < 0.));
            assert!(!recreated.constant_spawn);
            let new_id = recreated.view.id;
            drive(&mut h, active, |h| {
                h.peers
                    .iter()
                    .all(|p| p.creatures.iter().any(|c| c.id == new_id))
            });
            let final_save = save(&mut h);
            assert!(
                final_save["creatures"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|c| c["view"]["id"] == new_id)
            );
            reports.push(json!({"survival":survival,"owner_tcp":tcp,"synthetic_residents_removed":true,"declared_previously_visited_animal_chunk_before_runtime":true,"paused_lighting_warmup_without_game_clock_or_population":true,"naturally_created_before_restart":new_natural.len(),"old_id":old,"recreated_id":new_id,"stored_natural_snapshot_exact_across_restart":true,"new_health_and_udder_state":true,"both_clients_receive_same_new_id":true,"post_runtime_writes":"ordinary Input and Save intents only"}));
        }
    }
    std::fs::write(
        "validation/escape-natural-runtime.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
