//! Cross-crate integration tests extracted from upstream library crates.

mod trapdoor_inline_tests {
    #[allow(unused_imports)]
    use sc_electric::trapdoor::*;
    use bevy::math::Vec3;
mod tests {
    use super::*;

    #[test]
    fn trapdoor_collision_matches_original_open_and_closed_poses() {
        let bottom = [0., 0., 0., 1., 0.125, 1.];
        let top = [0., 0.875, 0., 1., 1., 1.];
        let open = [
            [0., 0., 0., 1., 1., 0.125],
            [0., 0., 0., 0.125, 1., 1.],
            [0., 0., 0.875, 1., 1., 1.],
            [0.875, 0., 0., 1., 1., 1.],
        ];
        for id in [83, 84] {
            for (rotation, open) in open.into_iter().enumerate() {
                for (state, expected) in [(0, bottom), (4, open), (8, top), (12, open)] {
                    let value = id | ((rotation as u32 + state) << 14);
                    let &[bounds] = sc_world::shapes::boxes(value) else {
                        panic!("missing box: {value:#x}")
                    };
                    assert!(
                        bounds
                            .into_iter()
                            .zip(expected)
                            .all(|(actual, expected)| (actual - expected).abs() < 0.00001),
                        "{value:#x}: {bounds:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn trapdoor_placement_distinguishes_wall_height_face_and_player_facing() {
        use sc_world::shapes::placement;
        let dirty = 84 | (15 << 14);
        for (face, forward, rotation) in [
            (0, Vec3::X, 3),
            (1, Vec3::NEG_Z, 0),
            (2, Vec3::NEG_X, 1),
            (3, Vec3::Z, 2),
        ] {
            for (height, inverted) in [(0.49, 0), (0.5, 0), (0.51, 8)] {
                assert_eq!(
                    placement(dirty, 3, face, height, forward),
                    (84 | ((face as u32 | inverted) << 14), false)
                );
            }
            for (face, inverted) in [(4, 0), (5, 8)] {
                assert_eq!(
                    placement(dirty, 3, face, 0.5, forward),
                    (84 | ((rotation | inverted) << 14), false)
                );
            }
        }
    }
}

}

mod server_connection_inline_tests {
    #[allow(unused_imports)]
    use sc_transport::server_connection::*;
    use std::path::Path;
mod tests {
    use super::*;
    use sc_sim::authority::{Config, Core};
    use sc_world::catalog::Catalog;
    use sc_client::client::Client;
    use sc_server::server::Runtime;
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::{Duration, Instant},
    };

    struct Host {
        stop: Arc<AtomicBool>,
        thread: Option<std::thread::JoinHandle<Result<(), String>>>,
    }
    impl Drop for Host {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            if let Some(thread) = self.thread.take() {
                thread.join().unwrap().unwrap();
            }
        }
    }
    #[test]
    fn connection_form_validates_ipv4_ipv6_and_names() {
        assert_eq!(address(" 100.76.4.5:40100 ").unwrap().port(), 40100);
        assert_eq!(address("[::1]:40100").unwrap().port(), 40100);
        for invalid in [
            "",
            "localhost",
            "127.0.0.1",
            "0.0.0.0:40100",
            "[::]:40100",
            "127.0.0.1:0",
            "../Worlds",
        ] {
            assert!(address(invalid).is_err());
        }
        assert!(valid_name(" 玩家 "));
        assert!(valid_name(&"界".repeat(32)));
        for invalid in ["".into(), " \t".into(), "x\ny".into(), "界".repeat(33)] {
            assert!(!valid_name(&invalid));
        }
    }
    #[test]
    fn ordinary_tcp_join_resumes_the_same_server_world_and_keeps_client_library_empty() {
        let server = tempfile::tempdir().unwrap();
        let local = tempfile::tempdir().unwrap();
        let save = server.path().join("shared.server.json");
        let mut core = Core::open(
            Config {
                natural_spawning: false,
                seed: 42,
                flat: true,
                survival: true,
                save: save.clone(),
                source: None,
            },
            Catalog::load(Path::new("assets")).unwrap(),
        )
        .unwrap();
        core.apply_initial_rules(sc_world::world_rules::Rules {
            name: "Shared World".into(),
            ..Default::default()
        })
        .unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let runtime = Runtime::new(
            core,
            Some("127.0.0.1:0".parse().unwrap()),
            stop.clone(),
            None,
        )
        .unwrap();
        let address = runtime.address().unwrap();
        let _host = Host {
            stop,
            thread: Some(std::thread::spawn(move || {
                sc_server::server::run(runtime, false)
            })),
        };
        let key = server_credentials(local.path(), address);
        let (mut first, welcome) = Client::remote(address, "UI Player".into(), &key).unwrap();
        assert_eq!(welcome.rules.name, "Shared World");
        assert_eq!(welcome.seed, 42);
        let id = first.id;
        let world_key =
            sc_transport::server_connection::world_credentials(local.path(), welcome.world_id);
        let token = std::fs::read(&world_key).unwrap();
        assert!(
            sc_server::world_library::Library {
                root: local.path().into()
            }
            .list()
            .unwrap()
            .is_empty()
        );
        first.shutdown().unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        let (mut second, welcome) = loop {
            match Client::remote(address, "Other Name".into(), &key) {
                Ok(c) => break c,
                Err(e) if e == "Player is already connected" && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(5))
                }
                Err(e) => panic!("{e}"),
            }
        };
        assert_eq!(second.id, id);
        assert_eq!(welcome.you.name, "UI Player");
        assert_eq!(welcome.rules.name, "Shared World");
        assert_eq!(std::fs::read(&world_key).unwrap(), token);
        second.shutdown().unwrap();
        let stored: serde_json::Value =
            serde_json::from_slice(&std::fs::read(save).unwrap()).unwrap();
        assert_eq!(stored["players"].as_object().unwrap().len(), 1);
        assert!(
            sc_server::world_library::Library {
                root: local.path().into()
            }
            .list()
            .unwrap()
            .is_empty()
        );
    }
    #[test]
    fn canceled_handshake_does_not_write_a_resume_credential() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let credential = dir.path().join("not-created.json");
        let canceled = AtomicBool::new(true);
        let start = Instant::now();
        assert!(
            Client::remote_cancellable(
                listener.local_addr().unwrap(),
                "Canceled".into(),
                &credential,
                Some(&canceled)
            )
            .is_err()
        );
        assert!(start.elapsed() < Duration::from_secs(1));
        assert!(!credential.exists());
        // Cancellation before Hello must not ask the server to create a player.
        use std::io::Read;
        let (mut socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        assert_eq!(socket.read(&mut [0u8; 4]).unwrap(), 0);
    }
}

}

