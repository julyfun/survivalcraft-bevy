use super::*;
use crate::{
    catalog::Catalog,
    crafting_table::{Container, Stores},
    inventory::Inventory,
};
use serde::Deserialize;
use std::io::Read;

#[derive(Deserialize)]
struct Data {
    probes: Vec<Probe>,
    cases: Vec<Case>,
    edges: Vec<Edge>,
}
#[derive(Deserialize)]
struct Edge {
    name: String,
    recipe_materials: Option<Vec<[u32; 3]>>,
    before: Pair,
    after: Pair,
    result: Option<bool>,
    error: Option<String>,
}
#[derive(Deserialize, PartialEq, Debug)]
struct Pair {
    source: Vec<[u32; 2]>,
    target: Vec<[u32; 2]>,
}
#[derive(Deserialize)]
struct Probe {
    target: i32,
    incoming: i32,
    capacity: u32,
    calls: Vec<Call>,
}
#[derive(Deserialize)]
struct Call {
    process_count: i32,
    value: i32,
    count: u32,
    target_value: i32,
    target_count: u32,
    error: Option<String>,
}
#[derive(Deserialize)]
struct Case {
    name: String,
    source_kind: String,
    target_kind: String,
    source_initial: Vec<[u32; 3]>,
    target_initial: Vec<[u32; 3]>,
    target_slot: Option<usize>,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
struct Frame {
    op: Option<Vec<serde_json::Value>>,
    single: Option<bool>,
    capacity: u32,
    result: bool,
    error: Option<String>,
    source: Vec<[u32; 2]>,
    target: Vec<[u32; 2]>,
}
fn data() -> Data {
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/item-processing24/reference.json.gz")[..],
    )
    .read_to_end(&mut raw)
    .unwrap();
    serde_json::from_slice(&raw).unwrap()
}

#[test]
fn actual_registered_weapon_processing_capacity_and_bit_preservation() {
    let data = data();
    let mut calls = 0;
    assert_eq!(data.probes.len(), 2166);
    for probe in data.probes {
        let target_raw = probe.target as u32;
        let incoming = probe.incoming as u32;
        // The 3-bit bullet field rejects out-of-range kinds (>2) instead of wrapping silently.
        if target_raw & 1023 == 212 && incoming & 1023 == 214 && ((incoming >> 14) & 15) > 2 {
            continue;
        }
        let target = Slot {
            value: crate::weapon_editor::legacy_musket(target_raw),
            count: 1,
        };
        let next = replacement(target, incoming);
        assert_eq!(
            u32::from(next.is_some()),
            probe.capacity,
            "{} {}",
            probe.target,
            probe.incoming
        );
        for call in probe.calls {
            assert!(call.error.is_none());
            // The base component clamps a positive process request to capacity
            // before invoking the registered behavior. Normal drag requests use
            // the actual source removal count, which can also be zero.
            let changed = next.filter(|_| call.process_count >= 1);
            assert_eq!(
                (call.value as u32, call.count),
                (
                    if changed.is_some() { 0 } else { incoming },
                    if changed.is_some() { 0 } else { 7 }
                )
            );
            assert_eq!(
                (changed.unwrap_or(target.value), 1),
                (
                    crate::weapon_editor::legacy_musket(call.target_value as u32),
                    call.target_count
                )
            );
            calls += 1;
        }
    }
    assert_eq!(calls, 7676);
}

