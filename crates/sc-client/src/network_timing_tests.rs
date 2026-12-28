use super::*;

#[test]
fn map_notifications_start_on_subscription_and_prioritize_unloads() {
    let mut client = Client::dormant();
    let mut world = Terrain::new(42, true);
    world.chunks.insert(IVec2::X, Chunk::empty());
    client.received_chunk(&world, IVec2::X, 1, false);
    assert_eq!(client.next_map_change(), None);
    client.watch_map_chunks(&world);
    assert_eq!(client.next_map_change(), Some(IVec2::X));
    client.received_chunk(&world, IVec2::Y, 2, false);
    client.retain_revisions(|key| *key == IVec2::Y);
    assert_eq!(client.next_map_change(), Some(IVec2::X));
    assert_eq!(client.next_map_change(), Some(IVec2::Y));
    assert_eq!(client.next_map_change(), None);
}

#[test]
fn read_only_requests_use_local_and_tcp_transports_without_a_gameplay_sequence() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    for tcp in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let core = sc_sim::authority::Core::open(
            sc_sim::authority::Config {
                natural_spawning: false,
                seed: 42,
                flat: true,
                survival: true,
                save: directory.path().join("world.server.json"),
                source: None,
            },
            sc_world::catalog::Catalog::load(Path::new("assets")).unwrap(),
        )
        .unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let mut thread = None;
        let (mut client, _) = if tcp {
            let runtime = sc_server::server::Runtime::new(
                core,
                Some("127.0.0.1:0".parse().unwrap()),
                stop.clone(),
                None,
            )
            .unwrap();
            let address = runtime.address().unwrap();
            thread = Some(std::thread::spawn(move || {
                sc_server::server::run(runtime, false)
            }));
            Client::remote(
                address,
                "RTT".into(),
                &directory.path().join("identity.json"),
            )
            .unwrap()
        } else {
            let (host, io, resume, local_mods) = sc_server::server::start_local(core, None).unwrap();
            Client::connect_local(host, io, Some(("Player".into(), false, String::new())), resume, local_mods).unwrap()
        };
        let sequence = client.sequence;
        let now = client.rtt.now();
        let nonce = client.rtt.probe(now).unwrap();
        client.io.as_mut().unwrap().probe(nonce).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let echo = loop {
            if let Some(echo) = client.io.as_mut().unwrap().take_echo() {
                break echo;
            }
            assert!(Instant::now() < deadline, "tcp={tcp}");
            std::thread::sleep(Duration::from_millis(1));
        };
        assert_eq!(echo.nonce, u64::from(nonce));
        // Neither transport needs a presentation frame to receive or timestamp Pong.
        std::thread::sleep(Duration::from_millis(40));
        client.rtt.receive(echo);
        let after = client.rtt.now();
        assert!(client.rtt.milliseconds(after).unwrap() + 35. < (after - now) * 1000.);
        assert_eq!(
            client.sequence, sequence,
            "Ping cannot become a gameplay command"
        );
        assert!(client.pending.is_empty());
        client.load_pause_statistics();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let response = client.io.as_mut().unwrap().receive().unwrap();
            if let Some(summary) = response.into_iter().find_map(|message| match message {
                ServerMessage::PauseStatistics { request: 1, summary, .. } => summary,
                _ => None,
            }) {
                assert_eq!(summary.lifetime.blocks_dug, 0);
                assert_eq!(summary.ranged, sc_world::weapon_aim::Statistics::default());
                break;
            }
            assert!(Instant::now() < deadline, "statistics on tcp={tcp}");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(client.sequence, sequence);
        client.shutdown().unwrap();
        stop.store(true, Ordering::Release);
        if let Some(thread) = thread {
            thread.join().unwrap().unwrap();
        }
    }
}

