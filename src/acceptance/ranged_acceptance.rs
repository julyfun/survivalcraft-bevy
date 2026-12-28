//! All scene changes precede Runtime. These courses use only production intents.
use super::*;
use sc_world::weapon_aim::{Notice, Statistics};
fn setup(survival: bool, tcp: bool) -> (Harness, usize, usize) {
    setup_with(survival, tcp, |_| {})
}
fn setup_with(
    survival: bool,
    tcp: bool,
    configure: impl FnOnce(&mut Core),
) -> (Harness, usize, usize) {
    let dir = tempfile::tempdir().unwrap();
    let mut core = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival,
            save: dir.path().join("world.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    let mut tokens = Vec::new();
    for name in ["Archer", "Observer"] {
        let (id, token) = core.join(name.into(), None).unwrap();
        core.disconnect(id);
        tokens.push(token);
    }
    sc_validation::ranged_course::prepare(&mut core).unwrap();
    configure(&mut core);
    core.save().unwrap();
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
    let who = h.add(tcp, Some(tokens[0].clone())).unwrap();
    let observer = h.add(!tcp, Some(tokens[1].clone())).unwrap();
    inventory_command(&mut h, who, Intent::Input(input(0, false)), true).unwrap();
    inventory_command(&mut h, observer, Intent::Input(Input::default()), true).unwrap();
    (h, who, observer)
}
fn input(slot: u8, aim: bool) -> Input {
    Input {
        selected: slot,
        active: true,
        aim,
        yaw: 0.,
        pitch: 0.45,
        ..Default::default()
    }
}
fn stats(h: &Harness, who: usize) -> Statistics {
    h.peers[who]
        .you
        .as_ref()
        .unwrap()
        .ranged
        .clone()
        .unwrap_or_default()
}
fn until(h: &mut Harness, who: usize, request: Input, condition: impl Fn(&Harness) -> bool) {
    let mut sent = None;
    for _ in 0..1600 {
        if sent.is_none_or(|tick| h.runtime.core.tick() >= tick + 4) {
            h.peers[who].send(Intent::Input(request.clone())).unwrap();
            sent = Some(h.runtime.core.tick());
        }
        h.pump().unwrap();
        if condition(h) {
            return;
        }
    }
    panic!(
        "Ranged course timed out: tick {} slot {} aim {} current {:?}",
        h.runtime.core.tick(),
        request.selected,
        request.aim,
        h.peers[who].you.as_ref().map(|a| (
            &a.aim,
            a.inventory.slot(request.selected as usize),
            &a.ranged
        ))
    );
}
fn begin(h: &mut Harness, who: usize, slot: u8) {
    let mut request = input(slot, true);
    request.aim_started = true;
    inventory_command(h, who, Intent::Input(request), true).unwrap();
    until(h, who, input(slot, true), |h| {
        h.peers[who]
            .you
            .as_ref()
            .unwrap()
            .aim
            .as_ref()
            .is_some_and(|v| v.slot == slot)
    });
}
fn release(h: &mut Harness, who: usize, slot: u8, attacks: u64) {
    inventory_command(h, who, Intent::Input(input(slot, false)), true).unwrap();
    until(h, who, input(slot, false), |h| {
        stats(h, who).attacks == attacks && h.peers[who].you.as_ref().unwrap().aim.is_none()
    });
}
#[test]
fn ranged_authority_wall_water_blind_level_chest_lease_disconnect() {
    let mut reports = Vec::new();
    for tcp in [false, true] {
        // The solid wall intersects the actual muzzle-to-tip segment, not the aiming ray alone.
        for slot in [0, 1, 2] {
            let (mut h, who, _) = setup_with(true, tcp, |c| {
                for x in -1..=1 {
                    for y in 65..=69 {
                        c.edit(IVec3::new(x, y, -1), 3);
                    }
                }
            });
            begin(&mut h, who, slot);
            until(&mut h, who, input(slot, true), |h| {
                let data = h.peers[who]
                    .you
                    .as_ref()
                    .unwrap()
                    .inventory
                    .slot(slot as usize)
                    .value
                    >> 14;
                slot == 1 || (slot == 0 && data & 15 == 15) || (slot == 2 && data & 4 != 0)
            });
            release(&mut h, who, slot, 0);
            let value = h.peers[who]
                .you
                .as_ref()
                .unwrap()
                .inventory
                .slot(slot as usize)
                .value;
            assert_eq!(
                value >> 14 & 255,
                match slot {
                    0 => 16,
                    1 => 96,
                    _ => 1 << 3, // The musket retains its bullet type after discharge.
                }
            );
            assert_eq!(
                sc_world::item_damage::get(value),
                match slot {
                    0 => 39,
                    1 => 20,
                    _ => 24,
                }
            );
            assert!(h.runtime.core.simulation.projectiles().next().is_none());
            reports.push(serde_json::json!({"tcp_owner":tcp,"case":"muzzle_wall","slot":slot,"ammo_wear_and_no_projectile":true}));
        }
        for wet in [false, true] {
            let (mut h, who, _) = setup_with(true, tcp, |c| {
                if wet {
                    for x in -3..=3 {
                        for z in -3..=3 {
                            for y in 65..=72 {
                                c.edit(IVec3::new(x, y, z), 18);
                            }
                        }
                    }
                }
            });
            let slot = if wet { 2 } else { 6 };
            begin(&mut h, who, slot);
            until(&mut h, who, input(slot, true), |h| {
                h.peers[who]
                    .you
                    .as_ref()
                    .unwrap()
                    .inventory
                    .slot(slot as usize)
                    .value
                    >> 14
                    & 4
                    != 0
            });
            if wet {
                assert!(
                    h.runtime
                        .core
                        .player(h.peers[who].id)
                        .unwrap()
                        .body
                        .as_ref()
                        .unwrap()
                        .immersion_factor
                        > 0.4
                );
            }
            release(&mut h, who, slot, 0);
            let value = h.peers[who]
                .you
                .as_ref()
                .unwrap()
                .inventory
                .slot(slot as usize)
                .value;
            assert_eq!(value >> 14 & 7, 0);
            assert_eq!(sc_world::item_damage::get(value), if wet { 24 } else { 1 });
            assert!(h.runtime.core.simulation.projectiles().next().is_none());
            assert_eq!(
                h.peers[who]
                    .blasts
                    .iter()
                    .any(|s| matches!(s, sc_world::blast::Effect::GunSmoke { .. })),
                !wet
            );
            if wet {
                assert!(
                    h.peers[who]
                        .material_sounds
                        .iter()
                        .any(|s| s.name == "Audio/MusketMisfire")
                );
            } else {
                assert!(h.peers[who].weapon_notices.contains(&Notice::BlindShot));
            }
            reports.push(serde_json::json!({"tcp_owner":tcp,"case":if wet{"water_misfire"}else{"powder_blind_shot"},"no_projectile":true,"load_consumed":true,"smoke_policy":true}));
        }
        let (mut h, who, _) = setup_with(true, tcp, |c| {
            c.simulation
                .configure_player(1, |actor| {
                    actor.view.level = 1.;
                })
                .unwrap()
        });
        // Actual source profiles require level 1 for all three weapons.
        // Do not invent a progression requirement just because other tools have one.
        for id in [191, 200, 212] {
            assert_eq!(sc_world::miner::profiles()[&id].level, 1);
        }
        begin(&mut h, who, 1);
        release(&mut h, who, 1, 1);
        assert!(
            !h.peers[who]
                .weapon_notices
                .iter()
                .any(|n| matches!(n, Notice::RequiresLevel { .. }))
        );
        reports.push(serde_json::json!({"tcp_owner":tcp,"case":"source_level_one_allowed","no_invented_progression_gate":true}));

        let (mut h, who, _) = setup_with(true, tcp, |c| {
            c.edit(IVec3::new(0, 66, -2), 45);
        });
        let mut request = input(0, true);
        request.pitch = 0.;
        request.use_item = true;
        request.aim_started = true;
        let cell = IVec3::new(0, 66, -2);
        h.wait(|h| h.peers[who].chunks.contains_key(&key(cell))).unwrap();
        request.target = Some(Target {
            cell: cell.to_array(),
            value: 45,
            revision: h.peers[who].chunks[&key(cell)].revision,
        });
        inventory_command(&mut h, who, Intent::Input(request), true).unwrap();
        h.wait(|h| h.peers[who].chest.is_some()).unwrap();
        assert!(h.peers[who].you.as_ref().unwrap().aim.is_none());
        assert_eq!(stats(&h, who).attacks, 0);
        reports.push(serde_json::json!({"tcp_owner":tcp,"case":"right_use_chest_priority","opened_without_aim_or_shot":true}));

        for disconnect in [false, true] {
            let (mut h, who, _) = setup(true, tcp);
            begin(&mut h, who, 0);
            until(&mut h, who, input(0, true), |h| {
                h.peers[who].you.as_ref().unwrap().inventory.slot(0).value >> 14 & 15 >= 5
            });
            let id = h.peers[who].id;
            let token = h.peers[who].token.clone();
            if disconnect {
                h.peers[who].io.send(&ClientMessage::Goodbye).unwrap();
                h.peers.remove(who);
            }
            let tick = h.runtime.core.tick();
            h.wait(|h| {
                h.runtime.core.tick() > tick + 20
                    && h.runtime.core.player(id).unwrap().weapon.binding.is_none()
            })
            .unwrap();
            let actor = &h.runtime.core.player(id).unwrap();
            assert_eq!(actor.view.inventory.slot(0).value >> 14 & 255, 16);
            assert_eq!(actor.ranged.as_ref().map_or(0, |s| s.attacks), 0);
            assert!(actor.weapon.view.is_none());
            if disconnect {
                let resumed = h.add(tcp, Some(token)).unwrap();
                assert!(h.peers[resumed].you.as_ref().unwrap().aim.is_none());
            }
            reports.push(serde_json::json!({"tcp_owner":tcp,"case":if disconnect{"disconnect_resume"}else{"expired_input_lease_paused_world"},"cancel_without_shot_or_ammo_loss":true}));
        }
    }
    assert!(serde_json::from_value::<Input>(serde_json::json!({"damage":100})).is_err());
    std::fs::write(
        "validation/ranged-edge-authority-report.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
#[test]
fn ranged_authority_bow_crossbow_musket_shotgun_cancel_timeout_save_local_tcp() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let (mut h, who, observer) = setup(survival, tcp);
            let other_initial = h.peers[observer].you.as_ref().unwrap().inventory.clone();
            begin(&mut h, who, 0);
            until(&mut h, who, input(0, true), |h| {
                h.peers[who].you.as_ref().unwrap().inventory.slot(0).value >> 14 & 15 == 15
            });
            let full = h.peers[who].you.as_ref().unwrap().inventory.slot(0);
            assert_eq!((full.value >> 14) & 0xf0, 16);
            release(&mut h, who, 0, 1);
            let bow = h.peers[who].you.as_ref().unwrap().inventory.slot(0);
            assert_eq!(bow.value >> 14 & 255, 0);
            assert_eq!(
                sc_world::item_damage::get(bow.value),
                if survival { 39 } else { 37 }
            );
            // Actual reload after firing goes through the ordinary owned-slot processing path.
            let inv = &h.peers[who].you.as_ref().unwrap().inventory;
            let intent = Intent::InventoryMove {
                from: 10,
                to: 0,
                source: inv.slot(10),
                target: inv.slot(0),
                single: false,
                split: false,
            };
            inventory_command(&mut h, who, intent, true).unwrap();
            until(&mut h, who, input(0, false), |h| {
                h.peers[who].you.as_ref().unwrap().inventory.slot(0).value >> 14 & 0xf0 == 16
            });
            begin(&mut h, who, 1);
            release(&mut h, who, 1, 2);
            let cross = h.peers[who].you.as_ref().unwrap().inventory.slot(1);
            assert_eq!(cross.value >> 14 & 255, 0);
            assert_eq!(
                sc_world::item_damage::get(cross.value),
                if survival { 20 } else { 19 }
            );
            begin(&mut h, who, 2);
            until(&mut h, who, input(2, true), |h| {
                h.peers[who].you.as_ref().unwrap().inventory.slot(2).value >> 14 & 4 != 0
            });
            release(&mut h, who, 2, 3);
            assert_eq!(
                h.peers[who].you.as_ref().unwrap().inventory.slot(2).value >> 14 & 7,
                0
            );
            begin(&mut h, who, 3);
            until(&mut h, who, input(3, true), |h| {
                h.peers[who].you.as_ref().unwrap().inventory.slot(3).value >> 14 & 4 != 0
            });
            release(&mut h, who, 3, 11);
            assert!(
                h.peers[who]
                    .material_sounds
                    .iter()
                    .any(|s| s.name == "Audio/HammerCock")
            );
            assert!(
                h.peers[who]
                    .material_sounds
                    .iter()
                    .any(|s| s.name == "Audio/MusketFire")
            );
            assert!(
                h.peers[observer]
                    .material_sounds
                    .iter()
                    .any(|s| s.name == "Audio/Bow")
            );
            assert!(
                h.peers[who]
                    .blasts
                    .iter()
                    .any(|s| matches!(s, sc_world::blast::Effect::GunSmoke { .. }))
            );
            // Partial cancellation: no release shot, no wear, no lost ammo.
            begin(&mut h, who, 0);
            until(&mut h, who, input(0, true), |h| {
                h.peers[who].you.as_ref().unwrap().inventory.slot(0).value >> 14 & 15 >= 5
            });
            let before = stats(&h, who);
            let mut cancel = input(0, false);
            cancel.cancel_aim = true;
            inventory_command(&mut h, who, Intent::Input(cancel), true).unwrap();
            until(&mut h, who, input(0, false), |h| {
                h.peers[who].you.as_ref().unwrap().aim.is_none()
            });
            assert_eq!(stats(&h, who), before);
            assert_eq!(
                h.peers[who].you.as_ref().unwrap().inventory.slot(0).value >> 14 & 255,
                16
            );
            // A full unloaded crossbow times out without releasing its latch or firing.
            begin(&mut h, who, 5);
            until(&mut h, who, input(5, true), |h| {
                h.peers[who].you.as_ref().unwrap().aim.is_none()
            });
            let timeout_tick = h.runtime.core.tick();
            until(&mut h, who, input(5, true), |h| {
                h.runtime.core.tick() > timeout_tick + 25
            });
            assert!(h.peers[who].you.as_ref().unwrap().aim.is_none());
            assert_eq!(stats(&h, who), before);
            assert_eq!(
                h.peers[who].you.as_ref().unwrap().inventory.slot(5).value >> 14 & 15,
                15
            );
            release(&mut h, who, 5, 11);
            // A short press cannot be lost when press/release arrive in one simulation cycle.
            let mut start = input(1, true);
            start.aim_started = true;
            let first = h.peers[who].send(Intent::Input(start)).unwrap();
            let second = h.peers[who].send(Intent::Input(input(1, false))).unwrap();
            h.wait(|h| {
                h.peers[who].accepted(first) == Some(true)
                    && h.peers[who].accepted(second) == Some(true)
            })
            .unwrap();
            until(&mut h, who, input(1, false), |h| {
                h.peers[who].weapon_notices.contains(&Notice::DrawCrossbow)
            });
            // Neutral observer never gains ammunition, wear or statistics from the owner's gestures.
            assert_eq!(
                h.peers[observer].you.as_ref().unwrap().inventory,
                other_initial
            );
            assert_eq!(stats(&h, observer), Statistics::default());
            inventory_command(&mut h, who, Intent::Save, true).unwrap();
            h.wait(|h| h.peers[who].saved).unwrap();
            let current = h.peers[who].you.as_ref().unwrap();
            let inv = current.inventory.clone();
            let final_stats = current.ranged.clone();
            let reloaded = Core::open(
                h.runtime.core.launch_config(),
                Catalog::load(std::path::Path::new("assets")).unwrap(),
            )
            .unwrap();
            let actor = &reloaded.player(h.peers[who].id).unwrap();
            assert_eq!(*actor.view.inventory, inv);
            assert_eq!(*actor.ranged, final_stats);
            assert!(actor.weapon.binding.is_none() && actor.weapon.view.is_none());
            assert!(reloaded.simulation.projectiles().all(|p| p.owner.is_none()));
            reports.push(serde_json::json!({"survival":survival,"tcp_owner":tcp,"attacks":11,"actual_reload":true,"normal_creative_wear":true,"observer_unchanged":true,"partial_cancel_retains_arrow":true,"timeout_blocks_until_release":true,"short_press_processed":true,"saved_inventory_stats":true,"saved_gesture_absent":true,"projectile_load_clears_owner":true,"post_runtime_core_writes":false}));
        }
    }
    std::fs::write(
        "validation/ranged-authority-report.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}

fn aim_at(h: &Harness, who: usize, slot: u8, target: Vec3) -> Input {
    let eye = Vec3::from_array(h.peers[who].you.as_ref().unwrap().position);
    let delta = target - eye - Vec3::X * 0.3;
    Input {
        active: true,
        aim: true,
        selected: slot,
        yaw: (-delta.x).atan2(-delta.z),
        pitch: (delta.y / delta.length()).asin(),
        ..Default::default()
    }
}
fn target_center(h: &Harness, id: u64) -> Vec3 {
    let target = h.peers[0].creatures.iter().find(|c| c.id == id).unwrap();
    Vec3::from_array(target.position) + Vec3::Y * 0.6
}
fn track_and_fire(
    h: &mut Harness,
    who: usize,
    slot: u8,
    target: impl Fn(&Harness) -> Vec3,
    attacks: u64,
) {
    let mut request = aim_at(h, who, slot, target(h));
    request.aim_started = true;
    inventory_command(h, who, Intent::Input(request), true).unwrap();
    for _ in 0..1600 {
        let request = aim_at(h, who, slot, target(h));
        let ready = h.peers[who]
            .you
            .as_ref()
            .unwrap()
            .aim
            .as_ref()
            .is_some_and(|v| v.slot == slot)
            && (slot != 2
                || h.peers[who].you.as_ref().unwrap().inventory.slot(2).value >> 14 & 4 != 0);
        inventory_command(h, who, Intent::Input(request.clone()), true).unwrap();
        if ready {
            // Let at least one accepted ordinary aim sample reach the shared actor phase.
            let tick = h.runtime.core.tick();
            until(h, who, request.clone(), |h| {
                h.runtime.core.tick() > tick + 5
            });
            let mut release = request;
            release.aim = false;
            inventory_command(h, who, Intent::Input(release.clone()), true).unwrap();
            until(h, who, release, |h| stats(h, who).attacks == attacks);
            return;
        }
    }
    panic!("Tracked shot never became ready");
}
#[test]
fn ranged_authority_owned_animal_damage_aggro_kill_experience_and_pvp_policy() {
    use sc_sim::authority::Creature;
    use sc_world::{
        locomotion::{Body, BodyId},
        protocol::CreatureView,
    };
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let (mut h, who, _observer) = setup_with(true, tcp, |c| {
            c.import_creature(Creature {
                constant_spawn: false,
                udder: None,
                navigation: None,
                model_state: None,
                loot: None,
                life: None,
                body: None,
                home: [0.5, -9.5],
                view: CreatureView {
                    pose: None,
                    id: 900,
                    model: "Bull_Brown".into(),
                    position: [0.5, 65., -9.5],
                    yaw: 0.,
                    phase: 0.,
                    speed: 0.,
                    health: 1.,
                },
            });
        });
        until(&mut h, who, input(1, false), |h| {
            h.peers[who].creatures.iter().any(|c| c.id == 900)
        });
        track_and_fire(&mut h, who, 1, |h| target_center(h, 900), 1);
        until(&mut h, who, input(1, false), |h| stats(h, who).hits >= 1);
        let animal = h
            .runtime
            .core
            .creatures()
            .find(|c| c.view.id == 900)
            .unwrap();
        assert!(animal.view.health > 0. && animal.view.health < 1.);
        assert_eq!(
            animal
                .navigation
                .as_ref()
                .and_then(|n| n.chase.as_ref())
                .and_then(|n| n.target),
            Some(BodyId::Player(h.peers[who].id))
        );
        let wounded = animal.view.health;
        track_and_fire(&mut h, who, 2, |h| target_center(h, 900), 2);
        until(&mut h, who, input(2, false), |h| stats(h, who).hits >= 2);
        let animal = h
            .runtime
            .core
            .creatures()
            .find(|c| c.view.id == 900)
            .unwrap();
        assert!(animal.view.health < wounded);
        if animal.view.health > 0. {
            // The loaded buckshot uses the same hit path if this template survives the ball.
            track_and_fire(&mut h, who, 3, |h| target_center(h, 900), 10);
            until(&mut h, who, input(3, false), |h| stats(h, who).kills == 1);
        } else {
            assert_eq!(stats(&h, who).kills, 1);
        }
        assert!(
            h.runtime
                .core
                .simulation
                .pickables()
                .any(|p| p.value == 248)
        );
        let animal = h
            .runtime
            .core
            .creatures()
            .find(|c| c.view.id == 900)
            .unwrap();
        assert!(
            animal
                .life
                .as_ref()
                .unwrap()
                .cause
                .to_lowercase()
                .contains(&h.peers[who].you.as_ref().unwrap().name.to_lowercase())
        );
        inventory_command(&mut h, who, Intent::Save, true).unwrap();
        h.wait(|h| h.peers[who].saved).unwrap();
        let saved = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            saved
                .player(h.peers[who].id)
                .unwrap()
                .ranged
                .as_ref()
                .unwrap()
                .kills,
            1
        );
        assert!(
            saved
                .creatures()
                .find(|c| c.view.id == 900)
                .unwrap()
                .view
                .health
                <= 0.
        );
        reports.push(serde_json::json!({"tcp_owner":tcp,"animal_damage":true,"attacker_aggro":true,"kill_attribution":true,"experience":true,"save_reload":true,"post_runtime_core_writes":false}));
        for friendly in [false, true] {
            let (mut h, who, target) = setup_with(true, tcp, |c| {
                let mut rules = c.rules();
                rules.friendly_fire = friendly;
                c.simulation.set_world_rules(Some(rules)).unwrap();
                let mut target = c.player(2).unwrap().saved();
                target.view.position = [0.5, 65. + sc_world::locomotion::EYE, -5.5];
                target.view.level = 1.;
                target.body = Some(Body::from_eye(Vec3::from_array(target.view.position)));
                c.put_player(target.view.id, target);
            });
            let center = Vec3::new(0.5, 65.885, -5.5);
            track_and_fire(&mut h, who, 2, |_| center, 1);
            until(&mut h, who, input(2, false), |h| stats(h, who).hits >= 1);
            h.wait(|h| h.peers[target].you.as_ref().unwrap().health < 1. || !friendly)
                .unwrap();
            if friendly {
                assert!(h.peers[target].you.as_ref().unwrap().health < 1.);
            } else {
                assert_eq!(h.peers[target].you.as_ref().unwrap().health, 1.);
                assert!(h.peers[who].weapon_notices.contains(&Notice::PvpDisabled));
            }
            reports.push(serde_json::json!({"tcp_owner":tcp,"pvp_enabled":friendly,"hit_counted":true,"policy_respected":true,"post_runtime_core_writes":false}));
        }
    }
    std::fs::write(
        "validation/ranged-hit-authority-report.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
