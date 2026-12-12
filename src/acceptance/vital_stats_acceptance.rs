//! Production local queues and TCP; all scene writes precede Runtime creation.
use super::*;
fn scene(mode: sc_world::world_rules::Mode, tcp: bool) -> (Harness, usize, usize) {
    sleep_scene(mode, tcp, sc_validation::sleep_course::Kind::Manual)
}

fn sleep_scene(
    mode: sc_world::world_rules::Mode,
    owner_tcp: bool,
    kind: sc_validation::sleep_course::Kind,
) -> (Harness, usize, usize) {
    let dir = tempfile::tempdir().unwrap();
    let mut c = core(dir.path(), mode != sc_world::world_rules::Mode::Creative).unwrap();
    c.simulation
        .set_catalog(Catalog::load(std::path::Path::new("assets")).unwrap());
    c.apply_initial_rules(sc_world::world_rules::Rules {
        mode,
        ..Default::default()
    })
    .unwrap();
    sc_validation::sleep_course::prepare(&mut c, kind).unwrap();
    let id = c.local_owner.unwrap();
    let token = c.player(id).unwrap().token.clone();
    let companion = if matches!(kind, sc_validation::sleep_course::Kind::Multiplayer) {
        let other = c
            .simulation
            .player_ids()
            .find(|&other| other != id)
            .unwrap();
        Some(c.player(other).unwrap().token.clone())
    } else {
        None
    };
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
    let owner = h.add(owner_tcp, Some(token)).unwrap();
    let other = h.add(companion.is_none() || !owner_tcp, companion).unwrap();
    for who in [owner, other] {
        inventory_command(&mut h, who, Intent::Input(Input::default()), true).unwrap();
    }
    (h, owner, other)
}

