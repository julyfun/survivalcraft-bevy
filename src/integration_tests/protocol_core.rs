use sc_sim::authority::{Config, Core};
use sc_world::{
    catalog::Catalog,
    protocol::*,
    protocol_core::{self, Action, View},
    weapon_editor::{Instruction, instruction},
};
use std::path::Path;

fn world(dir: &Path) -> Core {
    terrain_world(dir, true)
}

fn terrain_world(dir: &Path, flat: bool) -> Core {
    Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat,
            survival: true,
            save: dir.join("world.server.json"),
            source: None,
        },
        Catalog::load(Path::new("assets")).unwrap(),
    )
    .unwrap()
}

fn snapshot(core: &Core, id: PlayerId) -> View {
    let ServerMessage::Snapshot { protocols, .. } = core.snapshot(id) else {
        panic!("missing player")
    };
    protocols
}

fn input(selected: u8) -> Intent {
    Intent::Input(Input {
        active: true,
        selected,
        pitch: -0.65,
        ..Default::default()
    })
}

#[test]
fn village_protocols_follow_world_rules_and_enable_quick_reload() {
    use bevy::math::{IVec2, Vec3};
    use sc_world::{generation::settlement, world_browser::PlayerOption};
    let dir = tempfile::tempdir().unwrap();
    let mut core = terrain_world(dir.path(), false);
    let (id, token) = core.join("Alice".into(), None).unwrap();
    let site = settlement::site(core.simulation.terrain().geography(), 42, IVec2::new(1, 2));
    assert!(site.accepted());
    let eye = [
        site.x as f32 + 3.5,
        site.y as f32 + 5.,
        site.z as f32 + 0.5,
    ];
    core.local_chunk(IVec2::new(site.x, site.z) >> 4);
    core.configure_player(id, |p| {
        p.view.position = eye;
        p.body = None;
        let bag = &mut p.view.inventory;
        *bag = Default::default();
        for (i, v) in [212, 109, 205, 214].into_iter().enumerate() {
            assert!(bag.add_slot(i, v, 1));
        }
    });
    assert!(snapshot(&core, id).cabinets.is_empty());
    let mut form = sc_world::world_browser::Settings::from_rules(&core.rules(), "42".into());
    assert!(PlayerOption::VillageProtocols.toggle(&mut form));
    core.simulation
        .set_world_rules(Some(form.rules().unwrap()))
        .unwrap();
    let space = snapshot(&core, id).cabinets[0];
    assert!(space.village && space.covers(eye.into()));
    assert_eq!((space.cell[0], space.cell[2]), (site.x, site.z));
    for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
        let edge = space.center() + axis * space.half();
        assert!(space.covers(edge - axis * 0.1));
        assert!(!space.covers(edge + axis * 0.1));
    }
    assert!(!space.accessible(id, eye.into()));
    core.command(id, 1, 0, input(0)).unwrap();
    core.command(
        id,
        2,
        0,
        Intent::ProtocolCore(Action::Reload {
            slot: 0,
            weapon: 212,
        }),
    )
    .unwrap();
    for _ in 0..protocol_core::RELOAD_TICKS {
        core.step();
    }
    assert_eq!(
        instruction(core.player(id).unwrap().view.inventory.slot(0).value),
        Instruction::Ready
    );
    core.save().unwrap();
    drop(core);
    let mut core = terrain_world(dir.path(), false);
    let (id, _) = core.join("Alice".into(), Some(&token)).unwrap();
    assert_eq!(snapshot(&core, id).cabinets, [space]);
    assert!(PlayerOption::VillageProtocols.toggle(&mut form));
    core.simulation
        .set_world_rules(Some(form.rules().unwrap()))
        .unwrap();
    assert!(snapshot(&core, id).cabinets.is_empty());
}

#[test]
fn cabinet_save_and_permissions() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = world(dir.path());
    let (owner, token) = core.join("Alice".into(), None).unwrap();
    let (other, _) = core.join("Bob".into(), None).unwrap();
    core.command(owner, 1, 0, input(0)).unwrap();
    core.step();
    core.command(owner, 2, 1, Intent::ProtocolCore(Action::Place))
        .unwrap();
    let cabinet = snapshot(&core, owner).cabinets[0];
    let toggle = Intent::ProtocolCore(Action::Enable(cabinet.cell, false));
    assert!(core.command(other, 1, 1, toggle.clone()).is_err());
    core.command(owner, 3, 1, toggle).unwrap();
    assert!(!snapshot(&core, other).cabinets[0].enabled);
    for (seq, axis, size) in [
        (4, 3, 16),
        (5, 0, 8),
        (6, 1, 48),
        (7, 0, 2048),
        (8, 0, 1024),
    ] {
        let result = core.command(
            owner,
            seq,
            1,
            Intent::ProtocolCore(Action::Resize(cabinet.cell, axis, size)),
        );
        assert_eq!(result.is_ok(), seq == 8);
    }
    core.configure_player(other, |p| {
        p.view.position[0] += 500.;
        p.body = None;
    });
    assert_eq!(snapshot(&core, other).cabinets[0].size, [1024, 16, 16]);
    core.save().unwrap();
    drop(core);
    let mut core = world(dir.path());
    let (id, _) = core.join("Alice".into(), Some(&token)).unwrap();
    let loaded = snapshot(&core, id).cabinets[0];
    assert_eq!(loaded.cell, cabinet.cell);
    assert!(!loaded.enabled);
    assert_eq!(loaded.size, [1024, 16, 16]);
    core.command(
        id,
        core.player(id).unwrap().view.acknowledged + 1,
        core.tick(),
        Intent::ProtocolCore(Action::Remove(loaded.cell)),
    )
    .unwrap();
    assert!(snapshot(&core, id).cabinets.is_empty());
}