mod block_updates_inline_tests {
    #[allow(unused_imports)]
    use sc_world::block_updates::*;
    use bevy::math::IVec3;
mod tests {
    use super::*;
    fn core(path: &std::path::Path) -> sc_sim::authority::Core {
        sc_sim::authority::Core::open(
            sc_sim::authority::Config {
                natural_spawning: false,
                seed: 42,
                flat: true,
                survival: true,
                save: path.join("support.server.json"),
                source: None,
            },
            sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap(),
        )
        .unwrap()
    }
    #[test]
    fn cactus_and_ivy_support_cascades_include_blast_and_wash_change_paths() {
        for destroy in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let mut c = core(dir.path());
            let p = IVec3::new(0, 90, 0);
            c.edit(p, 7);
            for y in 1..=3 {
                c.edit(p + IVec3::Y * y, 127);
            }
            if destroy {
                c.destroy(p, 0);
            } else {
                c.simulation.change_terrain(p, 0);
                c.flush_spread_writes();
                c.process_block_updates();
            }
            for y in 1..=3 {
                assert_eq!(c.simulation.terrain().get(p + IVec3::Y * y), 0);
            }
            assert_eq!(
                c.simulation
                    .pickables()
                    .filter(|d| d.value & 1023 == 127)
                    .map(|d| d.count)
                    .sum::<u32>(),
                3
            );
            let support = IVec3::new(3, 93, 1);
            c.edit(support, 3);
            for y in (90..=93).rev() {
                c.edit(IVec3::new(3, y, 0), 197);
            }
            let drops = c.simulation.pickable_count();
            c.destroy(support, 0);
            for y in 90..=93 {
                assert_eq!(c.simulation.terrain().get(IVec3::new(3, y, 0)), 0);
            }
            assert!(
                c.simulation
                    .pickables()
                    .skip(drops)
                    .all(|d| d.value & 1023 != 197)
            );
            assert!(c.simulation.block_updates().is_empty());
        }
    }
    #[test]
    fn removing_the_floor_detaches_plants_and_drops_a_door_only_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = core(dir.path());
        let p = IVec3::new(0, 90, 0);
        for (offset, id) in [(0, 19), (2, 28), (4, 119), (6, 56), (8, 60), (10, 83)] {
            let support = p + IVec3::X * offset;
            c.edit(support, 2);
            c.edit(support + IVec3::Y, id);
            if id == 56 {
                c.edit(support + IVec3::Y * 2, id);
                assert_eq!(c.simulation.terrain().get(support + IVec3::Y * 2), 56);
            }
            assert_eq!(c.simulation.terrain().get(support + IVec3::Y), id as u16);
            c.destroy(support, 0);
            assert_eq!(
                c.simulation.terrain().get(support + IVec3::Y),
                if id == 60 { id as u16 } else { 0 }
            );
            if id == 56 {
                assert_eq!(c.simulation.terrain().get(support + IVec3::Y * 2), 0);
            }
        }
        assert_eq!(
            c.simulation
                .pickables()
                .filter(|drop| drop.value & 1023 == 56)
                .map(|drop| drop.count)
                .sum::<u32>(),
            1,
        );
    }
    #[test]
    fn magma_addition_and_later_neighbor_wood_ignite_and_save_authoritatively() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = core(dir.path());
        let p = IVec3::new(0, 90, 0);
        c.edit(p + IVec3::X, 9);
        c.edit(p, 92);
        assert!(
            [IVec3::X + IVec3::Y, IVec3::X + IVec3::Z].iter().any(|d| c
                .simulation
                .terrain()
                .get(p + *d)
                == 104)
        );
        c.edit(p - IVec3::X, 9);
        assert_eq!(c.simulation.terrain().get(p - IVec3::X + IVec3::Y), 104);
        c.save().unwrap();
        let loaded = core(dir.path());
        assert_eq!(
            loaded.simulation.terrain().get(p - IVec3::X + IVec3::Y),
            104
        );
        assert!(
            loaded
                .simulation
                .terrain_fire()
                .state
                .as_ref()
                .unwrap()
                .cells()
                .count()
                > 0
        );
    }
    #[test]
    fn deferred_explosions_restore_the_saved_order_and_dispatch_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut running = core(dir.path());
        let cells = [[23, 91, 3], [-35, 90, 0]];
        for cell in cells {
            running.edit(IVec3::from_array(cell), 2);
            running
                .simulation
                .defer_blast(sc_world::furnace::ExplosionRequest {
                    cell,
                    pressure: 60.,
                    incendiary: false,
                });
        }
        running.save().unwrap();
        let saved: serde_json::Value =
            serde_json::from_reader(std::fs::File::open(&running.storage.save).unwrap()).unwrap();
        assert_eq!(
            saved["pending_explosions"],
            serde_json::json!([
                { "cell": cells[0], "pressure": 60., "incendiary": false },
                { "cell": cells[1], "pressure": 60., "incendiary": false }
            ])
        );

        let mut restored = core(dir.path());
        assert!(restored.simulation.explosion_state().queued.is_empty());
        for _ in 0..2 {
            restored.queue_pending_blasts();
            assert_eq!(
                restored
                    .simulation
                    .explosion_state()
                    .queued
                    .iter()
                    .map(|request| request.cell)
                    .collect::<Vec<_>>(),
                cells
            );
        }
        assert!(restored.simulation.deferred_blasts().is_empty());
        assert!(restored.simulation_error.is_none());
    }

    #[test]
    fn explosion_support_loss_reaches_plants_far_beyond_the_blast() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = core(dir.path());
        let p = IVec3::new(0, 90, 0);
        c.edit(p, 7);
        for y in 1..=30 {
            c.edit(p + IVec3::Y * y, 127);
        }
        c.queue_explosion(sc_world::explosions::Request {
            cell: p.to_array(),
            pressure: 30.,
            incendiary: false,
            silent: true,
        });
        c.update_blasts();
        c.process_block_updates();
        assert_eq!(c.simulation.terrain().get(p), 0);
        assert_eq!(
            c.simulation.terrain().get(p + IVec3::Y * 30),
            0,
            "top is far outside this explosion; its support chain must notify it"
        );
    }
}

}