#[test]
fn mixed_transport_sleep_accelerates_only_with_both_players_asleep_and_pauses_after_wake() {
    let tick = |h: &mut Harness, peers: [usize; 2], active| {
        let sequences = peers.map(|peer| {
            h.peers[peer]
                .send(Intent::Input(Input {
                    active,
                    ..Default::default()
                }))
                .unwrap()
        });
        h.pump().unwrap();
        for (peer, sequence) in peers.into_iter().zip(sequences) {
            assert_eq!(h.peers[peer].accepted(sequence), Some(true));
        }
    };
    let fully_asleep = |h: &Harness, peer: usize| {
        h.peers[peer]
            .you
            .as_ref()
            .and_then(|view| view.sleep.as_ref())
            .is_some_and(|sleep| sleep.sleeping && sleep.factor == 1.)
    };
    let elapsed = |h: &Harness| h.runtime.core.simulation.time().elapsed;

    for owner_tcp in [false, true] {
        let (mut h, owner, other) = sleep_scene(
            sc_world::world_rules::Mode::Survival,
            owner_tcp,
            sc_validation::sleep_course::Kind::Multiplayer,
        );
        let peers = [owner, other];
        tick(&mut h, peers, true);
        inventory_command(&mut h, owner, Intent::Sleep, true).unwrap();
        let start = elapsed(&h);
        for _ in 0..120 {
            tick(&mut h, peers, true);
        }
        assert!(fully_asleep(&h, owner));
        assert!(!fully_asleep(&h, other));
        assert!((elapsed(&h) - start - 4.).abs() < 0.00002);

        inventory_command(&mut h, other, Intent::Sleep, true).unwrap();
        for _ in 0..120 {
            tick(&mut h, peers, true);
            if peers.into_iter().all(|peer| fully_asleep(&h, peer)) {
                break;
            }
        }
        assert!(peers.into_iter().all(|peer| fully_asleep(&h, peer)));
        let start = elapsed(&h);
        let before_tick = h.runtime.core.tick();
        tick(&mut h, peers, true);
        assert_eq!(h.runtime.core.tick(), before_tick + 1);
        // The first accelerated tick starts with the previous frame's delta.
        assert!((elapsed(&h) - start - (f64::from(DT) + 39. * f64::from(0.05f32))).abs() < 0.00002);
        let start = elapsed(&h);
        tick(&mut h, peers, true);
        assert!((elapsed(&h) - start - 2.).abs() < 0.00002);

        let can_wake = |h: &Harness, peer: usize| {
            h.peers[peer]
                .you
                .as_ref()
                .and_then(|view| view.sleep.as_ref())
                .is_some_and(|sleep| sleep.manual_wake)
        };
        for _ in 0..8 {
            if peers.into_iter().all(|peer| can_wake(&h, peer)) {
                break;
            }
            tick(&mut h, peers, true);
        }
        assert!(peers.into_iter().all(|peer| can_wake(&h, peer)));
        inventory_command(&mut h, other, Intent::WakeUp, true).unwrap();
        let start = elapsed(&h);
        tick(&mut h, peers, true);
        assert!((elapsed(&h) - start - f64::from(DT)).abs() < 0.00002);
        inventory_command(&mut h, owner, Intent::WakeUp, true).unwrap();
        tick(&mut h, peers, false);
        let start = elapsed(&h);
        let before_tick = h.runtime.core.tick();
        for _ in 0..5 {
            h.pump().unwrap();
        }
        assert_eq!(elapsed(&h), start);
        assert_eq!(h.runtime.core.tick(), before_tick + 5);
    }
}
fn active(h: &mut Harness, who: usize) {
    inventory_command(
        h,
        who,
        Intent::Input(Input {
            active: true,
            ..Default::default()
        }),
        true,
    )
    .unwrap();
}
#[test]
fn vital_stats_authority_owner_projection_modes_and_transient_subscription() {
    let mut cases = Vec::new();
    for mode in sc_world::world_rules::Mode::ALL {
        for tcp in [false, true] {
            let (mut h, owner, other) = scene(mode, tcp);
            assert!(h.peers[owner].stats.is_none() && h.peers[other].stats.is_none());
            inventory_command(&mut h, owner, Intent::InspectStats, true).unwrap();
            h.wait(|h| h.peers[owner].stats.is_some()).unwrap();
            let s = h.peers[owner].stats.as_ref().unwrap();
            assert!(!s.female);
            assert_eq!(s.name, h.peers[owner].you.as_ref().unwrap().name);
            assert_eq!(s.bars[0], 0.6);
            assert_eq!(s.details.len(), 4);
            assert_eq!(
                s.details[0].rows[0].reason,
                sc_world::level_details::Reason::Class(false)
            );
            assert_eq!(
                s.headline[1].is_none(),
                mode == sc_world::world_rules::Mode::Creative
            );
            assert!(h.peers[other].stats.is_none());
            let encoded = serde_json::to_value(h.runtime.core.snapshot(h.peers[other].id)).unwrap();
            assert!(encoded["Snapshot"]["stats"].is_null());
            inventory_command(&mut h, owner, Intent::Save, true).unwrap();
            let saved = std::fs::read(&h.runtime.core.storage.save).unwrap();
            assert!(!String::from_utf8_lossy(&saved).contains("inspecting_stats"));
            let restored = Core::open(
                h.runtime.core.launch_config(),
                Catalog::load(std::path::Path::new("assets")).unwrap(),
            )
            .unwrap();
            assert!(restored.stats_view(h.peers[owner].id).is_none());
            inventory_command(&mut h, owner, Intent::CloseCrafting, true).unwrap();
            h.wait(|h| h.peers[owner].stats.is_none()).unwrap();
            cases.push(serde_json::json!({"mode":mode,"owner_tcp":tcp,"observer_tcp":true,"owner_only":true,"save_subscription_absent":true}));
        }
    }
    std::fs::write(
        "validation/vital-stats-authority-modes.json",
        serde_json::to_vec_pretty(&cases).unwrap(),
    )
    .unwrap();
}
#[test]
fn vital_stats_choke_uses_own_canonical_damage_death_drop_save_and_respawn() {
    assert!(
        serde_json::from_value::<Intent>(serde_json::json!({"Choke":{"target":2,"amount":1.}}))
            .is_err()
    );
    for tcp in [false, true] {
        let (mut h, owner, other) = scene(sc_world::world_rules::Mode::Creative, tcp);
        assert!(
            h.runtime
                .core
                .player(h.peers[owner].id)
                .unwrap()
                .life
                .is_none()
        );
        let other_health = h.peers[other].you.as_ref().unwrap().health;
        for _ in 0..7 {
            inventory_command(&mut h, owner, Intent::Choke, true).unwrap();
        }
        assert_eq!(h.peers[owner].you.as_ref().unwrap().health, 0.);
        assert_eq!(h.peers[other].you.as_ref().unwrap().health, other_health);
        inventory_command(&mut h, owner, Intent::Choke, false).unwrap();
        inventory_command(&mut h, owner, Intent::CloseCrafting, true).unwrap();
        active(&mut h, owner);
        h.wait(|h| !h.peers[owner].pickables.is_empty()).unwrap();
        let id = h.peers[owner].id;
        assert_eq!(
            h.runtime
                .core
                .player(id)
                .unwrap()
                .life
                .as_ref()
                .unwrap()
                .cause,
            "Choked"
        );
        assert!(
            h.runtime
                .core
                .player(id)
                .unwrap()
                .life
                .as_ref()
                .unwrap()
                .death_time
                .is_some()
        );
        let drops = h.peers[owner].pickables.len();
        for _ in 0..4 {
            active(&mut h, owner);
        }
        assert_eq!(h.peers[owner].pickables.len(), drops);
        inventory_command(&mut h, owner, Intent::Respawn, false).unwrap();
        for _ in 0..55 {
            active(&mut h, owner);
        }
        inventory_command(&mut h, owner, Intent::Save, true).unwrap();
        let loaded = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).unwrap(),
        )
        .unwrap();
        assert_eq!(loaded.player(id).unwrap().view.health, 0.);
        assert!(
            loaded
                .player(id)
                .unwrap()
                .life
                .as_ref()
                .unwrap()
                .view(loaded.tick())
                .respawn_ready
        );
        inventory_command(&mut h, owner, Intent::Respawn, true).unwrap();
        h.wait(|h| h.peers[owner].you.as_ref().unwrap().health == 1.)
            .unwrap();
        assert_eq!(
            *h.runtime.core.player(id).unwrap().token,
            h.peers[owner].token
        );
    }
}
#[test]
fn vital_stats_sleep_locks_and_inspection_does_not_pause_world() {
    let (mut h, owner, _) = scene(sc_world::world_rules::Mode::Survival, true);
    active(&mut h, owner);
    inventory_command(&mut h, owner, Intent::InspectStats, true).unwrap();
    let before = h.runtime.core.simulation.time().elapsed;
    for _ in 0..5 {
        active(&mut h, owner);
    }
    assert!(h.runtime.core.simulation.time().elapsed > before);
    inventory_command(&mut h, owner, Intent::Sleep, true).unwrap();
    inventory_command(&mut h, owner, Intent::Choke, false).unwrap();
    inventory_command(&mut h, owner, Intent::InspectStats, false).unwrap();
    assert!(
        !h.runtime
            .core
            .player(h.peers[owner].id)
            .unwrap()
            .inspecting_stats
    );
}
