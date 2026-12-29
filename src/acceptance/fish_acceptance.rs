//! Actual shared Runtime, local/TCP peers and restart; no post-transfer state writes.
use super::*;
use sc_world::creatures::model::{Rig, View};
use serde_json::{Value, json};

pub(super) fn setup(survival: bool, tcp: bool, template: &str, weak: bool) -> Harness {
    setup_scene(survival, tcp, template, weak, false)
}
fn setup_scene(survival: bool, tcp: bool, template: &str, weak: bool, frozen: bool) -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let mut core = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival,
            save: dir.path().join("fish.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    sc_validation::roaming_course::prepare(&mut core).unwrap();
    core.simulation.clear_creatures();
    core.simulation
        .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, -20.5]);
    if frozen {
        let mut spawn = core.simulation.spawn_point();
        spawn[2] = -19.5;
        core.simulation.set_spawn_point(spawn);
        for x in -1..=1 {
            for y in 64..=67 {
                for z in -24..=-22 {
                    core.edit(IVec3::new(x, y, z), 62);
                }
            }
        }
    }
    let course_spawn = core.simulation.spawn_point();
    for (i, player_id) in core
        .simulation
        .player_ids()
        .collect::<Vec<_>>()
        .into_iter()
        .enumerate()
    {
        core.simulation
            .configure_player(player_id, |actor| {
                actor.view.position = if i == 0 {
                    course_spawn
                } else {
                    [5.5, 65. + sc_world::locomotion::EYE, 30.5]
                };
                actor.body = None;
                actor.view.inventory.slots[0] = Default::default();
                assert!(actor.view.inventory.add_slot(0, 114, 1));
                actor.view.selected = 0;
            })
            .unwrap();
    }
    core.spawn_creature(
        template,
        Vec3::new(0.5, 65., -22.5),
        std::f32::consts::PI,
        0.,
    )
    .unwrap();
    if weak {
        let resident_id = core.creatures().next().unwrap().view.id;
        core.configure_creature(resident_id, |creature| {
            creature.view.health = 0.02;
        });
    }
    core.save().unwrap();
    let tokens: Vec<_> = core.players().map(|p| p.token.clone()).collect();
    let runtime = Runtime::new(
        core,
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
    for p in 0..2 {
        inventory_command(&mut h, p, Intent::Input(Input::default()), true).unwrap();
    }
    h.wait(|h| h.peers.iter().all(|p| p.creatures.len() == 1))
        .unwrap();
    h
}
#[test]
fn fish_model_authority_ice_freezes_bones_format14_restart_and_normal_mining_frees_fish() {
    for tcp in [false, true] {
        let mut h = setup_scene(false, tcp, "Bass_Freshwater", false, true);
        for _ in 0..6 {
            input(&mut h, true, false);
            h.pump().unwrap();
        }
        assert!(
            h.runtime
                .core
                .creatures()
                .next()
                .unwrap()
                .body
                .as_ref()
                .unwrap()
                .embedded_in_ice()
        );
        let initial = pose(&h).clone();
        for _ in 0..8 {
            input(&mut h, true, false);
            h.pump().unwrap();
        }
        assert!(pose(&h).phase > initial.phase);
        assert_eq!(
            pose(&h).rig,
            initial.rig,
            "Frozen bones changed while model clock advanced"
        );
        let before = save(&mut h);
        assert_eq!(before["version"], sc_sim::authority::SAVE_VERSION);
        let position = h.runtime.core.creatures().next().unwrap().view.position;
        h = restart(h, tcp);
        assert!(
            h.runtime
                .core
                .creatures()
                .next()
                .unwrap()
                .body
                .as_ref()
                .unwrap()
                .embedded_in_ice()
        );
        input(&mut h, true, false);
        h.pump().unwrap();
        assert_eq!(
            h.runtime.core.creatures().next().unwrap().view.position,
            position,
            "Reload lost ice embedding"
        );
        for cell in [
            IVec3::new(0, 66, -22),
            IVec3::new(0, 65, -22),
            IVec3::new(0, 65, -23),
        ] {
            for _ in 0..300 {
                if h.runtime.core.simulation.terrain().value(cell) == 0 {
                    break;
                }
                let eye = Vec3::from_array(h.peers[0].you.as_ref().unwrap().position);
                let delta = cell.as_vec3() + Vec3::splat(0.5) - eye;
                let target = h.target(cell);
                h.peers[0]
                    .send(Intent::Input(Input {
                        active: true,
                        dig: true,
                        target: Some(target),
                        yaw: (-delta.x).atan2(-delta.z),
                        pitch: (delta.y / delta.length()).asin(),
                        ..Default::default()
                    }))
                    .unwrap();
                h.peers[1].send(Intent::Input(Input::default())).unwrap();
                h.pump().unwrap();
            }
            assert_ne!(
                h.runtime.core.simulation.terrain().value(cell) & 1023,
                62,
                "Ordinary mining failed to remove {cell}"
            );
        }
        for _ in 0..4 {
            input(&mut h, true, false);
            h.pump().unwrap();
        }
        assert_eq!(
            h.runtime
                .core
                .creatures()
                .next()
                .unwrap()
                .body
                .as_ref()
                .unwrap()
                .ice_counter,
            0
        );
        assert!(matches!(&pose(&h).rig,Some(Rig::Fish(p)) if p.tails!=[[0.;2];2]));
        let after = save(&mut h);
        assert!(after["version"] == sc_sim::authority::SAVE_VERSION);
    }
}
pub(super) fn input(h: &mut Harness, active: bool, fire_weapon: bool) {
    let me = h.peers[0].you.as_ref().unwrap();
    let fish = &h.runtime.core.creatures().next().unwrap().view;
    let delta = Vec3::from_array(fish.position) + Vec3::Y * 0.15 - Vec3::from_array(me.position);
    h.peers[0]
        .send(Intent::Input(Input {
            active,
            fire_weapon,
            yaw: (-delta.x).atan2(-delta.z),
            pitch: (delta.y / delta.length()).asin(),
            ..Default::default()
        }))
        .unwrap();
    h.peers[1].send(Intent::Input(Input::default())).unwrap();
}
fn pose(h: &Harness) -> &View {
    h.runtime
        .core
        .creatures()
        .next()
        .unwrap()
        .view
        .pose
        .as_ref()
        .unwrap()
}
pub(super) fn save(h: &mut Harness) -> Value {
    for p in 0..2 {
        inventory_command(h, p, Intent::Input(Input::default()), true).unwrap();
    }
    h.peers[0].saved = false;
    inventory_command(h, 0, Intent::Save, true).unwrap();
    h.wait(|h| {
        let fish = h.runtime.core.creatures().next().unwrap();
        h.peers[0].saved && h.peers.iter().all(|p| p.replicated(&fish.view))
    })
    .unwrap();
    serde_json::from_slice(&std::fs::read(&h.runtime.core.storage.save).unwrap()).unwrap()
}
pub(super) fn restart(h: Harness, tcp: bool) -> Harness {
    let config = h.runtime.core.launch_config();
    let catalog = h.runtime.core.simulation.catalog().clone();
    let tokens: Vec<_> = h.peers.iter().map(|p| p.token.clone()).collect();
    let Harness {
        runtime,
        peers,
        _dir,
    } = h;
    drop(peers);
    drop(runtime);
    let core = Core::open(config, catalog).unwrap();
    assert!(
        core.creatures()
            .next()
            .unwrap()
            .model_state
            .as_ref()
            .unwrap()
            .fish
            .is_none()
    );
    let runtime = Runtime::new(
        core,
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
    h.wait(|h| h.peers.iter().all(|p| p.creatures.len() == 1))
        .unwrap();
    h
}
#[test]
fn fish_model_authority_real_bite_two_transports_pause_save_and_restart() {
    let mut cases = Vec::new();
    for tcp in [false, true] {
        let mut h = setup(true, tcp, "Shark_Bull", false);
        let owner = h.peers[0].id;
        let mut bitten = false;
        for _ in 0..1200 {
            input(&mut h, true, false);
            let before = h.runtime.core.player(owner).unwrap().view.health;
            let hit = h
                .runtime
                .core
                .creatures()
                .next()
                .unwrap()
                .model_state
                .as_ref()
                .is_some_and(|s| s.hit);
            h.pump().unwrap();
            if h.runtime.core.player(owner).unwrap().view.health < before {
                assert!(
                    hit,
                    "Shark damage must consume the previous actual FishModel hit moment"
                );
                bitten = true;
                break;
            }
        }
        assert!(
            bitten,
            "Natural shark chase did not bite: {:?}",
            h.runtime.core.creatures().next().unwrap().view
        );
        assert!(matches!(pose(&h).rig, Some(Rig::Fish(_))));
        let before = save(&mut h);
        let phase = pose(&h).phase;
        for _ in 0..40 {
            h.pump().unwrap();
        }
        assert_eq!(pose(&h).phase, phase, "Paused fish animation advanced");
        assert!(before["creatures"][0]["model_state"].get("fish").is_none());
        let health = h.runtime.core.player(owner).unwrap().view.health;
        h = restart(h, tcp);
        assert_eq!(h.runtime.core.player(owner).unwrap().view.health, health);
        for _ in 0..3 {
            input(&mut h, true, false);
            h.pump().unwrap();
        }
        assert!(matches!(pose(&h).rig, Some(Rig::Fish(_))));
        save(&mut h);
        cases.push(json!({"owner_tcp":tcp,"real_shark_bite":true,"two_replicas_exact":true,"pause_freezes_pose":true,"actual_restart_resets_only_model_transients":true}));
    }
    std::fs::write(
        "target/fish-model-runtime-bite.json",
        serde_json::to_vec_pretty(&cases).unwrap(),
    )
    .unwrap();
}
#[test]
fn fish_model_authority_creative_ignores_player_without_phantom_hits() {
    for tcp in [false, true] {
        let mut h = setup(false, tcp, "Shark_Bull", false);
        for _ in 0..120 {
            input(&mut h, true, false);
            h.pump().unwrap();
            assert_eq!(
                h.runtime.core.player(h.peers[0].id).unwrap().view.health,
                1.
            );
            assert!(
                !h.runtime
                    .core
                    .creatures()
                    .next()
                    .unwrap()
                    .model_state
                    .as_ref()
                    .is_some_and(|s| s.hit)
            );
        }
        assert!(pose(&h).phase > 0.);
        save(&mut h);
    }
}
#[test]
fn fish_model_authority_normal_player_attack_death_roll_loot_and_restart() {
    for tcp in [false, true] {
        let mut h = setup(false, tcp, "Bass_Freshwater", true);
        for _ in 0..1200 {
            input(&mut h, true, true);
            h.pump().unwrap();
            if h.runtime.core.creatures().next().unwrap().view.health == 0. {
                break;
            }
        }
        assert_eq!(
            h.runtime.core.creatures().next().unwrap().view.health,
            0.,
            "Ordinary melee did not hit the fish"
        );
        for _ in 0..12 {
            input(&mut h, true, false);
            h.pump().unwrap();
        }
        let Some(Rig::Fish(rig)) = &pose(&h).rig else {
            panic!("Fish rig missing")
        };
        assert_eq!(rig.roll, std::f32::consts::PI);
        assert_eq!(rig.tails, [[0.; 2]; 2]);
        assert_eq!(rig.jaw, 0.);
        assert!(
            h.runtime
                .core
                .creatures()
                .next()
                .unwrap()
                .life
                .as_ref()
                .unwrap()
                .death_time
                .is_some()
        );
        assert!(h.runtime.core.creatures().next().unwrap().loot.is_some());
        let before = save(&mut h);
        h = restart(h, tcp);
        let after = save(&mut h);
        assert_eq!(
            before["creatures"][0]["life"],
            after["creatures"][0]["life"]
        );
        assert_eq!(
            before["creatures"][0]["loot"],
            after["creatures"][0]["loot"]
        );
        for _ in 0..12 {
            input(&mut h, true, false);
            h.pump().unwrap();
        }
        assert!(matches!(&pose(&h).rig,Some(Rig::Fish(p)) if p.roll==std::f32::consts::PI));
        save(&mut h);
    }
}