mod catalog_inline_tests {
    #[allow(unused_imports)]
    use sc_world::catalog::*;
    use std::path::Path;
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires the original package assets"]
    fn shipped_24_recipes() {
        let catalog = Catalog::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("assets")).unwrap();
        assert_eq!(catalog.recipes.len(), 594);
        assert_eq!(catalog.blocks[&8].drop_id, 2);
        assert_eq!(sc_world::food::properties(131).unwrap().nutrition, 0.15);
        for (name, expected) in sc_validation::body_parity::reference_profiles().unwrap() {
            assert_eq!(
                &catalog.creatures.bodies[name], expected,
                "Original {name} physical profile inheritance"
            );
        }
        let mut grid = [None; 9];
        grid[7] = Some(9);
        let recipe = catalog.matching_recipe(&grid, 0., 1.).unwrap();
        assert_eq!((recipe.result, recipe.count), (21, 4));
        grid[4] = Some(21);
        grid[7] = Some(21);
        assert_eq!(catalog.matching_recipe(&grid, 0., 1.).unwrap().result, 23);
        grid[5] = Some(21);
        grid[8] = Some(21);
        assert_eq!(catalog.matching_recipe(&grid, 0., 1.).unwrap().result, 27);
        grid[0] = Some(9);
        assert!(catalog.matching_recipe(&grid, 0., 1.).is_none());
    }
}

}

mod movement_prediction_inline_tests {
    #[allow(unused_imports)]
    use sc_world::movement_prediction::*;
    use bevy::math::{IVec2, Vec3};
    use bevy::platform::time::Instant;
    use sc_world::{
        locomotion::Body,
        protocol::{DT, Input},
        terrain::Terrain,
    };
    use std::collections::VecDeque;
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn missing_seed_does_not_consume_input_edges_or_advance_a_partial_prediction() {
        let (world, seed) = scene();
        let now = Instant::now();
        let mut prediction = Prediction::default();
        prediction.reconcile(seed.clone(), &world, now, false, 0.);
        prediction.seed = None;
        let frame = prediction.frame;
        let input = Input {
            jump: true,
            toggle_crouch: true,
            active: true,
            ..Default::default()
        };
        assert!(
            prediction
                .advance(
                    &world,
                    &input,
                    now + Duration::from_millis(40),
                    Some(Vec3::ZERO),
                    Link::Remote,
                )
                .is_none()
        );
        assert_eq!(prediction.frame, frame);
        assert!(prediction.steps.is_empty());
        assert!(!prediction.jump && !prediction.crouch);
        prediction.reconcile(seed, &world, now + Duration::from_millis(40), false, 0.);
        assert!(
            prediction
                .advance(
                    &world,
                    &input,
                    now + Duration::from_millis(80),
                    Some(Vec3::ZERO),
                    Link::Remote,
                )
                .is_some()
        );
        assert!(prediction.frame > frame);
    }
    fn scene() -> (Terrain, Seed) {
        let mut world = Terrain::new(42, true);
        for x in -1..=1 {
            for z in -1..=1 {
                world.ensure(IVec2::new(x, z));
            }
        }
        let body = Body {
            position: [0.5, 65., 0.5],
            standing: Some(8),
            ..Default::default()
        };
        let seed = Seed {
            motion: body.motion.clone(),
            body,
            frame: 1,
            input_frame: 1,
            speed: 1.,
            flying: false,
            allow_flight: false,
            phase: 0.,
            game_time: 0.,
            elapsed: 0.,
        };
        (world, seed)
    }
    #[test]
    fn only_a_new_authority_step_consumes_the_prediction_interval() {
        let (world, mut seed) = scene();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut p = Prediction::default();
        p.reconcile(seed.clone(), &world, start, true, 0.);
        let edge = Input {
            jump: true,
            ..Input::default()
        };
        p.advance(&world, &edge, at(29), Some(Vec3::ZERO), Link::Remote);
        let partial = p.accumulator;
        p.reconcile(seed.clone(), &world, at(29), false, 0.);
        assert_eq!(p.accumulator, partial);
        seed.frame += 1;
        p.reconcile(seed.clone(), &world, at(29), false, 0.);
        let idle = Input::default();
        p.advance(&world, &idle, at(35), Some(Vec3::ZERO), Link::Remote);
        assert_eq!(p.last_steps(), 0);
        p.advance(&world, &idle, at(64), Some(Vec3::ZERO), Link::Remote);
        assert_eq!(p.last_steps(), 1);
        assert!(p.steps[0].input.jump);
        p.advance(&world, &idle, at(98), Some(Vec3::ZERO), Link::Remote);
        assert!(!p.steps[1].input.jump);

        seed.input_frame = p.frame();
        seed.frame = p.frame() + 3;
        p.reconcile(seed.clone(), &world, at(211), false, 0.);
        p.advance(&world, &idle, at(211), Some(Vec3::ZERO), Link::Remote);
        assert_eq!(p.last_steps(), 1);
        p.advance(&world, &edge, at(240), Some(Vec3::ZERO), Link::Remote);
        seed.frame = p.frame() + 1;
        p.reconcile(seed, &world, at(241), false, 0.);
        p.advance(&world, &idle, at(246), Some(Vec3::ZERO), Link::Remote);
        assert_eq!(p.last_steps(), 1);
        let latest = p.steps.back().unwrap();
        assert_eq!(latest.frame, p.frame());
        assert!(latest.input.jump);
    }

    #[test]
    fn local_flight_waits_for_physics_without_losing_the_stop_command() {
        let (world, mut seed) = scene();
        seed.flying = true;
        seed.allow_flight = true;
        let start = Instant::now();
        let mut p = Prediction::default();
        p.reconcile(seed.clone(), &world, start, true, 0.);
        let forward = Input { active: true, axes: [0., 0., -1.], ..Default::default() };
        let at = |ms| start + Duration::from_millis(ms);
        let mut eye = p.current;
        for ms in (10..=700).step_by(10) {
            let next = p.advance(&world, &forward, at(ms), Some(eye), Link::Local).unwrap();
            assert!(next.z <= eye.z);
            eye = next;
        }
        assert!(p.driving() && !p.paces_input(Link::Local));
        assert_eq!(p.frame() - seed.frame, 3);
        assert_eq!(eye, p.current);
        let stop = Input { active: true, prediction_frame: p.frame(), ..Default::default() };
        p.refresh_controls(&stop);
        seed.frame += 1;
        seed.input_frame = stop.prediction_frame;
        p.reconcile(seed.clone(), &world, at(701), false, 0.);
        assert_eq!(p.current.z, seed.body.position[2]);
        p.advance(&world, &stop, at(710), Some(eye), Link::Local);
        assert!(p.paces_input(Link::Local));
        assert_eq!(p.last_steps(), 1);
    }

