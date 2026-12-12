use super::*;

#[test]
fn pickup_creative_catalog_item_occupies_real_hotbar_and_survives_serialization() {
    let mut inv = Inventory::creative();
    assert!(
        crate::creative::catalog()
            .entries
            .iter()
            .any(|e| e.value == 9)
    );
    assert_eq!(inv.add(9, 3), 0);
    assert_eq!(inv.item(0), Some(9));
    assert_eq!(inv.slot(0).count, crate::creative::COUNT);
    assert_eq!(inv.add(9, 2), 0);
    assert_eq!(inv.slots.iter().filter(|s| s.count > 0).count(), 1);
    let restored: Inventory = serde_json::from_str(&serde_json::to_string(&inv).unwrap()).unwrap();
    assert_eq!(restored, inv);
}

#[test]
fn pickup_creative_full_storage_does_not_consume_into_virtual_catalog() {
    let mut inv = Inventory::creative();
    inv.visible = 7;
    for i in (0..7).chain(10..SLOTS) {
        inv.add_slot(i, 3, 1);
    }
    assert_eq!(inv.acquire_capacity(9), 0);
    assert_eq!(inv.add(9, 4), 4);
    assert!(inv.slots[7..10].iter().all(|s| s.count == 0));
    inv.remove_slot(10, crate::creative::COUNT);
    assert!(inv.acquire_capacity(9) > 0);
    assert_eq!(inv.add(9, 4), 0);
    assert_eq!(inv.item(10), Some(9));
    assert!(inv.slots[7..10].iter().all(|s| s.count == 0));
    let before = inv.clone();
    assert_eq!(inv.add(21, 0), 0);
    assert_eq!(inv, before);
}
