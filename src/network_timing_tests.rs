use super::*;
#[test]
fn measured_echo_uses_real_local_and_tcp_transports_without_gameplay_sequence() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    for tcp in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let core = crate::authority::Core::open(
            crate::authority::Config {
                natural_spawning: false,
                seed: 42,
                flat: true,
                survival: true,
                save: directory.path().join("world.server.json"),
                source: None,
            },
            crate::catalog::Catalog::load(Path::new("assets")).unwrap(),
        )
        .unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let mut thread = None;
        let (mut client, _) = if tcp {
            let runtime = crate::server::Runtime::new(
                core,
                Some("127.0.0.1:0".parse().unwrap()),
                stop.clone(),
                None,
            )
            .unwrap();
            let address = runtime.address().unwrap();
            thread = Some(std::thread::spawn(move || {
                crate::server::run(runtime, false)
            }));
            Client::remote(
                address,
                "RTT".into(),
                &directory.path().join("identity.json"),
            )
            .unwrap()
        } else {
            Client::local(core, None).unwrap()
        };
        let sequence = client.sequence;
        let now = client.rtt.now();
        let nonce = client.rtt.probe(now).unwrap();
        client
            .io
            .as_mut()
            .unwrap()
            .send(&ClientMessage::Ping { nonce })
            .unwrap();
        // The reader's delay belongs in measured round-trip time. No server clock
        // or fixed-tick duration is substituted for the actual monotonic clock.
        std::thread::sleep(Duration::from_millis(40));
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut echoed = false;
        while Instant::now() < deadline && !echoed {
            for message in client.io.as_mut().unwrap().receive().unwrap() {
                if let ServerMessage::Pong { nonce: received } = message {
                    assert_eq!(received, nonce);
                    let now = client.rtt.now();
                    client.rtt.receive(received, now);
                    echoed = true;
                }
            }
            if !echoed {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        assert!(echoed, "tcp={tcp}");
        assert!(client.rtt.milliseconds(client.rtt.now()).unwrap() >= 35.);
        assert_eq!(
            client.sequence, sequence,
            "Ping cannot become a gameplay command"
        );
        assert!(client.pending.is_empty());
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
    let core = Core::open(
        crate::authority::Config {
            natural_spawning: false,
            seed: 2,
            flat: true,
            survival: true,
            save: directory.path().join("world.server.json"),
            source: None,
        },
        crate::catalog::Catalog::load(Path::new("assets")).unwrap(),
    )
    .unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let runtime = crate::server::Runtime::new(
        core,
        Some("127.0.0.1:0".parse().unwrap()),
        stop.clone(),
        None,
    )
    .unwrap();
    let address = runtime.address().unwrap();
    let host = std::thread::spawn(move || crate::server::run(runtime, false));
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
        if client.io.as_mut().unwrap().receive().unwrap().iter().any(|message| {
            matches!(message, ServerMessage::Result { sequence, accepted: true, .. } if *sequence == acknowledged)
        }) {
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
    let locale = crate::i18n::I18n::new(Some("en-US"), None).unwrap();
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