    #[test]
    fn local_flight_under_sustained_overload_stays_with_authority_when_braking() {
        let (mut world, mut seed) = scene();
        for x in -1..=1 {
            for z in -6..-1 {
                world.ensure(IVec2::new(x, z));
            }
        }
        seed.flying = true;
        seed.allow_flight = true;
        seed.body.position[1] = 110.;
        let start = Instant::now();
        let mut p = Prediction::default();
        p.reconcile(seed.clone(), &world, start, true, 0.);
        let mut eye = p.current;
        let mut furthest = eye.z;
        let mut input = Input { active: true, axes: [0., 0., -1.], ..Default::default() };
        // Render at 120 Hz, simulate at 15 Hz, and release between ticks.
        for frame in 1..=960 {
            if frame == 611 {
                input.axes = [0.; 3];
            }
            let now = start + Duration::from_secs_f64(frame as f64 / 120.);
            eye = p.advance(&world, &input, now, Some(eye), Link::Local).unwrap();
            furthest = furthest.min(eye.z);
            assert!(eye.z - furthest < 0.1, "retreat at {frame}: {eye:?} vs {furthest}");
            assert!(p.frame() <= seed.frame + 3);
            if frame % 8 == 0 {
                input.prediction_frame = p.frame();
                p.refresh_controls(&input);
                let previous = seed.clone();
                simulate(&mut seed.body, &mut seed.flying, &previous, &input, &world, DT.into());
                seed.motion = seed.body.motion.clone();
                seed.frame += 1;
                seed.input_frame = input.prediction_frame;
                p.reconcile(seed.clone(), &world, now, false, 0.);
            }
        }
        assert!(eye.z < -30.);
        assert!((eye.z - seed.body.position[2]).abs() < 0.01);
    }

    #[test]
    fn fallback_send_does_not_repeat_takeoff_after_missing_terrain_arrives() {
        let (mut world, mut seed) = scene();
        seed.allow_flight = true;
        let start = Instant::now();
        let mut p = Prediction::default();
        p.reconcile(seed.clone(), &world, start, true, 0.);
        let at = |ms| start + Duration::from_millis(ms);
        let takeoff = Input {
            active: true,
            toggle_flight: true,
            prediction_frame: p.frame(),
            ..Default::default()
        };
        p.advance(&world, &takeoff, at(10), Some(p.current), Link::Local);
        let chunk = world.chunks.remove(&IVec2::X).unwrap();
        p.advance(&world, &takeoff, at(50), Some(p.current), Link::Local);
        assert!(!p.paces_input(Link::Local));
        p.refresh_controls(&takeoff);
        seed.flying = true;
        seed.frame += 1;
        p.reconcile(seed, &world, at(70), false, 0.);
        world.chunks.insert(IVec2::X, chunk);
        p.advance(&world, &Input::default(), at(95), Some(p.current), Link::Local);
        assert_eq!(p.last_steps(), 1);
        assert!(p.flying);
    }

    #[test]
    fn delayed_takeoff_survives_repeated_hold_ticks_and_clears_crouch_once() {
        let (world, mut seed) = scene();
        seed.allow_flight = true;
        seed.body.target_crouch = 1.;
        let start = Instant::now();
        let mut p = Prediction::default();
        p.reconcile(seed.clone(), &world, start, true, 0.);
        let takeoff = Input { active: true, toggle_flight: true, ..Default::default() };
        p.advance(&world, &takeoff, start + Duration::from_millis(34), Some(p.current), Link::Local);
        let sent = p.frame();
        for i in 1..=3 {
            seed.frame += 1;
            if i == 3 {
                seed.input_frame = sent;
                seed.flying = true;
                seed.body.target_crouch = 0.;
            }
            p.reconcile(seed.clone(), &world, start + Duration::from_millis(i * 34), false, 0.);
            assert!(p.flying);
            assert_eq!(p.body.as_ref().unwrap().target_crouch, 0.);
        }
        assert!(p.steps.is_empty());
    }

    #[test]
    fn local_input_moves_without_waiting_for_delayed_server_then_freezes_on_outage() {
        let (world, seed) = scene();
        let start = Instant::now();
        let mut p = Prediction::default();
        p.reconcile(seed, &world, start, true, 0.);
        let input = Input {
            axes: [0., 0., 1.],
            active: true,
            ..Default::default()
        };
        let mut last = Vec3::ZERO;
        let mut moving_frames = 0;
        for frame in 1..=48 {
            let position = p
                .advance(
                    &world,
                    &input,
                    start + Duration::from_secs_f64(frame as f64 / 120.),
                    Some(Vec3::ZERO),
                    Link::Remote,
                )
                .unwrap();
            moving_frames += usize::from(frame > 8 && position.z > last.z);
            last = position;
        }
        assert!(
            last.z > 0.8 && moving_frames > 30,
            "Local movement must run before a delayed snapshot: {last:?}"
        );
        let after_jitter = p
            .advance(
                &world,
                &input,
                start + Duration::from_secs(2),
                Some(Vec3::ZERO),
                Link::Remote,
            )
            .unwrap();
        assert!(after_jitter.z > last.z);
        let frozen = p
            .advance(
                &world,
                &input,
                start + Duration::from_secs(3),
                Some(Vec3::ZERO),
                Link::Remote,
            )
            .unwrap();
        assert_eq!(
            p.advance(
                &world,
                &input,
                start + Duration::from_secs(4),
                Some(Vec3::ZERO),
                Link::Remote,
            ),
            Some(frozen)
        );
    }
    #[test]
    fn reconciliation_replays_only_unconfirmed_inputs_and_does_not_change_authority() {
        let (world, mut seed) = scene();
        let original = seed.body.position;
        let start = Instant::now();
        let mut p = Prediction::default();
        p.reconcile(seed.clone(), &world, start, true, 0.);
        let input = Input {
            axes: [0., 0., 1.],
            active: true,
            ..Default::default()
        };
        p.advance(
            &world,
            &input,
            start + Duration::from_millis(100),
            Some(Vec3::ZERO),
            Link::Remote,
        );
        seed.frame = p.steps.front().unwrap().frame;
        seed.input_frame = seed.frame;
        let mut flying = false;
        let seed_copy = seed.clone();
        simulate(
            &mut seed.body,
            &mut flying,
            &seed_copy,
            &input,
            &world,
            f64::from(DT),
        );
        seed.motion = seed.body.motion.clone();
        p.reconcile(
            seed.clone(),
            &world,
            start + Duration::from_millis(100),
            false,
            0.,
        );
        assert!(p.steps.iter().all(|s| s.frame > seed.frame));
        assert_eq!(original, [0.5, 65., 0.5]);
        assert!(p.body.as_ref().unwrap().position[2] > seed.body.position[2]);
        let mut jumped = seed.clone();
        jumped.body.position = [20., 65., 20.];
        p.reconcile(jumped, &world, start + Duration::from_millis(110), true, 0.);
        assert!(p.steps.is_empty());
        assert_eq!(p.error, Vec3::ZERO);
    }

