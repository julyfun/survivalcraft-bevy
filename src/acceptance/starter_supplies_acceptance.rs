//! Trusted initial manifest, then normal two-peer transport commands only.
use super::*;
#[test]
fn starter_chests_take_bow_load_arrows_shared_storage_and_actual_restart() {
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let cat = Catalog::load(std::path::Path::new("assets")).unwrap();
        let mut core = Core::open(
            Config {
                natural_spawning: false,
                seed: 42,
                flat: true,
                survival: true,
                save: dir.path().join("world.server.json"),
                source: None,
            },
            cat,
        )
        .unwrap();
        let manifest = sc_world::starter_supplies::Manifest::load(std::path::Path::new(
            "assets/config/debug-starter-chests.json",
        ))
        .unwrap();
        let cells = sc_sim::world_extensions::place_starter_supplies(&manifest, &mut core).unwrap();
        assert_eq!(cells.len(), 5);
        assert!(
            sc_sim::world_extensions::place_starter_supplies(&manifest, &mut core).is_err(),
            "Repeated provisioning must not duplicate supplies"
        );
        for cell in &cells {
            assert_eq!(
                core.simulation.terrain().value(IVec3::from_array(*cell)),
                45
            );
            assert!(core.simulation.chests_snapshot()[cell].valid());
            assert!(
                core.simulation.chests_snapshot()[cell]
                    .slots
                    .iter()
                    .filter(|s| s.count > 0)
                    .count()
                    >= 10
            );
            assert!(
                (IVec3::from_array(*cell).as_vec3()
                    - Vec3::from_array(core.simulation.spawn_point()))
                .length()
                    < 8.
            );
        }
        let mut tokens = Vec::new();
        for (i, name) in ["Tester", "Observer"].into_iter().enumerate() {
            let (id, token) = core.join(name.into(), None).unwrap();
            core.disconnect(id);
            let mut a = core.player(id).unwrap().saved();
            a.view.inventory = Default::default();
            a.view.position[0] += i as f32 * 1.2;
            a.body = None;
            core.put_player(a.view.id, a);
            tokens.push(token);
        }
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
        h.add(tcp, Some(tokens[0].clone())).unwrap();
        h.add(!tcp, Some(tokens[1].clone())).unwrap();
        super::roaming_scenarios::drive(&mut h, false, "starter world lighting ready", |h| {
            h.runtime.core.simulation.lighting().settled()
                && h.runtime.core.simulation.terrain().light_dirty.is_empty()
        });
        let cell = IVec3::from_array(cells[1]);
        let mut rays = Vec::new();
        for peer in 0..2 {
            let eye = Vec3::from_array(h.peers[peer].you.as_ref().unwrap().position);
            let delta = cell.as_vec3() + Vec3::splat(0.5) - eye;
            let target = h.target(cell);
            let ray = sc_world::raycast::cast(
                h.runtime.core.simulation.terrain(),
                eye,
                delta,
                sc_world::raycast::Mode::Interaction,
                5.,
            );
            assert_eq!(
                ray.as_ref().map(|r| r.cell),
                Some(cell),
                "Starter chest is obstructed for peer {peer}"
            );
            rays.push(ray.map(|r|serde_json::json!({"cell":r.cell.to_array(),"point":r.point.to_array(),"distance":r.distance})));
            inventory_command(
                &mut h,
                peer,
                Intent::Input(Input {
                    active: true,
                    use_item: true,
                    target: Some(target),
                    yaw: (-delta.x).atan2(-delta.z),
                    pitch: (delta.y / delta.length()).asin(),
                    ..Default::default()
                }),
                true,
            )
            .unwrap();
        }
        let opened = h.wait(|h| {
            h.peers
                .iter()
                .all(|p| p.chest.as_ref().is_some_and(|c| c.target.cell == cells[1]))
        });
        if let Err(error) = opened {
            std::fs::write("target/starter-supplies-open-timeout.json",serde_json::to_vec_pretty(&serde_json::json!({
                "error":error,"cells":cells,"rays":rays,"players":h.runtime.core.players().map(|p|serde_json::json!({"view":p.view,"body":p.body,"open_bench":p.open_bench})).collect::<Vec<_>>(),
                "time":h.runtime.core.simulation.time().calendar.game_time,"tick":h.runtime.core.tick()
            })).unwrap()).unwrap();
            panic!("Starter chest open failed: {error}");
        }
        let owner = h.peers[0].id;
        for (from, to) in [(26, 0), (30, 1)] {
            let request = container_intent(
                &h.runtime.core,
                owner,
                Some(cells[1]),
                from,
                to,
                false,
                false,
            );
            inventory_command(&mut h, 0, request, true).unwrap();
        }
        h.wait(|h| h.peers[1].chest.as_ref().unwrap().chest.slot(0).count == 0)
            .unwrap();
        inventory_command(&mut h, 0, Intent::CloseCrafting, true).unwrap();
        let inv = &h.peers[0].you.as_ref().unwrap().inventory;
        assert_eq!(inv.slot(0).value & 1023, 191);
        assert_eq!(inv.slot(1).value & 1023, 192);
        let request = Intent::InventoryMove {
            from: 1,
            to: 0,
            source: inv.slot(1),
            target: inv.slot(0),
            single: false,
            split: false,
        };
        inventory_command(&mut h, 0, request, true).unwrap();
        let before = super::roaming_scenarios::save(&mut h);
        let inv = &h.peers[0].you.as_ref().unwrap().inventory;
        assert_eq!(inv.slot(1).count, 23); // Original ArrowBlock stack limit is 24.
        assert_ne!(
            (inv.slot(0).value >> 14) & 0xff,
            0,
            "Normal item processing did not load the bow"
        );
        h = super::roaming_scenarios::restart(h, tcp);
        let after = super::roaming_scenarios::save(&mut h);
        assert_eq!(before["chests"], after["chests"]);
        assert_eq!(
            before["players"][owner.to_string()]["view"]["inventory"],
            after["players"][owner.to_string()]["view"]["inventory"]
        );
        reports.push(serde_json::json!({"owner_tcp":tcp,"chests":cells,"ordinary_take_bow_and_arrows":true,
            "ordinary_bow_loading":true,"observer_sees_depletion":true,"actual_restart":true,"post_runtime_injection":false}));
    }
    std::fs::write(
        "target/starter-supplies-runtime-v1.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
