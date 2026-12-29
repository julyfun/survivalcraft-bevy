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

pub(crate) fn register_test_scope() {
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

pub(in crate::simulation) fn loaded_scoped_musket(scope_remaining: u8, bullet_kind: u32) -> u32 {
    register_test_scope();
    let scope = item_damage::set(
        u32::from(SCOPE_ID),
        u32::from(MAX_SHOTS - scope_remaining),
    );
    let gun = item_processing::replacement(Slot { value: 212, count: 1 }, scope).unwrap();
    let g = item_processing::replacement(Slot { value: gun, count: 1 }, 109).unwrap();
    let g = item_processing::replacement(Slot { value: g, count: 1 }, 205).unwrap();
    item_processing::replacement(Slot { value: g, count: 1 }, 214 | (bullet_kind << 14)).unwrap()
}

fn scoped_app(value: u32, creative: bool) -> (App, Entity) {
    let (mut app, mut actor) = fixture();
    actor.view.level = 20.;
    actor.view.inventory.slots.fill(Default::default());
    actor.view.inventory.creative = creative;
    assert!(actor.view.inventory.add_slot(0, value, 1));
    actor.input.active = true;
    actor.view.selected = 0;
    actor.input.selected = 0;
    actor.view.yaw = 0.;
    actor.view.pitch = 0.;
    actor.body.as_mut().unwrap().standing = Some(0);
    actor.body.as_mut().unwrap().profile.walk = 4.5;
    app.world_mut().insert_resource(Frame {
        game_time: 10.,
        age: 10.,
        dt: DT,
        tick: 1,
    });
    app.world_mut().insert_resource(weapons::Randoms {
        weapons: [
            sc_core::noise::Random::new(11),
            sc_core::noise::Random::new(12),
            sc_core::noise::Random::new(13),
        ],
        throwing: None,
    });
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    (app, entity)
}

fn run_weapon(app: &mut App, entity: Entity, zoom_steps: u8, fire_weapon: bool, game_time: f64) {
    app.world_mut().resource_mut::<Frame>().game_time = game_time;
    {
        let mut c = app.world_mut().get_mut::<Controller>(entity).unwrap();
        c.input.zoom_steps = zoom_steps;
        c.input.fire_weapon = fire_weapon;
    }
    app.world_mut().resource_mut::<weapons::Requests>().0 = vec![weapons::Request {
        player: 1,
        operation: weapons::Operation::Update,
    }];
    app.world_mut().run_schedule(weapons::WeaponStep);
}

#[test]
fn zoom_cycle_spatial_sound_slot_reset_and_dig_melee_suppression() {
    let gun = loaded_scoped_musket(20, 0);
    let (mut app, entity) = scoped_app(gun, false);

    // 0 -> 1
    run_weapon(&mut app, entity, 1, false, 10.);
    assert_eq!(app.world().get::<Actions>(entity).unwrap().weapon.zoom_level, 1);
    assert_eq!(app.world().get::<PlayerProjection>(entity).unwrap().0.scope.unwrap().level, 1);
    let effects = &app.world().resource::<weapons::Events>().effects;
    assert!(matches!(
        effects.as_slice(),
        [weapons::Effect::Sound { cue, .. }] if cue.position.is_some() && cue.name == "Audio/HammerCock"
    ));

    // 1 -> 2
    run_weapon(&mut app, entity, 1, false, 10.1);
    assert_eq!(app.world().get::<Actions>(entity).unwrap().weapon.zoom_level, 2);
    let effects = &app.world().resource::<weapons::Events>().effects;
    assert!(matches!(
        effects.as_slice(),
        [weapons::Effect::Sound { cue, .. }] if cue.position.is_some() && cue.name == "Audio/HammerCock" && cue.pitch > 0.2
    ));

    // 2 -> 0
    run_weapon(&mut app, entity, 1, false, 10.2);
    assert_eq!(app.world().get::<Actions>(entity).unwrap().weapon.zoom_level, 0);
    assert!(app.world().get::<PlayerProjection>(entity).unwrap().0.scope.is_none());
    let effects = &app.world().resource::<weapons::Events>().effects;
    assert!(matches!(
        effects.as_slice(),
        [weapons::Effect::Sound { cue, .. }] if cue.position.is_some() && cue.name == "Audio/HammerUncock"
    ));

    // Slot switch resets zoom
    run_weapon(&mut app, entity, 1, false, 10.3);
    assert_eq!(app.world().get::<Actions>(entity).unwrap().weapon.zoom_level, 1);
    app.world_mut().get_mut::<CharacterValues>(entity).unwrap().selected = 1;
    run_weapon(&mut app, entity, 0, false, 10.4);
    assert_eq!(app.world().get::<Actions>(entity).unwrap().weapon.zoom_level, 0);
    assert!(app.world().get::<PlayerProjection>(entity).unwrap().0.scope.is_none());

    // Suppresses digging and melee
    app.world_mut().get_mut::<CharacterValues>(entity).unwrap().selected = 0;
    app.world_mut().get_mut::<Controller>(entity).unwrap().input.dig = true;
    app.world_mut().get_mut::<Actions>(entity).unwrap().weapon.last_action = 0.;
    app.world_mut().resource_mut::<Frame>().game_time = 20.;
    interactions::run_action(app.world_mut(), 1, false, true).unwrap();
    assert!(app.world().get::<PlayerProjection>(entity).unwrap().0.mining.is_none());

    let (_, mut target) = fixture();
    target.view.id = 2;
    target.view.position = [0., 66.6, -1.];
    let target_eye = Vec3::from_array(target.view.position);
    spawn_player(app.world_mut(), target, false).unwrap();
    app.world_mut().resource_mut::<melee::Requests>().0 = vec![melee::Request {
        player: 1,
        target: BodyId::Player(2),
        point: target_eye,
        direction: Vec3::NEG_Z,
    }];
    app.world_mut().run_schedule(melee::MeleeStep);
    let melee_report = app.world().resource::<melee::Events>().results[0].as_ref().unwrap();
    assert!(melee_report.attempt.is_none());
}

#[test]
fn scope_wear_only_consumes_on_valid_launch_and_salvages_post_shot_durability() {
    // 1. Valid shot at t=0.0 succeeds immediately (no initial cooldown trap), consumes 1, auto-unscopes.
    let gun = loaded_scoped_musket(2, 0);
    let (mut app, entity) = scoped_app(gun, false);
    run_weapon(&mut app, entity, 1, false, 0.0);
    run_weapon(&mut app, entity, 0, true, 0.5);
    assert_eq!(app.world().get::<Actions>(entity).unwrap().weapon.zoom_level, 0);
    let after = app.world().get::<Equipment>(entity).unwrap().inventory.slot(0).value;
    assert_eq!(plugin_items::attachment_wear(after), Some((1, 20)));
    assert_eq!(app.world_mut().query::<&weapons::ProjectileBody>().iter(app.world()).count(), 1);

    // Cooldown blocks immediate second shot.
    run_weapon(&mut app, entity, 0, true, 1.0);
    assert_eq!(plugin_items::attachment_wear(app.world().get::<Equipment>(entity).unwrap().inventory.slot(0).value), Some((1, 20)));

    // 2. Unloaded dry-fire consumes 0.
    let dry = item_processing::replacement(Slot { value: 212, count: 1 }, u32::from(SCOPE_ID)).unwrap();
    let (mut app, entity) = scoped_app(dry, false);
    run_weapon(&mut app, entity, 0, true, 10.);
    assert_eq!(plugin_items::attachment_wear(app.world().get::<Equipment>(entity).unwrap().inventory.slot(0).value), Some((20, 20)));

    // 3. Powder+wad blind shot (load == 2) consumes 0.
    let blind = item_processing::replacement(
        Slot { value: item_processing::replacement(Slot { value: dry, count: 1 }, 109).unwrap(), count: 1 },
        205,
    ).unwrap();
    let (mut app, entity) = scoped_app(blind, false);
    run_weapon(&mut app, entity, 0, true, 10.);
    assert_eq!(plugin_items::attachment_wear(app.world().get::<Equipment>(entity).unwrap().inventory.slot(0).value), Some((20, 20)));

    // 4. Underwater misfire consumes 0.
    let (mut app, entity) = scoped_app(loaded_scoped_musket(20, 0), false);
    app.world_mut().get_mut::<PhysicalBody>(entity).unwrap().body.immersion_factor = 0.8;
    run_weapon(&mut app, entity, 0, true, 10.);
    assert_eq!(plugin_items::attachment_wear(app.world().get::<Equipment>(entity).unwrap().inventory.slot(0).value), Some((20, 20)));

    // 5. Creative mode consumes 0.
    let (mut app, entity) = scoped_app(loaded_scoped_musket(20, 0), true);
    run_weapon(&mut app, entity, 0, true, 10.);
    assert_eq!(plugin_items::attachment_wear(app.world().get::<Equipment>(entity).unwrap().inventory.slot(0).value), Some((20, 20)));

    // 6. Gun breaking on shot with remaining scope salvages post-shot remaining (2 -> 1).
    let near_break = item_damage::set(loaded_scoped_musket(2, 0), 100);
    let (mut app, entity) = scoped_app(near_break, false);
    run_weapon(&mut app, entity, 0, true, 10.);
    assert_eq!(app.world().get::<Equipment>(entity).unwrap().inventory.slot(0).count, 0);
    let salvage = app.world().resource::<weapons::Events>().effects.iter().find_map(|e| match e {
        weapons::Effect::Salvage { value, .. } => Some(*value),
        _ => None,
    });
    assert_eq!(salvage, Some(item_damage::set(u32::from(SCOPE_ID), 19)));

    // 7. Gun breaking on 20th scope shot (1 -> 0) drops nothing.
    let last_shot = item_damage::set(loaded_scoped_musket(1, 0), 100);
    let (mut app, entity) = scoped_app(last_shot, false);
    run_weapon(&mut app, entity, 0, true, 10.);
    assert_eq!(app.world().get::<Equipment>(entity).unwrap().inventory.slot(0).count, 0);
    assert!(!app.world().resource::<weapons::Events>().effects.iter().any(|e| matches!(e, weapons::Effect::Salvage { .. })));
}

#[test]
fn cs2_spread_blur_and_ammo_rules() {
    use sc_world::weapon_aim::{SCOPE_SETTLE_SECS, scope_inaccuracy};

    // Unscoped blind-fire is highly inaccurate.
    let (blind_stand, _) = scope_inaccuracy(0, 1.0, 0.0, 4.5, true, 0.0);
    let (blind_crouch, _) = scope_inaccuracy(0, 1.0, 0.0, 4.5, true, 1.0);
    assert!(blind_stand > 0.1);
    assert!(blind_crouch > 0.05);

    // Newly scoped blurs and scatters.
    let (fresh_spread, fresh_blur) = scope_inaccuracy(1, 0.0, 0.0, 4.5, true, 0.0);
    assert!(fresh_spread > 0.05);
    assert_eq!(fresh_blur, 1.0);

    // Settled standing still & crouch-walking (0.66x walk) are exact zero.
    assert_eq!(scope_inaccuracy(1, SCOPE_SETTLE_SECS, 0.0, 4.5, true, 0.0), (0.0, 0.0));
    assert_eq!(scope_inaccuracy(2, SCOPE_SETTLE_SECS, 0.66 * 4.5, 4.5, true, 1.0), (0.0, 0.0));

    // Full walk (1.0x) and airborne incur inaccuracy and blur.
    let (run_spread, run_blur) = scope_inaccuracy(1, SCOPE_SETTLE_SECS, 4.5, 4.5, true, 0.0);
    assert!(run_spread > 0.05 && run_blur == 1.0);
    let (air_spread, air_blur) = scope_inaccuracy(1, SCOPE_SETTLE_SECS, 0.0, 4.5, false, 0.0);
    assert!(air_spread > 0.1 && air_blur == 1.0);

    // Actual projectile check: settled slug hits dead-center along -Z; buckshot retains scatter.
    let (mut app, entity) = scoped_app(loaded_scoped_musket(20, 0), false);
    run_weapon(&mut app, entity, 1, false, 10.);
    run_weapon(&mut app, entity, 0, true, 10.5);
    let proj = app.world_mut().query::<&weapons::ProjectileBody>().single(app.world()).unwrap().state.clone();
    assert!((proj.velocity[0]).abs() < 1e-5 && (proj.velocity[1]).abs() < 1e-5 && proj.velocity[2] < -119.);

    // Unscoped slug scatters off-axis across shots.
    let (mut app, entity) = scoped_app(loaded_scoped_musket(20, 0), false);
    run_weapon(&mut app, entity, 0, true, 10.);
    let blind_proj = app.world_mut().query::<&weapons::ProjectileBody>().single(app.world()).unwrap().state.clone();
    assert!(blind_proj.velocity[0].abs() > 1e-3 || blind_proj.velocity[1].abs() > 1e-3);

    // Buckshot retains innate scatter even when fully settled & scoped.
    let (mut app, entity) = scoped_app(loaded_scoped_musket(20, 1), false);
    run_weapon(&mut app, entity, 1, false, 10.);
    run_weapon(&mut app, entity, 0, true, 10.5);
    let pellets: Vec<_> = app.world_mut().query::<&weapons::ProjectileBody>().iter(app.world()).map(|p| p.state.clone()).collect();
    assert_eq!(pellets.len(), 8);
    assert!(pellets.iter().any(|p| p.velocity[0].abs() > 1e-3 || p.velocity[1].abs() > 1e-3));
}