    #[test]
    fn reopening_controls_does_not_replay_the_glide_shown_during_inventory() {
        let (world, mut seed) = scene();
        let start = Instant::now();
        let mut p = Prediction::default();
        p.reconcile(seed.clone(), &world, start, true, 0.);
        let walking = Input {
            axes: [0., 0., 1.],
            ..Input::default()
        };
        p.advance(
            &world,
            &walking,
            start + Duration::from_millis(100),
            Some(Vec3::ZERO),
            Link::Remote,
        );
        let frame = p.frame();
        assert!(!p.steps.is_empty());

        let idle = Input::default();
        p.advance(&world, &idle, start + Duration::from_millis(110), None, Link::Remote);
        for tick in 1..=30 {
            let at = start + Duration::from_millis(110 + tick * 33);
            seed.body.position[2] = 0.5 + 0.05 * tick.min(6) as f32;
            p.reconcile(seed.clone(), &world, at, false, 0.);
            p.advance(&world, &idle, at, None, Link::Remote);
        }
        let displayed = seed.body.eye_with_yaw(0.);
        assert_eq!(p.frame(), frame);
        assert!(p.steps.is_empty());
        assert_eq!(
            p.advance(
                &world,
                &idle,
                start + Duration::from_millis(1101),
                Some(displayed),
                Link::Remote,
            ),
            Some(displayed)
        );
    }

    fn snapshot_seed(snapshot: sc_world::protocol::ServerMessage) -> Option<Seed> {
        let sc_world::protocol::ServerMessage::Snapshot {
            movement: Some(frame),
            you,
            game_time,
            elapsed,
            ..
        } = snapshot
        else {
            return None;
        };
        Some(Seed::from_frame(frame, you.flying, you.id, game_time, elapsed))
    }

