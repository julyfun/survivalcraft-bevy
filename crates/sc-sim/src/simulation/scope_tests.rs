use super::*;
use crate::simulation::tests::fixture;
use sc_world::{
    catalog::{Catalog, InHand},
    inventory::{Inventory, Slot},
    item_damage, item_processing, pickables,
    plugin_items::{self, AttachmentDef, ItemDef, RecipeDef},
    protocol::DetachTarget,
};

const SCOPE_ID: u16 = 264;
const MUSKET_ID: u16 = 212;
const MAX_SHOTS: u8 = 20;

const ATT: AttachmentDef = AttachmentDef {
    host_id: MUSKET_ID,
    max_uses: MAX_SHOTS,
    shift: 13,
    mask: 31,
};

const RECIPES: &[RecipeDef] = &[RecipeDef {
    pattern: &["glass", "ironblock", "glass", "", "", "", "", "", ""],
    count: 1,
    level: 3.,
}];

static TEST_ITEMS: [ItemDef; 1] = [ItemDef {
    id: SCOPE_ID,
    name: "Sniper Scope",
    crafting_id: "sniperscope",
    category: "Tools",
    in_hand: InHand {
        scale: 0.45,
        offset: [0., 0.05, 0.],
        rotation: [0., 90., 0.],
    },
    pickable: pickables::Properties {
        id: SCOPE_ID,
        density: 2.5,
        category: String::new(),
        nutrition: 0.,
        egg: false,
        max_stack: 1,
        tip: 0.,
        category_mask: 0,
        non_food_mask: 0,
    },
    damage: item_damage::Properties {
        durability: (MAX_SHOTS - 1) as i32,
        shift: 4,
        mask: 4095,
        preserve: 15,
        wrap: false,
        replacement: 0,
        replacement_mask: 0,
    },
    recipes: RECIPES,
    attachment: Some(ATT),
}];

fn register_test_scope() {
    plugin_items::register(&TEST_ITEMS);
}

fn run_inv(app: &mut App, operation: Operation) -> Result<bool, String> {
    app.world_mut().resource_mut::<Requests>().0 = vec![Request {
        player: 1,
        operation,
    }];
    app.world_mut().run_schedule(InventoryStep);
    std::mem::take(&mut app.world_mut().resource_mut::<Events>().0)
        .pop()
        .unwrap()
}

#[test]
fn scope_bit_layout_install_load_wear_and_detach_roundtrip() {
    register_test_scope();

    let cat = Catalog::load(&sc_core::test_fixtures::workspace_path("assets")).unwrap();
    let grid = [Some(15), Some(46), Some(15), None, None, None, None, None, None];
    assert_eq!(cat.matching_recipe(&grid, 0., 2.).unwrap().result, 0);
    let recipe = cat.matching_recipe(&grid, 0., 3.).unwrap();
    assert_eq!(recipe.result, u32::from(SCOPE_ID));
    assert_eq!(recipe.count, 1);

    for remaining in [1u8, 20u8] {
        let scope = item_damage::set(u32::from(SCOPE_ID), u32::from(MAX_SHOTS - remaining));
        let gun = item_processing::replacement(Slot { value: 212, count: 1 }, scope).unwrap();
        assert_eq!(plugin_items::attachment_wear(gun), Some((u32::from(remaining), 20)));
        assert!(item_processing::replacement(Slot { value: gun, count: 1 }, scope).is_none());

        let g = item_processing::replacement(Slot { value: gun, count: 1 }, 109).unwrap();
        let g = item_processing::replacement(Slot { value: g, count: 1 }, 205).unwrap();
        let g = item_processing::replacement(Slot { value: g, count: 1 }, 214).unwrap();
        let g = item_damage::damage(g, 37);
        assert_eq!(item_damage::get(g), 37);
        assert_eq!((g >> 14) & 3, 3);
        assert_eq!(((g >> 14) >> 3) & 7, 1);
        assert_eq!(plugin_items::attachment_wear(g), Some((u32::from(remaining), 20)));

        let pre_bullet = item_processing::replacement(
            Slot {
                value: item_processing::replacement(Slot { value: gun, count: 1 }, 109).unwrap(),
                count: 1,
            },
            205,
        )
        .unwrap();
        assert!(
            item_processing::replacement(Slot { value: pre_bullet, count: 1 }, 214 | (3 << 14))
                .is_none()
        );

        let (unscoped, detached) = plugin_items::detach_attachment(g).unwrap();
        assert_eq!(plugin_items::attachment_wear(unscoped), None);
        assert_eq!(item_damage::get(unscoped), 37);
        assert_eq!(detached & 1023, u32::from(SCOPE_ID));
        assert_eq!(item_damage::get(detached), u32::from(MAX_SHOTS - remaining));
    }

    let mut g = item_processing::replacement(Slot { value: 212, count: 1 }, u32::from(SCOPE_ID)).unwrap();
    for _ in 0..20 {
        g = plugin_items::consume_attachment_use(g);
    }
    assert_eq!(plugin_items::attachment_wear(g), None);
    assert!(plugin_items::detach_attachment(g).is_none());
}

