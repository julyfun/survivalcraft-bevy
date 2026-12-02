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
                legacy: None,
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