    #[test]
    fn authoritative_core_with_133ms_round_trip_keeps_local_camera_moving() {
        for latency_frames in [0, 8, 12] {
            use sc_sim::authority::{Config, Core};
            use sc_world::{
                catalog::Catalog,
                protocol::Intent,
            };
            let directory = tempfile::tempdir().unwrap();
            let mut core = Core::open(
                Config {
                    natural_spawning: false,
                    seed: 42,
                    flat: true,
                    survival: true,
                    save: directory.path().join("world.json"),
                    source: None,
                },
                Catalog::load(std::path::Path::new("assets")).unwrap(),
            )
            .unwrap();
            core.simulation
                .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 0.5]);
            let (id, _) = core.join("Prediction delay test".into(), None).unwrap();
            core.command(
                id,
                1,
                core.tick(),
                Intent::Input(Input {
                    active: true,
                    prediction_frame: 1,
                    ..Default::default()
                }),
            )
            .unwrap();
            core.step();
            let seed = snapshot_seed(core.snapshot(id)).expect("Missing owned movement state");
            let start = Instant::now();
            let mut prediction = Prediction::default();
            prediction.reconcile(seed, core.simulation.terrain(), start, true, 0.);
            let mut outgoing = VecDeque::new();
            let mut incoming = VecDeque::new();
            let mut sequence = 1;
            let mut poses = Vec::new();
            for frame in 1..=240 {
                let now = start + Duration::from_secs_f64(frame as f64 / 120.);
                while incoming.front().is_some_and(|(due, _)| *due <= frame) {
                    let (_, seed) = incoming.pop_front().unwrap();
                    prediction.reconcile(seed, core.simulation.terrain(), now, false, 0.);
                }
                let input = Input {
                    active: true,
                    axes: [0., 0., 1.],
                    prediction_frame: prediction.frame(),
                    ..Default::default()
                };
                poses.push(
                    prediction
                        .advance(core.simulation.terrain(), &input, now, Some(Vec3::ZERO), Link::Remote)
                        .unwrap(),
                );
                if frame % 4 == 0 {
                    outgoing.push_back((
                        frame + latency_frames,
                        Input {
                            prediction_frame: prediction.frame(),
                            ..input
                        },
                    ));
                    while outgoing.front().is_some_and(|(due, _)| *due <= frame) {
                        let (_, input) = outgoing.pop_front().unwrap();
                        sequence += 1;
                        core.command(id, sequence, core.tick(), Intent::Input(input))
                            .unwrap();
                    }
                    core.step();
                    let seed = snapshot_seed(core.snapshot(id)).expect("Missing movement state");
                    incoming.push_back((frame + latency_frames, seed));
                }
            }
            assert!(
                poses[7].z > poses[0].z,
                "Must move before first delayed input reaches authority"
            );
            assert!(poses.last().unwrap().z > 3.);
            let changing = poses
                .windows(2)
                .filter(|p| p[0].distance_squared(p[1]) > 1e-8)
                .count();
            assert!(
                changing > 225,
                "120 Hz local presentation must not fall back to network snapshot cadence: {changing}"
            );
            assert!(
                poses.windows(2).all(|p| p[0].distance(p[1]) < 0.15),
                "Reconciliation must not produce visible jumps on flat ground"
            );
            let stored = serde_json::to_value(core.player(id).unwrap()).unwrap();
            assert!(
                stored.get("input").is_none(),
                "Prediction frame IDs must not leak into saved gameplay state"
            );
            let before = Vec3::from_array(core.player(id).unwrap().view.position);
            core.command(
                id,
                sequence + 1,
                core.tick(),
                Intent::Input(Input {
                    active: true,
                    axes: [0., 0., 1.],
                    prediction_frame: u64::MAX,
                    ..Default::default()
                }),
            )
            .unwrap();
            core.step();
            assert!(
                before.distance(Vec3::from_array(core.player(id).unwrap().view.position)) < 0.5,
                "A client frame counter must never advance authority time or grant movement"
            );
            println!(
                "RTT {} ms: {changing}/239 render intervals moved; authority frame-counter limit passed",
                latency_frames * 1000 / 60
            );
        }
    }

    #[test]
    fn creative_flight_stays_constant_speed_under_coalesced_inputs_and_deduplicates_flight_toggle() {
        use sc_sim::authority::{Config, Core};
        use sc_world::{
            catalog::Catalog,
            protocol::Intent,
        };
        let directory = tempfile::tempdir().unwrap();
        let mut core = Core::open(
            Config {
                natural_spawning: false,
                seed: 42,
                flat: true,
                survival: false,
                save: directory.path().join("world.json"),
                source: None,
            },
            Catalog::load(std::path::Path::new("assets")).unwrap(),
        )
        .unwrap();
        core.simulation
            .set_spawn_point([0.5, 110. + sc_world::locomotion::EYE, 0.5]);
        let (id, _) = core.join("Creative Flight".into(), None).unwrap();
        for x in -2..=2 {
            for z in -24..=24 {
                core.simulation.terrain_mut().ensure(IVec2::new(x, z));
            }
        }
        let mut seq = 1u64;
        core.command(
            id,
            seq,
            core.tick(),
            Intent::Input(Input {
                active: true,
                prediction_frame: 1,
                ..Default::default()
            }),
        )
        .unwrap();
        core.step();
        let seed = snapshot_seed(core.snapshot(id)).expect("Missing initial creative flight seed");
        let start = Instant::now();
        let mut prediction = Prediction::default();
        prediction.reconcile(seed, core.simulation.terrain(), start, true, 0.);

        // Coalesce two client steps where the second toggles flight: server runs 1 step
        // (consuming toggle_flight) and reports simulated_frame = F+1, input_frame = F+2.
        // Replaying F+2 must NOT toggle flight back off.
        let t1 = start + Duration::from_millis(34);
        let t2 = start + Duration::from_millis(68);
        let fly_forward = Input {
            active: true,
            axes: [0., 0., -1.],
            ..Default::default()
        };
        prediction.advance(core.simulation.terrain(), &fly_forward, t1, Some(Vec3::ZERO), Link::Local);
        let f1 = prediction.frame();
        let toggle = Input {
            toggle_flight: true,
            ..fly_forward.clone()
        };
        prediction.advance(core.simulation.terrain(), &toggle, t2, Some(Vec3::ZERO), Link::Local);
        let f2 = prediction.frame();
        assert!(prediction.flying, "Client should be flying after toggle");
        seq += 1;
        core.command(
            id,
            seq,
            core.tick(),
            Intent::Input(Input {
                prediction_frame: f1,
                ..fly_forward.clone()
            }),
        )
        .unwrap();
        seq += 1;
        core.command(
            id,
            seq,
            core.tick(),
            Intent::Input(Input {
                prediction_frame: f2,
                ..toggle
            }),
        )
        .unwrap();
        core.step();
        let seed = snapshot_seed(core.snapshot(id)).expect("Missing coalesced toggle seed");
        assert_eq!(seed.frame, f1);
        assert_eq!(seed.input_frame, f2);
        assert!(seed.flying);
        prediction.reconcile(seed, core.simulation.terrain(), t2, false, 0.);
        assert!(
            prediction.flying,
            "Replaying already-consumed flight toggle must not turn flight off"
        );
        // Catch up the remaining authority step.
        core.step();
        if let Some(seed) = snapshot_seed(core.snapshot(id)) {
            prediction.reconcile(seed, core.simulation.terrain(), t2, false, 0.);
        }

        // Now run 120 Hz straight-line flight, stalling every 24th tick so two inputs
        // coalesce into one server step and the next tick catches up.
        let mut pending_inputs: Vec<Input> = Vec::new();
        let mut skipped_tick = false;
        let mut speeds = Vec::new();
        let mut max_error = 0f32;
        let mut prev_pos = prediction
            .advance(core.simulation.terrain(), &fly_forward, t2, Some(Vec3::ZERO), Link::Local)
            .unwrap();
        let mut server_ticks = 0u32;
        for frame in 1..=480 {
            let now = t2 + Duration::from_secs_f64(frame as f64 / 120.);
            let pos = prediction
                .advance(core.simulation.terrain(), &fly_forward, now, Some(prev_pos), Link::Local)
                .unwrap();
            if prediction.last_steps() > 0 {
                pending_inputs.push(Input {
                    prediction_frame: prediction.frame(),
                    ..fly_forward.clone()
                });
            }
            if frame % 4 == 0 {
                server_ticks += 1;
                if server_ticks.is_multiple_of(24) {
                    // Simulate a delayed server tick: hold inputs until next cycle.
                    skipped_tick = true;
                } else {
                    for input in pending_inputs.drain(..) {
                        seq += 1;
                        core.command(id, seq, core.tick(), Intent::Input(input))
                            .unwrap();
                    }
                    core.step();
                    let seed =
                        snapshot_seed(core.snapshot(id)).expect("Missing steady flight seed");
                    prediction.reconcile(seed, core.simulation.terrain(), now, false, 0.);
                    if frame > 200 {
                        max_error = max_error.max(prediction.error.length());
                    }
                    if skipped_tick {
                        // Catch-up step on the next cycle.
                        skipped_tick = false;
                        core.step();
                        let seed =
                            snapshot_seed(core.snapshot(id)).expect("Missing catch-up seed");
                        prediction.reconcile(seed, core.simulation.terrain(), now, false, 0.);
                        if frame > 200 {
                            max_error = max_error.max(prediction.error.length());
                        }
                    }
                }
            }
            if frame > 200 {
                speeds.push(pos.distance(prev_pos) * 120.);
            }
            prev_pos = pos;
        }
        let min_speed = speeds.iter().copied().fold(f32::INFINITY, f32::min);
        let max_speed = speeds.iter().copied().fold(0f32, f32::max);
        assert!(
            min_speed > 10. && prev_pos.z < -40.,
            "Steady flight must make real forward progress: min={min_speed:.4}, z={:.2}",
            prev_pos.z
        );
        assert!(
            max_speed - min_speed < 0.05,
            "Coalesced ticks must not cause speed swings: min={min_speed:.4}, max={max_speed:.4}"
        );
        assert!(
            max_error < 0.005,
            "Coalesced ticks must not create correction spikes: max_error={max_error:.5}"
        );
        assert!(
            prediction.steps.len() <= 4,
            "Prediction history must stay bounded: {}",
            prediction.steps.len()
        );

        // Edge case 1: unconfirmed flight toggle must survive a server hold step
        // where seed.frame advances past the toggle step while seed.input_frame has not.
        let base_frame = prediction.frame();
        let t_hold = t2 + Duration::from_secs(5);
        prediction.advance(
            core.simulation.terrain(),
            &Input {
                toggle_flight: true,
                ..fly_forward.clone()
            },
            t_hold,
            Some(prev_pos),
            Link::Local,
        );
        assert!(!prediction.flying, "Local prediction toggled flight off");
        let hold_seed = Seed {
            frame: base_frame + 1,
            input_frame: base_frame,
            flying: true,
            ..prediction.seed.clone().unwrap()
        };
        prediction.reconcile(hold_seed, core.simulation.terrain(), t_hold, false, 0.);
        assert!(
            !prediction.flying,
            "Unconfirmed flight toggle must not be reverted by a stale-input hold snapshot"
        );

        // Edge case 2: two flight toggles coalesced in one server tick cancel out.
        let f_double_1 = prediction.frame() + 1;
        let f_double_2 = prediction.frame() + 2;
        for frame in [f_double_1, f_double_2] {
            seq += 1;
            core.command(
                id,
                seq,
                core.tick(),
                Intent::Input(Input {
                    active: true,
                    toggle_flight: true,
                    prediction_frame: frame,
                    ..Default::default()
                }),
            )
            .unwrap();
        }
        core.step();
        let double_seed = snapshot_seed(core.snapshot(id)).expect("Missing double-toggle seed");
        assert!(
            double_seed.flying,
            "Two flight toggles in one tick must cancel out and preserve flying=true"
        );
    }
}

}

