use super::*;
use crate::{inventory::Slot, protocol::BenchTarget};
use inventories::{Batch, Operation, Request, Transfer, lifecycle, processing};

#[test]
fn containers_keep_entities_and_slot_allocations_through_transactions_cooking_and_reconciliation() {
    let (mut app, mut actor) = crate::simulation::tests::fixture();
    let mut terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let mut catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    let chest = [4, 65, 4];
    let table = [5, 65, 4];
    let furnace = [6, 65, 4];
    for (cell, value) in [(chest, 45), (table, 27), (furnace, 64)] {
        terrain.edit(IVec3::from_array(cell), value);
    }
    let mut authority = AuthorityWorld::new().unwrap();
    authority
        .set_chest(chest, crate::chest::Chest::new(100, 42))
        .unwrap();
    authority
        .set_table(table, crate::crafting_table::Table::new(3, 101, 42))
        .unwrap();
    let mut hot = crate::furnace::Furnace::new(2, 102, 42);
    hot.heat = 2.;
    hot.fire = 10.;
    authority.set_furnace(furnace, hot).unwrap();
    let identities = authority.world.resource::<Stores>().0.clone();
    let chest_slots = authority.chest(&chest).unwrap().slots.as_ptr();
    let furnace_slots = authority.furnace(&furnace).unwrap().slots.as_ptr();
    actor.view.inventory.slots.fill(Slot::default());
    actor.view.inventory.add_slot(0, 9, 5);
    actor.open_bench = Some(chest);
    let mut players = BTreeMap::from([(1, actor)]);
    let mut spread = crate::spread::Spread::default();
    let mut chunks = BTreeSet::new();
    for tick in 0..90 {
        let frame = || Frame {
            tick,
            age: tick as f64 / 30.,
            ..Default::default()
        };
        let requests = if tick == 0 {
            vec![Request {
                player: 1,
                operation: Operation::Transfer {
                    bench: Some(BenchTarget {
                        cell: chest,
                        identity: 100,
                    }),
                    slots: Transfer {
                        from: 0,
                        to: 26,
                        source: Slot { value: 9, count: 5 },
                        target: Slot::default(),
                        single: false,
                        split: false,
                    },
                },
            }]
        } else {
            Vec::new()
        };
        let output = authority
            .inventory_changes(
                Rules::default(),
                frame(),
                Batch {
                    players,
                    stores: Vec::new(),
                    requests,
                },
                &mut catalog,
            )
            .unwrap();
        if tick == 0 {
            assert_eq!(output.events.0, [Ok(true)]);
        }
        let output = authority
            .process_furnaces(
                processing::Context {
                    terrain: &mut terrain,
                    catalog: &mut catalog,
                    spread: &mut spread,
                    chunks: &mut chunks,
                    rules: Rules::default(),
                    frame: frame(),
                    revision: 100,
                },
                output.players,
            )
            .unwrap();
        assert!(output.events.error.is_none());
        players = output.players;
        let output = authority
            .reconcile_containers(
                lifecycle::Context {
                    terrain: &mut terrain,
                    catalog: &mut catalog,
                    rules: Rules::default(),
                    frame: frame(),
                },
                lifecycle::Batch {
                    change: lifecycle::Change {
                        cell: chest,
                        identity: 200,
                    },
                    players: BTreeMap::new(),
                    stores: Vec::new(),
                },
            )
            .unwrap();
        assert!(!output.events.save_requested);
        assert_eq!(authority.world.resource::<Stores>().0, identities);
        assert_eq!(authority.chest(&chest).unwrap().slots.as_ptr(), chest_slots);
        assert_eq!(
            authority.furnace(&furnace).unwrap().slots.as_ptr(),
            furnace_slots
        );
    }
    assert_eq!(
        authority.chest(&chest).unwrap().slot(0),
        Slot { value: 9, count: 5 }
    );
    assert_eq!(players[&1].view.inventory.slot(0), Slot::default());
    assert!(authority.furnace(&furnace).unwrap().fire < 10.);
    terrain.edit(IVec3::from_array(chest), 0);
    let output = authority
        .reconcile_containers(
            lifecycle::Context {
                terrain: &mut terrain,
                catalog: &mut catalog,
                rules: Rules::default(),
                frame: Frame::default(),
            },
            lifecycle::Batch {
                change: lifecycle::Change {
                    cell: chest,
                    identity: 201,
                },
                players,
                stores: Vec::new(),
            },
        )
        .unwrap();
    assert!(output.players[&1].open_bench.is_none());
    assert!(authority.chest(&chest).is_none());
    assert!(authority.world.get::<Store>(identities[&chest]).is_none());
    assert_eq!(authority.pickables().map(|item| item.count).sum::<u32>(), 5);
    assert_eq!(
        authority.world.resource::<Stores>().0[&furnace],
        identities[&furnace]
    );
    assert_eq!(
        authority.world.resource::<Stores>().0[&table],
        identities[&table]
    );
}

#[test]
fn falling_items_discover_one_resident_chest_and_share_its_storage_in_the_same_step() {
    let (mut app, _) = crate::simulation::tests::fixture();
    let mut terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let mut catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    let cell = [0, 65, 0];
    terrain.edit(IVec3::from_array(cell), 45);
    let mut authority = AuthorityWorld::new().unwrap();
    for count in [2, 3] {
        authority.add_pickable(9, count, [0.5, 66.2, 0.5], Some([0., -2., 0.]), None, 0.);
    }
    let mut fluids = Fluids::default();
    let mut spread = crate::spread::Spread::default();
    let mut campfire = None;
    for tick in 0..60 {
        let output = authority
            .pickup(
                items::Context {
                    terrain: &mut terrain,
                    catalog: &mut catalog,
                    fluids: &mut fluids,
                    spread: &mut spread,
                    campfire: &mut campfire,
                    revision: 7,
                    rules: Rules {
                        seed: 42,
                        ..Default::default()
                    },
                    frame: Frame {
                        tick,
                        age: tick as f64 / 30.,
                        ..Default::default()
                    },
                },
                BTreeMap::new(),
            )
            .unwrap();
        assert!(output.events.error.is_none());
    }
    assert_eq!(authority.chests().count(), 1);
    assert_eq!(
        authority
            .chest(&cell)
            .unwrap()
            .slots
            .iter()
            .map(|slot| slot.count)
            .sum::<u32>(),
        5
    );
    assert_eq!(authority.pickable_count(), 0);
    assert_eq!(
        authority
            .world
            .query::<&Store>()
            .iter(&authority.world)
            .count(),
        1
    );
}