#[test]
fn detach_attachment_slot_world_drop_creative_and_break_salvage() {
    register_test_scope();

    let scope = item_damage::set(u32::from(SCOPE_ID), 5); // 15 remaining
    let scoped = item_processing::replacement(Slot { value: 212, count: 1 }, scope).unwrap();

    let (mut app, mut actor) = fixture();
    actor.view.inventory.visible = 7;
    actor.view.inventory.add_slot(0, scoped, 1);
    actor.view.inventory.add_slot(8, scoped, 1); // hidden hotbar slot
    actor.view.inventory.add_slot(1, 2, 1); // occupied target
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();

    // Rejections: hidden source, occupied target, same slot.
    assert!(
        run_inv(
            &mut app,
            Operation::DetachAttachment {
                slot: 8,
                expected: Slot { value: scoped, count: 1 },
                target: DetachTarget::Slot { to: 2 },
            },
        )
        .is_err()
    );
    assert!(
        run_inv(
            &mut app,
            Operation::DetachAttachment {
                slot: 0,
                expected: Slot { value: scoped, count: 1 },
                target: DetachTarget::Slot { to: 1 },
            },
        )
        .is_err()
    );
    assert!(
        run_inv(
            &mut app,
            Operation::DetachAttachment {
                slot: 0,
                expected: Slot { value: scoped, count: 1 },
                target: DetachTarget::Slot { to: 0 },
            },
        )
        .is_err()
    );

    // Valid detach to empty slot.
    assert_eq!(
        run_inv(
            &mut app,
            Operation::DetachAttachment {
                slot: 0,
                expected: Slot { value: scoped, count: 1 },
                target: DetachTarget::Slot { to: 2 },
            },
        ),
        Ok(true)
    );
    {
        let inv = &app.world().get::<Equipment>(entity).unwrap().inventory;
        assert_eq!(inv.slot(0).value, 212);
        assert_eq!(inv.slot(2).value, scope);
    }

    // Re-mount and detach directly to WorldDrop.
    {
        let inv = &mut app.world_mut().get_mut::<Equipment>(entity).unwrap().inventory;
        inv.remove_slot(0, 1);
        inv.remove_slot(2, 1);
        inv.add_slot(0, scoped, 1);
    }
    assert_eq!(
        run_inv(
            &mut app,
            Operation::DetachAttachment {
                slot: 0,
                expected: Slot { value: scoped, count: 1 },
                target: DetachTarget::WorldDrop {
                    direction: [0., 0., -1.],
                },
            },
        ),
        Ok(true)
    );
    let drops: Vec<_> = items::pickables(app.world()).collect();
    assert_eq!(drops.len(), 1);
    assert_eq!(drops[0].value, scope);

    // Salvage on normal wear exhaustion, no salvage when scope depleted, salvage on probability break.
    let mut inv_test = Inventory::default();
    let near_break = item_damage::set(scoped, 100);
    inv_test.add_slot(0, near_break, 1);
    let body = sc_world::locomotion::Body::from_eye(Vec3::new(0., 66.6, 0.));
    let salvaged = items::damage_selected_with_salvage(
        &mut inv_test,
        0,
        1,
        &item_damage::Profiles::default(),
        1,
        1,
        1,
        &body,
        0.,
    );
    assert_eq!(inv_test.slot(0).count, 0);
    assert_eq!(salvaged.unwrap().0, scope);

    let depleted = plugin_items::consume_attachment_use(item_damage::set(
        item_processing::replacement(
            Slot { value: 212, count: 1 },
            item_damage::set(u32::from(SCOPE_ID), 19),
        )
        .unwrap(),
        100,
    ));
    inv_test.add_slot(0, depleted, 1);
    assert!(
        items::damage_selected_with_salvage(
            &mut inv_test,
            0,
            1,
            &item_damage::Profiles::default(),
            1,
            1,
            1,
            &body,
            0.,
        )
        .is_none()
    );

    let mut prob_profiles = item_damage::Profiles::default();
    prob_profiles.break_probability.insert(212, 1.0);
    inv_test.add_slot(0, scoped, 1);
    let prob_salvaged = items::damage_selected_with_salvage(
        &mut inv_test,
        0,
        1,
        &prob_profiles,
        1,
        1,
        1,
        &body,
        0.,
    );
    assert_eq!(prob_salvaged.unwrap().0, scope);
}