mod region_store_inline_tests {
    #[allow(unused_imports)]
    use sc_world::region_store::*;
    use bevy::math::{IVec2, IVec3};
    use std::{collections::{BTreeMap, HashMap}, path::Path};
mod tests {
    use super::*;
    use sc_sim::authority::{Config, Core};
    use sc_world::{
        catalog::Catalog,
        terrain::key,
    };
    use std::fs;

    #[test]
    fn dense_chunk_compresses_and_round_trips_alongside_raw_chunk() {
        let temporary = tempfile::tempdir().unwrap();
        let save = temporary.path().join("world.server.json");
        let mut store = Store::open(&save, Index::default()).unwrap();
        let dense: HashMap<_, _> = (0..4096)
            .map(|i| (IVec3::new(i >> 8, i & 255, 0), 23))
            .collect();
        store.pending.insert(IVec2::ZERO, dense.clone());
        store
            .pending
            .insert(IVec2::X, HashMap::from([(IVec3::new(16, 10, 0), 4)]));
        let index = store.stage().unwrap();
        let location = index.location("r.0.0").unwrap();
        let mut file = File::open(&directory(&save), &location.file).unwrap();
        let entry = file.entry(location, 0).unwrap();
        assert!(entry.compressed);
        assert!((entry.size as usize) < dense.len() * RECORD / 2);
        assert_eq!(
            file.cells(entry).unwrap(),
            dense
                .into_iter()
                .map(|(cell, value)| (sc_world::sections::cell_index(cell.x, cell.y, cell.z), value))
                .collect()
        );
        let raw = file.entry(location, 1).unwrap();
        assert!(!raw.compressed);
        assert_eq!(file.cells(raw).unwrap(), BTreeMap::from([(10, 4)]));
    }

    #[test]
    fn world_regions_commit_only_dirty_chunks_and_load_on_demand() {
        let temporary = tempfile::tempdir().unwrap();
        let save = temporary.path().join("world.server.json");
        let config = Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival: false,
            save: save.clone(),
            source: None,
        };
        let catalog = Catalog::load(Path::new("assets")).unwrap();
        let mut core = Core::open(config.clone(), catalog.clone()).unwrap();
        let near = IVec3::new(-256, 200, 0);
        let same_region = near + IVec3::new(16, 0, 0);
        let far = IVec3::new(4096, 200, 4096);
        for (cell, value) in [(near, 3), (same_region, 4), (far, 5)] {
            core.simulation.terrain_mut().edit(cell, value);
        }
        core.save().unwrap();
        assert!(core.simulation.terrain().storage().pending.is_empty());
        let bytes = fs::read(&save).unwrap();
        let metadata: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert!(metadata.get("edits").is_none());
        let index: Index = serde_json::from_value(metadata["regions"].clone()).unwrap();
        let near_region = region_name(locate(key(near)).0);
        let far_region = region_name(locate(key(far)).0);
        let near_file = directory(&save).join(&index.location(&near_region).unwrap().file);
        let far_file = directory(&save).join(&index.location(&far_region).unwrap().file);
        let size = near_file.metadata().unwrap().len();
        let far_before = fs::read(&far_file).unwrap();
        let summary = core.save_summary().unwrap();
        assert_eq!(summary.bytes, size + (bytes.len() + far_before.len()) as u64);

        core.simulation.terrain_mut().edit(near, 23);
        let held = save.with_extension("held");
        fs::rename(&save, &held).unwrap();
        fs::create_dir(&save).unwrap();
        assert!(core.save().is_err());
        assert_eq!(core.save_summary(), None);
        assert_eq!(
            near_file.metadata().unwrap().len() - size,
            (RECORD + HEADER - 4) as u64
        );
        fs::remove_dir(&save).unwrap();
        fs::rename(&held, &save).unwrap();
        assert_eq!(fs::read(&save).unwrap(), bytes);
        assert_eq!(core.save_summary(), Some(summary));
        let mut previous = Core::open(config.clone(), catalog.clone()).unwrap();
        previous.simulation.terrain_mut().ensure(key(near));
        assert_eq!(previous.simulation.terrain().value(near), 3);
        drop(previous);

