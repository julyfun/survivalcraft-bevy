//! Fresh initial scenes only; collection, snapshots and saving use real transports.
use super::*;

#[test]
fn pickup_hotbar_local_and_tcp_replicate_and_persist() {
    for survival in [false, true] {
        for tcp in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let mut c = core(dir.path(), survival).unwrap();
            let (id, token) = c.join("Collector".into(), None).unwrap();
            c.disconnect(id);
            c.simulation
                .configure_player(id, |actor| {
                    actor.view.inventory = if survival {
                        sc_world::inventory::Inventory::default()
                    } else {
                        sc_world::inventory::Inventory::creative()
                    };
                })
                .unwrap();
            c.simulation
                .add_pickable(9, 3, [0.5, 65.75, 0.5], Some([0.; 3]), None, -1.);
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
            let who = h.add(tcp, Some(token)).unwrap();
            inventory_command(
                &mut h,
                who,
                Intent::Input(Input {
                    active: true,
                    ..Default::default()
                }),
                true,
            )
            .unwrap();
            h.wait(|h| {
                h.peers[who]
                    .you
                    .as_ref()
                    .is_some_and(|v| v.inventory.item(0) == Some(9))
            })
            .unwrap();
            assert_eq!(
                h.peers[who].you.as_ref().unwrap().inventory.slot(0).count,
                if survival { 3 } else { sc_world::creative::COUNT }
            );
            inventory_command(&mut h, who, Intent::Input(Input::default()), true).unwrap();
            inventory_command(&mut h, who, Intent::Save, true).unwrap();
            let restored = core(h._dir.path(), survival).unwrap();
            assert_eq!(restored.player(id).unwrap().view.inventory.item(0), Some(9));
            assert!(
                restored
                    .simulation
                    .pickables()
                    .all(|p| p.removed || p.value != 9)
            );
        }
    }
}
