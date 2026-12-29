use super::*;
use sc_world::server_management::{mask_token, normalize_token};

fn open_core(dir: &tempfile::TempDir, survival: bool) -> Core {
    Core::open(
        Config {
            seed: 42,
            flat: true,
            survival,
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
    let mut core = open_core(&dir, true);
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
    let mut reopened = open_core(&dir, true);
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

#[test]
fn kit_requires_creative_and_an_exact_public_command() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open_core(&dir, true);
    let (id, _) = core.join("Alice".into(), None).unwrap();
    let before = core.player(id).unwrap().view.inventory.clone();
    assert_eq!(
        core.send_chat(id, None, "/kit gun".into()),
        Err("Action requires Creative mode".into())
    );
    assert_eq!(
        core.send_chat(id, None, "/kit gunkit".into()),
        Err("Action requires Creative mode".into())
    );
    assert_eq!(core.simulation.chests().count(), 0);
    assert_eq!(core.player(id).unwrap().view.inventory, &before);

    let mut core = open_core(&dir, false);
    let (id, _) = core.join("Alice".into(), None).unwrap();
    core.join("Bob".into(), None).unwrap();
    core.send_chat(id, Some("Bob".into()), "/kit gun".into())
        .unwrap();
    core.send_chat(id, None, "/kitchen".into()).unwrap();
    assert!(core.send_chat(id, None, "/kit gun extra".into()).is_err());
    assert_eq!(
        core.player(id).unwrap().view.inventory,
        &Inventory::creative()
    );
}

#[test]
fn kit_skips_missing_scope_but_requires_all_base_items() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open_core(&dir, false);
    let (id, _) = core.join("Alice".into(), None).unwrap();
    core.simulation
        .catalog_mut()
        .blocks
        .retain(|_, b| b.crafting != "sniperscope");
    core.configure_player(id, |actor| {
        actor.view.inventory.add_slot(5, 46, 1);
    });
    core.join("Bob".into(), None).unwrap();
    core.simulation.acknowledge_save();
    core.send_chat(id, None, "/kit gun".into()).unwrap();
    let out = core.simulation.drain_outbox();
    assert!(
        matches!(out.as_slice(), [(to, ServerMessage::Notification(text))]
        if *to == id && text.contains("sniperscope"))
    );
    assert!(core.simulation.save_requested());
    let inventory = core.player(id).unwrap().view.inventory;
    assert_eq!(inventory.item(4), Some(214 | 1 << 14));
    assert_eq!(inventory.item(5), Some(46));

    core.simulation.catalog_mut().blocks.remove(&214);
    core.configure_player(id, |actor| actor.view.inventory = Inventory::creative());
    core.simulation.acknowledge_save();
    for cmd in ["/kit unknown", "/kit gun"] {
        assert!(core.send_chat(id, None, cmd.into()).is_err());
    }
    assert_eq!(
        core.player(id).unwrap().view.inventory,
        &Inventory::creative()
    );
    assert!(!core.simulation.save_requested());
}

#[test]
fn gunkit_places_a_persistent_chest_without_touching_inventory() {
    crate::simulation::inventories::scope_tests::register_test_scope();
    let dir = tempfile::tempdir().unwrap();
    let mut core = open_core(&dir, false);
    let (id, _) = core.join("Alice".into(), None).unwrap();
    core.configure_player(id, |p| {
        p.view.position = [5.5, 80. + sc_world::locomotion::EYE, 5.5];
        p.body = None;
        p.view.yaw = 0.;
    });
    let front = IVec3::new(5, 80, 4);
    core.simulation.terrain_mut().ensure(key(front));
    let before = core.player(id).unwrap().view.inventory.clone();
    let revision = core.revision();
    core.simulation.drain_outbox();
    core.send_chat(id, None, "/kit gunkit".into()).unwrap();
    assert!(core.revision() > revision);
    assert_eq!(core.simulation.terrain().get(front), 45);
    let chest = core.simulation.chest(&front.to_array()).unwrap();
    assert!(chest.valid());
    let slots = chest.slots.clone();
    let mut totals = std::collections::BTreeMap::new();
    for s in slots.iter().filter(|s| s.count > 0) {
        let block = &core.simulation.catalog().blocks[&((s.value & 1023) as u16)];
        *totals.entry((block.crafting.as_str(), s.value >> 14)).or_insert(0) += s.count;
    }
    for &(item, count) in crate::kits::GUNKIT {
        let item = item.trim_end_matches('?');
        let (name, data) = item.split_once(':').unwrap_or((item, "0"));
        assert_eq!(totals.remove(&(name, data.parse().unwrap())), Some(count));
    }
    assert!(totals.is_empty());
    assert!(
        core.simulation
            .drain_outbox()
            .iter()
            .any(|(to, m)| *to == id
                && matches!(m,ServerMessage::Notification(msg) if msg.contains("gunkit")))
    );
    core.send_chat(id, None, "/kit gunkit".into()).unwrap();
    assert_eq!(core.simulation.chests().count(), 2);
    assert_eq!(core.player(id).unwrap().view.inventory, &before);
    core.save().unwrap();
    drop(core);
    let restored = open_core(&dir, false);
    assert_eq!(
        restored.simulation.chest(&front.to_array()).unwrap().slots,
        slots
    );
}

#[test]
fn gunkit_never_replaces_blocks_and_skips_an_unregistered_scope() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open_core(&dir, false);
    let (id, _) = core.join("Alice".into(), None).unwrap();
    core.simulation
        .catalog_mut()
        .blocks
        .retain(|_, b| b.crafting != "sniperscope");
    let player = core.player(id).unwrap();
    let feet = Vec3::from_array(player.view.position)
        .with_y(player.bounds(0.).0.y)
        .floor()
        .as_ivec3();
    for x in -1..=1 {
        for z in -1..=1 {
            if x != 0 || z != 0 {
                core.edit(feet + IVec3::new(x, 0, z), 3);
            }
        }
    }
    let revision = core.revision();
    assert!(core.send_chat(id, None, "/kit gunkit".into()).is_err());
    assert_eq!(core.revision(), revision);
    assert_eq!(core.simulation.chests().count(), 0);
    let free = feet + IVec3::X;
    core.edit(free, 0);
    core.edit(free + IVec3::Y, 0);
    core.send_chat(id, None, "/kit gunkit".into()).unwrap();
    let chest = core.simulation.chest(&free.to_array()).unwrap();
    assert!(chest.valid());
    assert!(chest.slots.iter().all(|s| s.value & 1023 != 264));
    assert!(
        core.simulation.drain_outbox().iter().any(
            |(_, m)| matches!(m,ServerMessage::Notification(msg) if msg.contains("sniperscope"))
        )
    );
}

