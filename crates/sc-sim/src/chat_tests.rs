use super::*;
use sc_world::server_management::{mask_token, normalize_token};

fn open_core(dir: &tempfile::TempDir) -> Core {
    Core::open(
        Config {
            seed: 42,
            flat: true,
            survival: true,
            natural_spawning: false,
            save: dir.path().join("chat-test.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap()
}

#[test]
fn chat_global_whisper_limits_and_dead_sleep_access() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open_core(&dir);
    let (alice, alice_token) = core.join("Alice One".into(), None).unwrap();
    let (bob, _) = core.join("Bob".into(), None).unwrap();
    let (carol, _) = core.join("Carol".into(), None).unwrap();

    // Global broadcast delivers to everyone including sender.
    core.send_chat(alice, None, "hello all".into()).unwrap();
    let out = core.simulation.drain_outbox();
    assert_eq!(out.len(), 3);
    assert!(out.iter().any(|(id, m)| *id == alice
        && matches!(m, ServerMessage::Chat { scope: ChatScope::Global, text, .. } if text == "hello all")));

    // Whisper delivers only to sender and matched target (case-insensitive Unicode, spaces).
    core.send_chat(alice, Some("bob".into()), "secret".into())
        .unwrap();
    let out = core.simulation.drain_outbox();
    let recipients: BTreeSet<_> = out.iter().map(|(id, _)| *id).collect();
    assert_eq!(recipients, BTreeSet::from([alice, bob]));
    assert!(!recipients.contains(&carol));
    assert_eq!(
        core.send_chat(alice, Some("alice one".into()), "self".into()),
        Err("chat:self_whisper".into())
    );
    // Burst of 3 exhausted above; next call hits rate limit then silent cooldown.
    assert_eq!(
        core.send_chat(alice, None, "spam1".into()),
        Err("chat:rate_limit".into())
    );
    assert_eq!(
        core.send_chat(alice, None, "spam2".into()),
        Err("chat:rate_limit_silent".into())
    );

    // Dead and sleeping players can still send Intent::Chat through command admission.
    core.disconnect(alice);
    assert_eq!(core.resume_player(&alice_token.to_ascii_uppercase()), Some(alice));
    core.join("Alice One".into(), Some(&alice_token)).unwrap();
    assert_eq!(
        core.send_chat(alice, None, "still cooled down".into()),
        Err("chat:rate_limit_silent".into())
    );
    let mut seq = 1;
    let tick = core.tick();
    core.command(
        bob,
        seq,
        tick,
        Intent::Chat {
            target: None,
            text: "awake msg".into(),
        },
    )
    .unwrap();
    seq += 1;
    core.configure_player(bob, |actor| actor.view.health = 0.);
    assert!(core
        .command(
            bob,
            seq,
            tick,
            Intent::Chat {
                target: None,
                text: "dead msg".into(),
            },
        )
        .is_ok());

    // Sleeping player can also send Intent::Chat through command admission.
    let elapsed = core.simulation.time().elapsed;
    core.configure_player(carol, |actor| {
        actor.sleep = Some(sc_world::sleep::State {
            start: Some(elapsed),
            manual: true,
            factor: 1.,
            ..Default::default()
        });
        actor.fatigue.get_or_insert_with(|| sc_world::sleep::Fatigue::new(0.5));
    });
    assert!(core
        .command(
            carol,
            1,
            tick,
            Intent::Chat {
                target: None,
                text: "sleep msg".into(),
            },
        )
        .is_ok());

    // Offline world_id stays consistent across reload and hosting identity reuse.
    let initial_id = core.world_id;
    assert!(core.online.is_none());
    core.save().unwrap();
    let mut reopened = open_core(&dir);
    assert_eq!(reopened.world_id, initial_id);
    assert!(reopened.online.is_none());
    let online_id = reopened.ensure_identity().unwrap().id;
    assert_eq!(online_id, initial_id);
    assert!(reopened.online_info(true).id == initial_id);

    // Remote inspection and management summaries stay token-free.
    let info_json = serde_json::to_string(&reopened.online_info(true)).unwrap();
    let chars_json = serde_json::to_string(&reopened.characters()).unwrap();
    assert!(!info_json.contains(&alice_token));
    assert!(!chars_json.contains(&alice_token));

    // Token normalization and masking.
    assert_eq!(
        normalize_token(&format!("  {}  ", alice_token.to_ascii_uppercase())),
        Some(alice_token.clone())
    );
    assert_eq!(normalize_token("short"), None);
    let masked = mask_token(&alice_token);
    assert_eq!(masked.len(), 12);
    assert!(masked.contains("****"));
    assert_eq!(mask_token(&"é".repeat(32)), "****");
}