#[test]
fn shared_range_changes_cancel_loading_without_charging_materials() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = world(dir.path());
    core.start_protocol_range().unwrap();
    let (alice, _) = core.join("Alice".into(), None).unwrap();
    let (bob, _) = core.join("Bob".into(), None).unwrap();
    let reload = Intent::ProtocolCore(Action::Reload {
        slot: 0,
        weapon: 212,
    });
    core.command(alice, 1, 0, input(0)).unwrap();
    core.command(alice, 2, 0, reload.clone()).unwrap();
    core.step();
    let cell = snapshot(&core, bob).cabinets[0].cell;
    core.command(bob, 1, 1, Intent::ProtocolCore(Action::Enable(cell, false)))
        .unwrap();
    core.step();
    assert!(snapshot(&core, alice).loading.is_empty());
    assert!(core.command(alice, 3, 2, reload.clone()).is_err());
    core.command(bob, 2, 2, Intent::ProtocolCore(Action::Enable(cell, true)))
        .unwrap();
    core.command(bob, 3, 2, Intent::ProtocolCore(Action::Resize(cell, 2, 32)))
        .unwrap();
    core.configure_player(alice, |p| {
        p.view.position[2] = cell[2] as f32 + 12.;
        p.body = None;
    });
    core.command(alice, 4, 2, reload.clone()).unwrap();
    core.command(bob, 4, 2, Intent::ProtocolCore(Action::Resize(cell, 2, 16)))
        .unwrap();
    core.step();
    assert!(snapshot(&core, alice).loading.is_empty());
    assert!(core.command(alice, 5, 3, reload).is_err());
    let bag = core.player(alice).unwrap().view.inventory;
    for item in [109, 205, 214] {
        assert_eq!(bag.count(item), 24);
    }
}

#[test]
fn reload_uses_first_compatible_hotbar_then_backpack_stack() {
    use sc_world::inventory::{HOT_SLOTS, Inventory};
    let mut bag = Inventory::default();
    let bullet = 214;
    let alternate = 214 | (1 << 14);
    assert!(bag.add_slot(0, 212 | (2 << 14), 1));
    assert!(bag.add_slot(1, 192, 1));
    assert!(bag.add_slot(2, alternate, 1));
    assert!(bag.add_slot(3, bullet, 1));
    assert!(bag.add_slot(HOT_SLOTS, bullet, 1));
    assert!(bag.add_slot(HOT_SLOTS + 1, alternate, 1));
    let source = |bag: &Inventory| protocol_core::plan(bag, bag.slot(0)).unwrap().sources;
    assert_eq!(source(&bag), [2]);
    bag.remove_slot(2, 1);
    assert_eq!(source(&bag), [3]);
    bag.visible = 3;
    assert_eq!(source(&bag), [HOT_SLOTS]);
    bag.remove_slot(HOT_SLOTS, 1);
    assert_eq!(source(&bag), [HOT_SLOTS + 1]);
}

