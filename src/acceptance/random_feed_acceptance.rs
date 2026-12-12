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
            save: dir.path().join("random-feed.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    sc_validation::random_feed_course::prepare(&mut c).unwrap();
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

fn active() -> Intent {
    Intent::Input(Input {
        active: true,
        yaw: std::f32::consts::PI,
        ..Default::default()
    })
}
fn feed(h: &Harness) -> &sc_world::random_feed::State {
    h.runtime
        .core
        .creatures()
        .next()
        .unwrap()
        .navigation
        .as_ref()
        .unwrap()
        .random_feed
        .as_ref()
        .unwrap()
}
fn drive(h: &mut Harness, who: usize, label: &str, condition: impl Fn(&Harness) -> bool) {
    for _ in 0..3000 {
        // Idle clients still send ordinary input heartbeats; heavy parallel tests
        // must not turn an observer into a silent, timed-out TCP connection.
        for index in 0..h.peers.len() {
            if index != who {
                h.peers[index]
                    .send(Intent::Input(Input::default()))
                    .unwrap();
            }
        }
        inventory_command(h, who, active(), true).unwrap();
        if condition(h) {
            return;
        }
    }
    panic!(
        "random feed timeout {label}: {:?} {:?}",
        feed(h),
        h.runtime.core.creatures().next().unwrap().view
    );
}
#[test]
fn random_feed_authority_ostrich_pecks_walks_saves_and_reacquires_after_actual_restart_modes_transports()
 {
    let mut cases = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let (mut h, who, other) = setup(survival, tcp, |_| {});
            let initial = h.peers[who].creatures[0].position;
            let inventory = h.peers[who].you.as_ref().unwrap().inventory.clone();
            drive(&mut h, who, "normal ground pecking", |h| {
                feed(h).feed
                    && h.runtime
                        .core
                        .creatures()
                        .next()
                        .unwrap()
                        .model_state
                        .as_ref()
                        .is_some_and(|m| m.feed > 0.8)
            });
            let pecking = h.peers[who].creatures[0].clone();
            assert!(
                h.runtime
                    .core
                    .simulation
                    .pickables()
                    .all(|p| p.value == sc_world::eggs::laid_value(35))
            );
            let mut existing = h.peers[who].you.as_ref().unwrap().inventory.clone();
            for slot in &mut existing.slots {
                if slot.value == sc_world::eggs::laid_value(35) {
                    *slot = Default::default();
                }
            }
            assert_eq!(existing, inventory);
            let saved = save(&mut h);
            let state = saved["creatures"][0]["navigation"]["random_feed"].clone();
            assert_eq!(state.as_object().unwrap().len(), 1);
            assert_eq!(saved["version"], sc_sim::authority::SAVE_VERSION);
            assert!(h.peers[other].creatures[0].pose.is_some());
            h = restart(h, tcp);
            assert_eq!(feed(&h).phase, None);
            assert!(feed(&h).pending.is_empty());
            assert_eq!(serde_json::to_value(feed(&h)).unwrap(), state);
            drive(&mut h, who, "reload pecking", |h| feed(h).feed);
            drive(&mut h, who, "normal movement", |h| {
                Vec3::from_array(h.peers[who].creatures[0].position)
                    .distance(Vec3::from_array(initial))
                    > 1.
            });
            let _ = save(&mut h);
            let mut existing = h.peers[who].you.as_ref().unwrap().inventory.clone();
            for slot in &mut existing.slots {
                if slot.value == sc_world::eggs::laid_value(35) {
                    *slot = Default::default();
                }
            }
            assert_eq!(existing, inventory);
            cases.push(json!({"survival":survival,"tcp":tcp,"pecking":pecking,"initial":initial,"final":h.peers[who].creatures[0].position,"actual_runtime_restart":true,"random_preserved":true,"transient_reset":true,"existing_food_and_inventory_unchanged":true,"natural_laid_eggs_independent":true,"replicas_have_pose":true,"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/eggs-random-feed-regression.json",
        serde_json::to_vec_pretty(&cases).unwrap(),
    )
    .unwrap();
    std::fs::write(
        "validation/random-feed-authority-pecking.json",
        serde_json::to_vec_pretty(&cases).unwrap(),
    )
    .unwrap();
}
#[test]
fn random_feed_authority_cassowary_real_kick_damage_death_and_expired_target_callback() {
    let mut cases = Vec::new();
    for tcp in [false, true] {
        let (mut h, who, other) = setup(true, tcp, |c| {
            let resident_id = c.creatures().next().unwrap().view.id;
            c.configure_creature(resident_id, |creature| {
                creature.view.model = "Cassowary".into();
            });
            let owner = c.local_owner.unwrap();
            let mut a = c.player(owner).unwrap().saved();
            a.view.position = [0.5, 65. + sc_world::locomotion::EYE, 0.1];
            a.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
                a.view.position,
            )));
            a.view.health = 0.01;
            c.put_player(a.view.id, a);
        });
        inventory_command(&mut h, other, active(), true).unwrap();
        let id = h.peers[who].id;
        drive(&mut h, who, "actual kick death", |h| {
            h.runtime.core.player(id).unwrap().view.health <= 0.
        });
        drive(&mut h, who, "chase queues corpse callback", |h| {
            !feed(h).pending.is_empty()
        });
        let due = feed(&h).pending[0];
        drive(&mut h, who, "target clears before callback", |h| {
            h.runtime
                .core
                .creatures()
                .next()
                .unwrap()
                .navigation
                .as_ref()
                .unwrap()
                .chase
                .as_ref()
                .unwrap()
                .target
                .is_none()
        });
        assert!(h.runtime.core.simulation.time().calendar.game_time < due);
        drive(&mut h, who, "scheduler executes", |h| {
            h.runtime.core.simulation.time().calendar.game_time >= due && feed(h).pending.is_empty()
        });
        assert_eq!(feed(&h).position, None);
        assert!(
            h.runtime
                .core
                .creatures()
                .next()
                .unwrap()
                .model_state
                .is_some()
        );
        cases.push(json!({"tcp":tcp,"player_killed_by_normal_kick":true,"actual_delayed_callback":true,"cleared_target_no_feed_goal":true,"post_runtime_state_injection":false}));
    }
    std::fs::write(
        "validation/random-feed-authority-kick.json",
        serde_json::to_vec_pretty(&cases).unwrap(),
    )
    .unwrap();
}
