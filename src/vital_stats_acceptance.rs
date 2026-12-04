//! Production local queues and TCP; all scene writes precede Runtime creation.
use super::*;
fn scene(mode: crate::world_rules::Mode, tcp: bool) -> (Harness, usize, usize) {
    let dir = tempfile::tempdir().unwrap();
    let mut c = core(dir.path(), mode != crate::world_rules::Mode::Creative).unwrap();
    c.catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
    c.apply_initial_rules(crate::world_rules::Rules {
        mode,
        ..Default::default()
    })
    .unwrap();
    crate::sleep_course::prepare(&mut c, crate::sleep_course::Kind::Manual).unwrap();
    let id = c.local_owner.unwrap();
    let token = c.player(id).unwrap().token.clone();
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
    let owner = h.add(tcp, Some(token)).unwrap();
    let other = h.add(true, None).unwrap();
    for who in [owner, other] {
        inventory_command(&mut h, who, Intent::Input(Input::default()), true).unwrap();
    }
    (h, owner, other)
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
    for mode in crate::world_rules::Mode::ALL {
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
                crate::level_details::Reason::Class(false)
            );
            assert_eq!(
                s.headline[1].is_none(),
                mode == crate::world_rules::Mode::Creative
            );
            assert!(h.peers[other].stats.is_none());
            let encoded = serde_json::to_value(h.runtime.core.snapshot(h.peers[other].id)).unwrap();
            assert!(encoded["Snapshot"]["stats"].is_null());
            inventory_command(&mut h, owner, Intent::Save, true).unwrap();
            let saved = std::fs::read(&h.runtime.core.config.save).unwrap();
            assert!(!String::from_utf8_lossy(&saved).contains("inspecting_stats"));
            let restored = Core::open(
                h.runtime.core.config.clone(),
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
        let (mut h, owner, other) = scene(crate::world_rules::Mode::Creative, tcp);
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
            h.runtime.core.config.clone(),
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
                .view(loaded.tick)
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
    let (mut h, owner, _) = scene(crate::world_rules::Mode::Survival, true);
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