// The fixture uses two controlled inventory instances. This adapter maps
// its single explicit catalog entry to the same registered Rust Bow value; it
// does not claim to reproduce the original creative catalog ordering here.
struct FixtureInventory {
    inv: Inventory,
}
impl FixtureInventory {
    fn index(&self, i: usize) -> usize {
        if self.inv.creative && i == 26 {
            26 + crate::creative::catalog()
                .entries
                .iter()
                .position(|e| e.value == 191)
                .unwrap()
        } else {
            i
        }
    }
}
impl Container for FixtureInventory {
    fn index(&self, address: usize) -> Option<usize> {
        address.checked_sub(26).filter(|i| *i < 27)
    }
    fn slot(&self, i: usize) -> Slot {
        self.inv.slot(self.index(i))
    }
    fn capacity(&self, i: usize, v: u32) -> u32 {
        self.inv.capacity(self.index(i), v)
    }
    fn add(&mut self, i: usize, v: u32, n: u32, _: &Catalog, _: f32) -> bool {
        self.inv.add_slot(self.index(i), v, n)
    }
    fn remove(&mut self, i: usize, n: u32, _: &Catalog, _: f32) -> u32 {
        self.inv.remove_slot(self.index(i), n)
    }
    fn accepts_processing(&self, i: usize, v: u32) -> bool {
        self.inv.accepts_processing(self.index(i), v)
    }
}
fn bag(kind: &str, initial: &[[u32; 3]]) -> Inventory {
    let mut bag = if kind == "creative" {
        Inventory::creative()
    } else {
        Inventory::default()
    };
    bag.visible = 7;
    for &[i, v, n] in initial {
        if i < 26 {
            assert!(bag.add_slot(i as usize, v, n));
        }
    }
    bag
}
fn target(kind: &str, initial: &[[u32; 3]]) -> Box<dyn Container> {
    match kind {
        "bag" | "creative" => Box::new(FixtureInventory {
            inv: bag(kind, initial),
        }),
        "table" => {
            let mut t = crate::crafting_table::Table::new(3, 0, 42);
            for &[i, v, n] in initial {
                t.slots[i as usize] = Slot { value: v, count: n };
            }
            Box::new(t)
        }
        "chest" => {
            let mut t = crate::chest::Chest::default();
            for &[i, v, n] in initial {
                t.slots[i as usize] = Slot { value: v, count: n };
            }
            Box::new(t)
        }
        "furnace" => {
            let mut t = crate::furnace::Furnace::default();
            for &[i, v, n] in initial {
                t.slots[i as usize] = Slot { value: v, count: n };
            }
            Box::new(t)
        }
        _ => panic!("unknown fixture inventory"),
    }
}
fn pairs(inventory: &Inventory, n: usize) -> Vec<[u32; 2]> {
    (0..n)
        .map(|i| {
            let s = inventory.slot(i);
            [s.value, s.count]
        })
        .collect()
}
#[test]
#[ignore = "requires original package assets"]
fn actual_widget_processing_precedes_merge_swap_and_creative_discard() {
    let data = data();
    let cat = Catalog::load(std::path::Path::new("assets")).unwrap();
    let mut frames = 0;
    assert_eq!(data.cases.len(), 34);
    for case in data.cases {
        let mut source = bag(&case.source_kind, &case.source_initial);
        let mut target = target(&case.target_kind, &case.target_initial);
        for (index, f) in case.frames.into_iter().enumerate() {
            let (to, single, split) = if let Some(op) = &f.op {
                (
                    op[2].as_u64().unwrap() as usize,
                    op[3]
                        .as_bool()
                        .unwrap_or_else(|| op[3].as_u64().unwrap() != 0),
                    op[0] == "move",
                )
            } else {
                (case.target_slot.unwrap(), f.single.unwrap(), false)
            };
            let capacity = if case.target_kind == "creative" && to == 26 {
                replacement(target.slot(to), source.slot(0).value).map_or(9999, |_| 1)
            } else {
                u32::from(replacement(target.slot(to), source.slot(0).value).is_some())
            };
            assert_eq!(capacity, f.capacity, "{} {index} capacity", case.name);
            let mut stores = Stores {
                bag: &mut source,
                table: &mut *target,
                catalog: &cat,
                level: 1.,
            };
            let result = stores.transfer(0, 26 + to, single, split);
            assert!(f.error.is_none());
            assert_eq!(result, f.result, "{} {index} result", case.name);
            assert_eq!(
                pairs(&source, f.source.len()),
                f.source,
                "{} {index} source",
                case.name
            );
            let values: Vec<_> = (0..f.target.len())
                .map(|i| {
                    let s = target.slot(i);
                    [s.value, s.count]
                })
                .collect();
            assert_eq!(values, f.target, "{} {index} target", case.name);
            frames += 1;
        }
    }
    assert_eq!(frames, 98);
}

