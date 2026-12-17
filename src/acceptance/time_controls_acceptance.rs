//! All world configuration precedes Runtime creation; commands cross real transports.
use super::*;
use sc_world::world_rules::{Mode, Rules};

fn harness(mode: Mode, weather: bool) -> (Harness, usize, usize) {
    configured_harness(mode, weather, |_| {})
}

fn configured_harness(
    mode: Mode,
    weather: bool,
    setup: impl FnOnce(&mut Core),
) -> (Harness, usize, usize) {
    let dir = tempfile::tempdir().unwrap();
    let mut c = core(dir.path(), mode != Mode::Creative).unwrap();
    c.simulation.time_mut().weather.enabled = weather;
    c.apply_initial_rules(Rules {
        mode,
        ..Default::default()
    })
    .unwrap();
    setup(&mut c);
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
    (h, local, tcp)
}

#[test]
fn creative_cycle_time_transforms_gray_wolves_on_both_shapeshifting_moons() {
    for moon in [0, 4] {
        let (mut h, local, tcp) = configured_harness(Mode::Creative, false, |c| {
            c.simulation
                .set_catalog(Catalog::load(std::path::Path::new("assets")).unwrap());
            c.simulation.clear_creatures();
            c.spawn_creature("Wolf_Gray", Vec3::new(4.5, 65., 0.5), 0., 0.25)
                .unwrap();
        });
        let id = h.runtime.core.creatures().next().unwrap().view.id;
        let active = Intent::Input(Input {
            active: true,
            ..Default::default()
        });
        inventory_command(&mut h, local, active.clone(), true).unwrap();
        for _ in 0..32 {
            inventory_command(&mut h, tcp, Intent::CycleTime, true).unwrap();
            let time = h.runtime.core.simulation.time();
            let view = time.calendar.view(time.elapsed);
            if view.moon == moon && view.sky < 0.1 {
                break;
            }
        }
        let time = h.runtime.core.simulation.time();
        let view = time.calendar.view(time.elapsed);
        assert_eq!(view.moon, moon);
        assert!(view.sky < 0.1);
        assert_eq!(
            h.runtime.core.simulation.creature(id).unwrap().view.model,
            "Wolf_Gray"
        );
        for _ in 0..=(18. * HZ) as usize {
            if h.runtime.core.simulation.creature(id).unwrap().view.model == "Werewolf" {
                break;
            }
            inventory_command(&mut h, local, active.clone(), true).unwrap();
        }
        assert_eq!(
            h.runtime.core.simulation.creature(id).unwrap().view.model,
            "Werewolf",
            "moon {moon}"
        );
        h.wait(|h| {
            h.peers.iter().all(|p| {
                p.creatures
                    .iter()
                    .any(|v| v.id == id && v.model == "Werewolf")
            })
        })
        .unwrap();
    }
}

#[test]
fn time_controls_authority_permissions_replication_and_persistence() {
    for mode in Mode::ALL {
        let (mut h, local, tcp) = harness(mode, false);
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

#[test]
fn fog_controls_authority_permissions_replication_and_persistence() {
    for mode in Mode::ALL {
        let (mut h, local, tcp) = harness(mode, true);
        let elapsed = h.runtime.core.simulation.time().elapsed;
        let sequence = h.peers[local].send(Intent::ToggleFog).unwrap();
        h.wait(|h| h.peers[local].accepted(sequence).is_some())
            .unwrap();
        assert_eq!(
            h.peers[local].accepted(sequence),
            Some(mode == Mode::Creative),
            "{}",
            mode.name()
        );
        assert_eq!(h.runtime.core.simulation.time().elapsed, elapsed);
        if mode == Mode::Creative {
            h.wait(|h| {
                h.peers
                    .iter()
                    .all(|p| p.weather.as_ref().is_some_and(|w| w.enabled && w.fog_started))
            })
            .unwrap();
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
            h.wait(|h| {
                h.peers
                    .iter()
                    .all(|p| p.weather.as_ref().is_some_and(|w| w.fog_intensity > 0.))
            })
            .unwrap();
            let save_after_tick = h.runtime.core.tick() + 1;
            h.peers[tcp].saved_tick = 0;
            let save_seq = h.peers[tcp].send(Intent::Save).unwrap();
            h.wait(|h| {
                h.peers[tcp].accepted(save_seq) == Some(true)
                    && h.peers[tcp].saved_tick >= save_after_tick
            })
            .unwrap();
            let restored = Core::open(h.runtime.core.launch_config(), catalog()).unwrap();
            let t = restored.simulation.time();
            assert!(t.weather.enabled);
            assert!(t.weather.fog_started(t.elapsed));
            assert!(t.weather.fog_end.is_none());

            inventory_command(&mut h, tcp, Intent::ToggleFog, true).unwrap();
            h.wait(|h| {
                h.peers
                    .iter()
                    .all(|p| p.weather.as_ref().is_some_and(|w| !w.fog_started))
            })
            .unwrap();
        }
    }

    // Weather-disabled Creative world must reject ToggleFog.
    let (mut h, local, _) = harness(Mode::Creative, false);
    inventory_command(&mut h, local, Intent::ToggleFog, false).unwrap();
}
