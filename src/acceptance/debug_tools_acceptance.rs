use super::*;
use sc_world::debug_tools::{Action, Authority};
#[test]
fn debug_operator_permissions_local_tcp_supply_loading_and_persistence() {
    for owner_tcp in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let cat = Catalog::load(std::path::Path::new("assets")).unwrap();
        let config = Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival: true,
            save: dir.path().join("world.server.json"),
            source: None,
        };
        let mut core = Core::open(config.clone(), cat.clone()).unwrap();
        core.simulation
            .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 0.5]);
        core.simulation.time_mut().weather.enabled = false;
        let (owner, token) = core.join("Operator".into(), None).unwrap();
        let (guest, other_token) = core.join("Guest".into(), None).unwrap();
        core.disconnect(owner);
        core.disconnect(guest);
        core.local_owner = Some(owner);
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
        h.add(owner_tcp, Some(token)).unwrap();
        h.add(!owner_tcp, Some(other_token)).unwrap();
        inventory_command(&mut h, 0, Intent::Debug(Action::Supplies), false).unwrap();
        assert!(h.runtime.core.simulation.chests_snapshot().is_empty());
        h.runtime.core.simulation.set_debug(Some(Authority::new(
            sc_world::starter_supplies::Manifest::load(std::path::Path::new(
                "assets/config/debug-starter-chests.json",
            ))
            .unwrap(),
        )));
        assert!(
            h.runtime.core.simulation.chests_snapshot().is_empty(),
            "Enabling debug never provisions a world"
        );
        inventory_command(&mut h, 1, Intent::Debug(Action::Supplies), false).unwrap();
        inventory_command(&mut h, 1, Intent::Debug(Action::LevelUp), false).unwrap();
        inventory_command(
            &mut h,
            0,
            Intent::Input(Input {
                active: true,
                ..Default::default()
            }),
            true,
        )
        .unwrap();
        super::roaming_scenarios::drive(&mut h, false, "debug body ready", |h| {
            h.runtime.core.player(owner).unwrap().body.is_some()
        });
        inventory_command(&mut h, 0, Intent::Debug(Action::Supplies), true).unwrap();
        assert_eq!(h.runtime.core.simulation.chests_snapshot().len(), 5);
        assert!(
            h.runtime
                .core
                .simulation
                .chests_snapshot()
                .values()
                .flat_map(|c| &c.slots)
                .any(|s| s.value & 1023 == 205 && s.count > 0),
            "Musket requires CottonWadBlock"
        );
        inventory_command(&mut h, 0, Intent::Debug(Action::Supplies), false).unwrap();
        inventory_command(&mut h, 0, Intent::Debug(Action::LevelUp), true).unwrap();
        h.wait(|h| h.peers[0].you.as_ref().is_some_and(|v| v.level == 2.))
            .unwrap();
        inventory_command(&mut h, 0, Intent::Debug(Action::LevelDown), true).unwrap();
        inventory_command(&mut h, 0, Intent::Debug(Action::LevelDown), true).unwrap();
        h.wait(|h| h.peers[0].you.as_ref().is_some_and(|v| v.level == 1.))
            .unwrap();
        inventory_command(&mut h, 0, Intent::Debug(Action::LevelUp), true).unwrap();
        inventory_command(&mut h, 0, Intent::Save, true).unwrap();
        h.wait(|h| h.peers[0].saved).unwrap();
        let restored = Core::open(config, cat).unwrap();
        assert_eq!(restored.simulation.chests_snapshot().len(), 5);
        assert_eq!(restored.player(owner).unwrap().view.level, 2.);
        assert!(
            restored.simulation.debug().is_none(),
            "Save files cannot grant debug authority"
        );
    }
}