#[test]
fn remote_session_drains_a_burst_and_resumes_its_sequence_after_a_half_open_connection() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };

    let directory = tempfile::tempdir().unwrap();
    let core = sc_sim::authority::Core::open(
        sc_sim::authority::Config {
            natural_spawning: false,
            seed: 2,
            flat: true,
            survival: true,
            save: directory.path().join("world.server.json"),
            source: None,
        },
        sc_world::catalog::Catalog::load(Path::new("assets")).unwrap(),
    )
    .unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let runtime = sc_server::server::Runtime::new(
        core,
        Some("127.0.0.1:0".parse().unwrap()),
        stop.clone(),
        None,
    )
    .unwrap();
    let address = runtime.address().unwrap();
    let host = std::thread::spawn(move || sc_server::server::run(runtime, false));
    let (mut client, welcome) = Client::remote(
        address,
        "Weak link".into(),
        &directory.path().join("identity.json"),
    )
    .unwrap();
    let id = client.id;
    for _ in 0..300 {
        client
            .send(Intent::Input(Input {
                active: true,
                ..Default::default()
            }))
            .unwrap();
    }
    let acknowledged = client.sequence;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let mut confirmed = false;
        for message in client.io.as_mut().unwrap().receive().unwrap() {
            assert!(
                !matches!(message, ServerMessage::Result { accepted: false, .. }),
                "unexpected command rejection during burst: {message:?}"
            );
            if matches!(
                message,
                ServerMessage::Result { sequence, accepted: true, .. } if sequence == acknowledged
            ) || matches!(
                message,
                ServerMessage::Snapshot { you, .. } if you.acknowledged >= acknowledged
            ) {
                confirmed = true;
            }
        }
        if confirmed {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the server did not acknowledge the burst"
        );
        std::thread::sleep(Duration::from_millis(3));
    }

    // Retain the abandoned socket so the server must replace a stale peer,
    // not wait for the OS to deliver a FIN.
    let old_socket = client.io.take().unwrap();
    client.queue(Intent::Save);
    let mut game = Session::from_welcome(&welcome);
    game.resume();
    let locale = sc_i18n::i18n::I18n::new(Some("en-US"), None).unwrap();
    client.connection_lost(&mut game, &locale, "Lost transport".into());
    assert!(!client.connected && client.pending.is_empty());
    let deadline = Instant::now() + Duration::from_secs(12);
    let (mut restored, _) = loop {
        if let Some(result) = client.poll_reconnect() {
            break result.unwrap();
        }
        assert!(
            Instant::now() < deadline,
            "the reconnect worker did not recover the peer"
        );
        std::thread::sleep(Duration::from_millis(3));
    };
    drop(old_socket);
    assert_eq!((restored.id, restored.sequence), (id, acknowledged));
    assert!(restored.connected);
    restored.shutdown().unwrap();
    stop.store(true, Ordering::Release);
    host.join().unwrap().unwrap();
}

#[test]
fn moving_piston_packets_replace_shaft_and_colliders() {
    use moving_blocks::{Block, Kind};
    use sc_electric::piston::{PistonMode, head_value};
    let mut client = Client::dormant();
    let mut world = Terrain::new(42, true);
    let mut set = Set {
        id: 1,
        kind: Kind::Piston {
            base: [0, 70, 0],
            smoothness: [0., 0.5],
        },
        start: [0.01, 70., 0.],
        position: [1., 70., 0.],
        target: [3., 70., 0.],
        velocity: [5., 0., 0.],
        speed: 5.,
        acceleration: 0.,
        drag: 0.,
        blocks: vec![Block {
            offset: [0; 3],
            value: head_value(PistonMode::Pushing, 1, false),
        }],
    };
    for tick in 1..=2 {
        if tick == 2 {
            set.position[0] += 0.1;
            set.blocks.push(Block {
                offset: [-1, 0, 0],
                value: head_value(PistonMode::Pushing, 1, true),
            });
        }
        let packet = ServerMessage::MovingBlocks {
            tick,
            active: vec![set.clone()],
            settled: vec![],
        };
        let bytes = serde_json::to_vec(&packet).unwrap();
        let ServerMessage::MovingBlocks {
            tick,
            active,
            settled,
        } = serde_json::from_slice(&bytes).unwrap()
        else {
            panic!()
        };
        assert!(client.apply_moving(&mut world, tick, active, settled));
        assert_eq!(client.moving[0].blocks, set.blocks);
        assert_eq!(client.moving[0].kind, set.kind);
        assert_eq!(client.moving_tick, tick);
        let p = Vec3::new(0., 70., 0.);
        assert_eq!(
            world.moving.in_box(p, p + Vec3::ONE).count(),
            set.blocks.len()
        );
    }
    set.blocks.pop();
    assert!(!client.apply_moving(&mut world, 3, vec![set], vec![]));
    assert_eq!(client.moving_tick, 2);
    assert_eq!(client.moving[0].blocks.len(), 2);
}