#[test]
fn villager_is_simulated_and_saved_without_becoming_a_peer() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open_core(&dir, false);
    let (id, token) = core.join("Alice".into(), None).unwrap();
    core.send_chat(id, None, "/spawn villager".into()).unwrap();
    let bot = crate::simulation::villagers::FIRST_ID;
    let resident = core.player(bot).unwrap();
    assert!(matches!(resident.view.inventory.item(0).unwrap() & 1023, 191 | 212));
    assert_eq!(resident.view.inventory.slot(1).count, 10);
    assert!(resident.clothing.as_ref().unwrap().valid());
    assert_eq!(core.characters().len(), 1);
    assert_eq!(core.simulation.connected().len(), 1);
    assert!(matches!(core.snapshot(id), ServerMessage::Snapshot { others, .. }
        if others.len() == 1 && others[0].id == bot && others[0].name.ends_with(" (AI)")));
    assert!(core.command(bot, 1, core.tick(), Intent::Respawn).is_err());
    core.command(id, 1, core.tick(), Intent::Input(Input { active: true, ..Default::default() })).unwrap();
    core.step();
    assert_eq!(core.player(bot).unwrap().last_input, core.tick());
    core.disconnect(id);
    let time = core.simulation.time().elapsed;
    core.step();
    assert_eq!(core.simulation.time().elapsed, time);
    core.save().unwrap();
    let mut restored = open_core(&dir, false);
    restored.join("Alice".into(), Some(&token)).unwrap();
    assert_eq!(restored.join("Bob".into(), None).unwrap().0, 2);
    assert!(!restored.player(bot).unwrap().view.inventory.creative);
    restored.configure_player(bot, |a| a.view.health = 0.);
    restored.step();
    assert!(restored.player(bot).is_none());
}