#[test]
fn quick_load_and_cancellation() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = world(dir.path());
    core.start_protocol_range().unwrap();
    let (id, _) = core.join("Alice".into(), None).unwrap();
    let bag = core.player(id).unwrap().view.inventory;
    let partial = bag.slot(3);
    let load = protocol_core::plan(bag, partial).unwrap();
    assert_eq!(load.sources.len(), 2);
    let mut missing = bag.clone();
    let wad = missing.slots.iter().position(|s| s.value == 205).unwrap();
    missing.remove_slot(wad, 24);
    assert_eq!(
        protocol_core::plan(&missing, partial),
        Err(Instruction::LoadWad)
    );
    for (weapon, expected) in [(1, 192 | (5 << 14)), (2, 192)] {
        let load = protocol_core::plan(bag, bag.slot(weapon)).unwrap();
        assert_eq!(bag.item(load.sources[0]), Some(expected));
    }
    let reload = Intent::ProtocolCore(Action::Reload {
        slot: 3,
        weapon: partial.value,
    });
    core.command(id, 1, 0, input(3)).unwrap();
    core.command(id, 2, 0, reload.clone()).unwrap();
    for _ in 0..8 {
        core.step()
    }
    assert!(snapshot(&core, id).progress(id).is_some());
    core.command(id, 3, 8, input(0)).unwrap();
    core.step();
    assert_eq!(snapshot(&core, id).progress(id), None);
    assert_eq!(core.player(id).unwrap().view.inventory.count(205), 24);
    let clicks = |core: &Core| {
        core.simulation.outbox().iter().filter(|(player, msg)| {
            *player == id && matches!(msg, ServerMessage::MaterialSound(s) if s.name == "Audio/HammerCock")
        }).count()
    };
    assert_eq!(clicks(&core), 0);
    core.command(id, 4, 9, input(3)).unwrap();
    core.command(id, 5, 9, reload).unwrap();
    for _ in 1..protocol_core::RELOAD_TICKS {
        core.step()
    }
    assert_eq!(clicks(&core), 0);
    assert_eq!(core.player(id).unwrap().view.inventory.slot(3), partial);
    core.step();
    let bag = core.player(id).unwrap().view.inventory;
    assert_eq!(bag.count(205), 23);
    assert_eq!(bag.count(109), 24);
    assert_eq!(instruction(bag.slot(3).value), Instruction::Ready);
    core.step();
    assert_eq!(clicks(&core), 1);
}

#[test]
fn local_and_network_clients_reload_independently() {
    use sc_server::server::Runtime;
    use sc_transport::transport::ClientIo;
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };
    let dir = tempfile::tempdir().unwrap();
    let mut core = world(dir.path());
    core.start_protocol_range().unwrap();
    let mut server = Runtime::new(
        core,
        Some("127.0.0.1:0".parse().unwrap()),
        Arc::default(),
        None,
    )
    .unwrap();
    let mut peers = [
        server.attach_local(),
        ClientIo::connect(server.address().unwrap()).unwrap(),
    ];
    for (io, name) in peers.iter_mut().zip(["Alice", "Bob"]) {
        io.send(&ClientMessage::Hello {
            capabilities: sc_world::extensions::capabilities(),
            version: VERSION,
            name: name.into(),
            token: None,
            update_name: false,
            female: false,
            skin: String::new(),
            join_password: None,
        })
        .unwrap();
    }
    let mut joined = [false; 2];
    let mut seen = [false; 2];
    let mut loaded = [false; 2];
    let mut heard = [false; 2];
    let mut started = false;
    let deadline = Instant::now() + Duration::from_secs(12);
    while (loaded != [true, true] || heard != [true, true]) && Instant::now() < deadline {
        server.cycle();
        for (i, io) in peers.iter_mut().enumerate() {
            for message in io.receive().unwrap() {
                match message {
                    ServerMessage::Welcome { you, .. } => {
                        for v in [214 | (1 << 14), 192 | (5 << 14), 192 | (6 << 14)] {
                            assert_eq!(you.inventory.count(v), 24)
                        }
                        joined[i] = true;
                    }
                    ServerMessage::Result {
                        accepted, reason, ..
                    } => assert!(accepted, "{reason}"),
                    ServerMessage::Snapshot { protocols, .. } => {
                        assert_eq!(protocols.cabinets.len(), 1);
                        seen[i] |= protocols.loading.len() == 2;
                    }
                    ServerMessage::MaterialSound(sound)
                        if matches!(
                            sound.name.as_str(),
                            "Audio/HammerCock" | "Audio/CrossbowDraw"
                        ) =>
                    {
                        assert_eq!(sound.name, ["Audio/HammerCock", "Audio/CrossbowDraw"][i]);
                        assert!(!heard[i]);
                        heard[i] = true;
                    }
                    ServerMessage::PlayerInventory { inventory, .. } => {
                        let slot = inventory.slot(i);
                        if instruction(slot.value) == Instruction::Ready && slot.count > 0 {
                            loaded[i] = true;
                            assert_eq!(inventory.count(109), if i == 0 { 23 } else { 24 });
                            assert_eq!(inventory.count(214), if i == 0 { 23 } else { 24 });
                            assert_eq!(inventory.count(214 | (1 << 14)), 24);
                            assert_eq!(
                                inventory.count(192 | (5 << 14)),
                                if i == 1 { 23 } else { 24 }
                            );
                        }
                    }
                    _ => {}
                }
            }
        }
        if joined == [true, true] && !started {
            for (i, io) in peers.iter_mut().enumerate() {
                let action = Action::Reload {
                    slot: i as u8,
                    weapon: [212, 200][i],
                };
                for (sequence, intent) in [(1, input(i as u8)), (2, Intent::ProtocolCore(action))] {
                    io.send(&ClientMessage::Command {
                        sequence,
                        tick: server.core.tick(),
                        intent,
                    })
                    .unwrap();
                }
            }
            started = true;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    assert_eq!(joined, [true, true]);
    assert_eq!(seen, [true, true]);
    assert_eq!(loaded, [true, true]);
    assert_eq!(heard, [true, true]);
}
