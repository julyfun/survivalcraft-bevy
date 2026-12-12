//! All world configuration precedes Runtime creation; commands cross real transports.
use super::*;
use sc_world::world_rules::{Mode, Rules};

#[test]
fn time_controls_authority_permissions_replication_and_persistence() {
    for mode in Mode::ALL {
        let dir = tempfile::tempdir().unwrap();
        let mut c = core(dir.path(), mode != Mode::Creative).unwrap();
        c.apply_initial_rules(Rules {
            mode,
            ..Default::default()
        })
        .unwrap();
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
        let local = h.add(false, None).unwrap();
        let tcp = h.add(true, None).unwrap();
        for who in [local, tcp] {
            inventory_command(&mut h, who, Intent::Input(Input::default()), true).unwrap();
        }
        let before = h.runtime.core.simulation.time().calendar.offset;
        let elapsed = h.runtime.core.simulation.time().elapsed;
        for who in [local, tcp] {
            let sequence = h.peers[who].send(Intent::CycleTime).unwrap();
            h.wait(|h| h.peers[who].accepted(sequence).is_some())
                .unwrap();
            assert_eq!(
                h.peers[who].accepted(sequence),
                Some(mode == Mode::Creative),
                "{}",
                mode.name()
            );
        }
        assert_eq!(
            h.runtime.core.simulation.time().elapsed,
            elapsed,
            "changing time must not fast-forward simulation"
        );
        if mode == Mode::Creative {
            let paused_offset = h.runtime.core.simulation.time().calendar.offset;
            assert!(paused_offset > before);
            inventory_command(
                &mut h,
                local,
                Intent::Input(Input {
                    active: true,
                    ..Default::default()
                }),
                true,
            )
            .unwrap();
            inventory_command(&mut h, tcp, Intent::CycleTime, true).unwrap();
            let offset = h.runtime.core.simulation.time().calendar.offset;
            assert!(
                offset > paused_offset,
                "an active clock passes the previous midpoint"
            );
            assert!(
                h.runtime.core.simulation.time().elapsed - elapsed < 1.,
                "simulation advances normally instead of skipping to dusk"
            );
            h.wait(|h| {
                h.peers
                    .iter()
                    .all(|p| p.environment.as_ref().is_some_and(|v| v.offset == offset))
            })
            .unwrap();
            let path = h._dir.path().join("world.server.json");
            h.peers[tcp].saved_tick = 0;
            // Saved follows Snapshot on the wire and can arrive in a later
            // read. Pin this request's minimum tick instead of chasing the
            // continually advancing latest snapshot.
            let save_after_tick = h.runtime.core.tick() + 1;
            let sequence = h.peers[tcp].send(Intent::Save).unwrap();
            h.wait(|h| {
                h.peers[tcp].accepted(sequence) == Some(true)
                    && h.peers[tcp]
                        .you
                        .as_ref()
                        .is_some_and(|v| v.acknowledged >= sequence)
                    && h.peers[tcp].saved_tick >= save_after_tick
                    && path.exists()
            })
            .unwrap();
            let restored = core(h._dir.path(), false).unwrap();
            assert_eq!(restored.simulation.time().calendar.offset, offset);
            assert!(
                restored.player(h.peers[tcp].id).unwrap().view.acknowledged >= sequence,
                "the acknowledged save must contain this command, not a prior autosave"
            );
            assert_eq!(restored.mode(), Mode::Creative);
        } else {
            assert_eq!(h.runtime.core.simulation.time().calendar.offset, before);
        }
    }
}