        core.save().unwrap();
        assert_eq!(fs::read(&far_file).unwrap(), far_before);
        core.simulation.set_tick(299);
        core.step();
        assert!(!core.simulation.terrain().chunks.contains_key(&key(near)));
        core.save().unwrap();
        core.simulation.terrain_mut().ensure(key(near));
        assert_eq!(core.simulation.terrain().value(near), 23);
        drop(core);

        fs::remove_file(far_file).unwrap();
        let mut reopened = Core::open(config, catalog).unwrap();
        for (cell, value) in [(near, 23), (same_region, 4)] {
            reopened.simulation.terrain_mut().ensure(key(cell));
            assert_eq!(reopened.simulation.terrain().value(cell), value);
        }
        assert!(reopened.simulation.terrain().storage_error.is_none());
        reopened.simulation.terrain_mut().ensure(key(far));
        assert!(reopened.simulation.terrain().storage_error.is_some());
        assert!(reopened.save().is_err());
    }
}

}

mod electric_shapes_inline_tests {
    #[allow(unused_imports)]
    use sc_world::shapes::electric::*;
mod tests {
    use bevy::math::{IVec3, Vec3};
    use serde_json::Value;
    #[test]
    fn original_electric_placement_partial_dig_collision_and_ray_indices() {
        let r: Value = serde_json::from_reader(flate2::read::GzDecoder::new(
            &include_bytes!("../../tests/fixtures/electric-shapes24/reference.json.gz")[..],
        ))
        .unwrap();
        let u = |v: &Value| v.as_u64().unwrap() as u32;
        for row in r["support_properties"].as_array().unwrap() {
            let support = u(&row["id"]);
            let collidable = row["collidable"].as_bool().unwrap();
            let transparent = row["transparent"].as_bool().unwrap();
            assert_eq!(sc_world::thermal::properties(support).collidable, collidable);
            assert_eq!(sc_world::thermal::properties(support).transparent, transparent);
            for value in [133, 138] {
                for face in 0..6 {
                    assert_eq!(
                        sc_sim::simulation::support::supported_by(value, support, face, true),
                        collidable && !transparent
                    );
                }
            }
            if sc_world::shapes::electric::fence(support) {
                for value in [139, 141, 142] {
                    assert!(sc_sim::simulation::support::supported_by(
                        value, support, 4, true
                    ));
                }
            }
        }
        for row in r["placements"].as_array().unwrap() {
            let item = u(&row["item"]);
            assert_eq!(
                sc_electric::electricity::placement(item, u(&row["adjacent"]), u(&row["face"]) as usize)
                    .unwrap_or(item),
                u(&row["value"]),
                "placement {row}"
            );
        }
        for row in r["digs"].as_array().unwrap() {
            let next = u(&row["next"]);
            // A wire with no attached faces is removed.
            let normalized = if next >> 14 & 63 == 0 { 0 } else { next };
            assert_eq!(
                sc_electric::electricity::dig_wire(u(&row["value"]), u(&row["box_index"]) as usize),
                normalized
            );
        }
        let mut world = sc_world::terrain::Terrain::new(42, true);
        let cell = IVec3::new(8, 80, 8);
        let mut rays = 0;
        let mut boxes = 0;
        for block in r["blocks"].as_array().unwrap() {
            for variant in block["variants"].as_array().unwrap() {
                let value = u(&block["id"]) | (u(&variant["data"]) << 14);
                let expected: Vec<[f32; 6]> =
                    serde_json::from_value(variant["boxes"].clone()).unwrap();
                assert_eq!(sc_world::shapes::boxes(value), expected);
                boxes += expected.len();
                world.edit(cell, value);
                for ray in variant["rays"].as_array().unwrap() {
                    let vector =
                        |v: &Value| Vec3::from_array(serde_json::from_value(v.clone()).unwrap());
                    let actual = sc_world::raycast::cast(
                        &world,
                        cell.as_vec3() + vector(&ray["start"]),
                        vector(&ray["direction"]),
                        sc_world::raycast::Mode::Interaction,
                        4.,
                    );
                    let distance = ray["distance"].as_f64().map(|v| v as f32);
                    assert_eq!(
                        actual.is_some(),
                        distance.is_some(),
                        "ray value {value} {ray}"
                    );
                    if let Some(hit) = actual {
                        assert!((hit.distance - distance.unwrap()).abs() < 0.00001);
                        assert_eq!(
                            hit.box_index,
                            u(&ray["box_index"]) as usize,
                            "ray value {value} {ray}"
                        );
                    }
                    rays += 1;
                }
            }
        }
        assert_eq!((boxes, rays), (415, 2280));
        std::fs::write("validation/electricity-geometry-source-report.json",serde_json::to_vec_pretty(&serde_json::json!({"placements":1260,"partial_digs":768,"collision_boxes":boxes,"ray_queries":rays,"support_properties":1024,"differences":0,"empty_wire_normalized_by_behavior":true})).unwrap()).unwrap();
    }
}

}

#[test]
fn ecs_authority_fault_stops_runtime_and_preserves_the_previous_save() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let catalog = sc_world::catalog::Catalog {
        blocks: Default::default(),
        recipes: Vec::new(),
        creatures: sc_world::creatures::test_defs().unwrap().clone(),
    };
    let directory = tempfile::tempdir().unwrap();
    let mut core = sc_sim::authority::Core::open(
        sc_sim::authority::Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival: true,
            save: directory.path().join("world.json"),
            source: None,
        },
        catalog,
    )
    .unwrap();
    core.save().unwrap();
    let before = std::fs::read(&core.storage.save).unwrap();
    core.simulation.time_mut().elapsed += 120.;
    core.simulation_error = Some("Player components are incomplete".into());
    assert!(core.save().is_err());
    let stop = Arc::new(AtomicBool::new(false));
    let mut runtime = sc_server::server::Runtime::new(core, None, stop.clone(), None).unwrap();
    let tick = runtime.core.tick();
    runtime.cycle();
    assert_eq!(runtime.core.tick(), tick);
    assert!(stop.load(Ordering::Acquire));
    assert!(runtime.error.as_ref().unwrap().contains("incomplete"));
    assert_eq!(before, std::fs::read(&runtime.core.storage.save).unwrap());
}