#[test]
fn normal_inventory_uses_processing_but_split_clicks_keep_move_semantics() {
    let mut inventory = Inventory::default();
    assert!(inventory.add_slot(0, 192, 5));
    assert!(inventory.add_slot(1, 191, 1));
    assert!(!inventory.move_items(0, 1, 1));
    assert!(inventory.drag(0, 1, false));
    assert_eq!(
        inventory.slot(0),
        Slot {
            value: 192,
            count: 4
        }
    );
    assert_eq!(
        inventory.slot(1),
        Slot {
            value: 191 | (16 << 14),
            count: 1
        }
    );
    let mut creative = Inventory::creative();
    assert!(creative.add_slot(0, 192, 1));
    let bow = 26
        + crate::creative::catalog()
            .entries
            .iter()
            .position(|e| e.value == 191)
            .unwrap();
    assert!(creative.drag(0, bow, false));
    assert_eq!(creative.slot(0).count, 9999);
    assert_eq!(creative.slot(bow).value, 191);
}

#[test]
#[ignore = "requires original package assets"]
fn source_virtual_batch_noop_and_atomic_rejection_of_original_add_exceptions() {
    let cat = Catalog::load(std::path::Path::new("assets")).unwrap();
    let data = data();
    assert_eq!(data.edges.len(), 4);
    for edge in data.edges {
        let mut own = Inventory::default();
        let mut other: Box<dyn Container>;
        let reverse = edge.name == "virtual-arrow-source-batch";
        let bag_rows = if reverse {
            &edge.before.target
        } else {
            &edge.before.source
        };
        for (i, &[v, n]) in bag_rows.iter().enumerate() {
            own.slots[i] = Slot { value: v, count: n };
        }
        let rows = if reverse {
            &edge.before.source
        } else {
            &edge.before.target
        };
        if let Some(initial) = &edge.recipe_materials {
            let mut table = crate::crafting_table::Table::new(3, 0, 42);
            for &[i, v, n] in initial {
                table.slots[i as usize] = Slot { value: v, count: n };
            }
            table.refresh(&cat, 1.);
            other = Box::new(table);
        } else if edge.name == "furnace-fuel-target" {
            let mut furnace = crate::furnace::Furnace::default();
            for (i, &[v, n]) in rows.iter().enumerate() {
                furnace.slots[i] = Slot { value: v, count: n };
            }
            other = Box::new(furnace);
        } else {
            let mut inventory = Inventory::default();
            for (i, &[v, n]) in rows.iter().enumerate() {
                inventory.slots[i] = Slot { value: v, count: n };
            }
            other = Box::new(FixtureInventory { inv: inventory });
        }
        let mut stores = Stores {
            bag: &mut own,
            table: &mut *other,
            catalog: &cat,
            level: 1.,
        };
        let (from, to) = if reverse {
            (crate::crafting_table::RESULT, 1)
        } else {
            (
                0,
                if edge.name == "virtual-bow-result-target" {
                    crate::crafting_table::RESULT
                } else if edge.name == "furnace-fuel-target" {
                    crate::furnace::FUEL
                } else {
                    27
                },
            )
        };
        let result = stores.transfer(from, to, false, false);
        let own_rows = pairs(&own, bag_rows.len());
        let other_rows: Vec<_> = (0..rows.len())
            .map(|i| {
                let s = other.slot(i);
                [s.value, s.count]
            })
            .collect();
        if reverse {
            assert_eq!(edge.result, Some(true));
            assert!(edge.error.is_none());
            assert!(result);
            assert_eq!(other_rows, edge.after.source);
            assert_eq!(own_rows, edge.after.target);
            assert_eq!(
                edge.before, edge.after,
                "original batch-rounding is a successful no-op"
            );
        } else {
            assert_eq!(edge.error.as_deref(), Some("Cannot add slot items."));
            assert_eq!(edge.result, None);
            assert_eq!(
                edge.after.source[0][1] + 1,
                edge.before.source[0][1],
                "source actually consumed an arrow before throwing"
            );
            assert!(!result);
            assert_eq!(own_rows, edge.before.source);
            assert_eq!(other_rows, edge.before.target);
        }
    }
}
