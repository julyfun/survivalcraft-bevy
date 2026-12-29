use super::*;
use sc_world::protocol::ActionRay;
use crate::authority::Actor;
use sc_world::inventory::Slot;
use sc_core::noise::Random;

const BOW: u32 = 191 | ((15 | 16) << 14);

fn fixture(value: u32) -> (AuthorityWorld, Actor) {
    let (mut app, mut actor) = crate::simulation::tests::fixture();
    actor.view.level = 20.;
    actor.view.inventory.slots.fill(Slot::default());
    assert!(actor.view.inventory.add_slot(0, value, 1));
    actor.input.active = true;
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let mut world = AuthorityWorld::new().unwrap();
    world.world.insert_resource(weapons::Randoms {
        weapons: [Random::new(11), Random::new(12), Random::new(13)],
        throwing: None,
    });
    world.set_terrain(terrain);
    world.set_catalog(Catalog::load(&sc_world::asset_files::find_assets().unwrap()).unwrap());
    (world, actor)
}

fn add_resident(world: &mut AuthorityWorld, actor: Actor) -> Entity {
    let id = actor.view.id;
    let entity = spawn_player(&mut world.world, actor, false).unwrap();
    world.set_player_connected(id, true).unwrap();
    entity
}

fn aim_at_block(world: &mut AuthorityWorld, actor: &mut Actor) -> IVec3 {
    let eye = Vec3::from_array(actor.view.position);
    let cell = IVec3::new(eye.x.floor() as i32, eye.y.floor() as i32, -2);
    world.terrain_mut().edit(cell, 3);
    actor.input.target = Some(sc_world::protocol::Target {
        cell: cell.to_array(),
        value: 3,
        revision: 0,
    });
    cell
}

fn load_bow(actor: &mut Actor) {
    actor.weapon.binding = Some((0, BOW));
    actor.weapon.direction = Vec3::NEG_Z;
    actor.weapon.state.start = Some(0.);
}

#[test]
fn whistle_works_without_a_target_and_wears_only_in_survival() {
    for survival in [true, false] {
        let (mut world, mut actor) = fixture(160);
        actor.input.use_item = true;
        add_resident(&mut world, actor);
        world
            .run_player_action(
                Rules {
                    survival,
                    ..default()
                },
                1,
                true,
                true,
            )
            .unwrap();
        let held = world.player(1).unwrap().view.inventory.item(0);
        assert_eq!(
            held,
            Some(sc_world::item_damage::set(160, u32::from(survival)))
        );
        assert!(world.outbox().iter().any(|(_, message)| matches!(
            message, sc_world::protocol::ServerMessage::MaterialSound(sound)
                if sound.name.starts_with("Audio/Whistle/Whistle")
                    && (-0.2..=0.).contains(&sound.pitch)
        )));
    }
}

#[test]
fn painting_preserves_geometry_and_color_zero_is_distinct_from_stripped() {
    use sc_world::shapes::{paint, repaint};
    for (index, item) in sc_world::creative::catalog()
        .entries
        .iter()
        .filter(|item| item.category == "Painted")
        .enumerate()
    {
        let bare = item.value & 1023;
        assert_eq!(repaint(bare, Some((index % 16) as u32)), item.value, "{}", item.name);
        assert_eq!(repaint(item.value, None), bare, "{}", item.name);
    }
    for (id, shift) in [
        (3, 0),
        (55, 1),
        (98, 2),
        (94, 4),
        (166, 4),
        (97, 4),
        (49, 5),
        (133, 6),
        (139, 7),
    ] {
        let base = id | (((1 << shift) - 1) << 14);
        let white = repaint(base, Some(0));
        assert_eq!(white, base | (1 << (14 + shift)));
        assert!(paint(white).is_some());
        let painted = repaint(white, Some(14));
        assert_eq!(painted, base | (29 << (14 + shift)));
        assert_eq!(repaint(painted, None), base);
    }
}

#[test]
fn paint_and_stripper_only_wear_when_the_surface_changes_in_survival() {
    use sc_world::item_damage::set;
    let paint = 129 | (14 << 14);
    let painted = 3 | (29 << 14);
    for (bucket, before, after, survival, held) in [
        (paint, 3, painted, true, set(paint, 1)),
        (128, painted, 3, true, set(128, 1)),
        (paint, painted, painted, true, paint),
        (128, 3, 3, true, 128),
        (paint, 2, 2, true, paint),
        (paint, 3, painted, false, paint),
        (set(paint, 60), 3, painted, true, 90),
    ] {
        let (mut world, mut actor) = fixture(bucket);
        let cell = aim_at_block(&mut world, &mut actor);
        world.terrain_mut().edit(cell, before);
        actor.input.target.as_mut().unwrap().value = before;
        actor.input.use_item = true;
        add_resident(&mut world, actor);
        world
            .run_player_action(
                Rules {
                    survival,
                    ..default()
                },
                1,
                true,
                true,
            )
            .unwrap();
        assert_eq!(world.terrain().value(cell), after);
        assert_eq!(world.player(1).unwrap().view.inventory.item(0), Some(held));
        let splash = world.outbox().iter().any(|(_, message)| matches!(
            message,
            sc_world::protocol::ServerMessage::BlastEffect(sc_world::blast::Effect::Debris(e))
                if e.value == painted && e.spec.color[0] > e.spec.color[1]
        ));
        assert_eq!(splash, before != after);
    }
}

#[test]
fn rake_uses_the_top_surface_and_converts_grass_then_dirt() {
    for (before, after) in [(8, 2), (2, 168)] {
        let (mut world, mut actor) = fixture(169);
        let cell = Vec3::from_array(actor.view.position).floor().as_ivec3() - IVec3::Y;
        world.terrain_mut().edit(cell, before);
        actor.view.pitch = -std::f32::consts::FRAC_PI_2;
        actor.input.pitch = actor.view.pitch;
        actor.input.use_item = true;
        actor.input.target = Some(sc_world::protocol::Target {
            cell: cell.to_array(),
            value: before,
            revision: 0,
        });
        add_resident(&mut world, actor);
        world
            .run_player_action(
                Rules {
                    survival: true,
                    ..default()
                },
                1,
                true,
                true,
            )
            .unwrap();
        assert_eq!(world.terrain().value(cell) & 1023, after);
        assert_ne!(world.player(1).unwrap().view.inventory.item(0), Some(169));
    }
}

#[test]
fn action_consumes_only_source_input_edges_and_preserves_inventory_storage() {
    for survival in [true, false] {
        let (mut world, mut actor) = fixture(9);
        actor.input.dig = true;
        actor.input.jump = true;
        actor.input.use_item = true;
        let slots = actor.view.inventory.slots.as_ptr();
        let entity = add_resident(&mut world, actor);
        world
            .run_player_action(
                Rules {
                    survival,
                    ..Default::default()
                },
                1,
                true,
                true,
            )
            .unwrap();
        let player = world.player(1).unwrap();
        assert_eq!(player.entity, entity);
        assert_eq!(player.view.inventory.slots.as_ptr(), slots);
        assert!(!player.input.jump && !player.input.use_item);
        assert!(player.input.dig);
        assert!(!world.player_action_active());
    }
}

#[test]
fn priority_placement_resolves_before_weapon_selection_and_rejection_allows_aim() {
    for allowed in [false, true] {
        let (mut world, mut actor) = fixture(BOW);
        world.catalog_mut().blocks.get_mut(&191).unwrap().placeable = allowed;
        world.time_mut().calendar.game_time = 3.;
        world.time_mut().elapsed = 3.;
        actor.input.use_item = true;
        actor.input.dig = true;
        actor.input.aim = true;
        actor.input.aim_started = true;
        let cell = aim_at_block(&mut world, &mut actor);
        let inventory = actor.view.inventory.slots.as_ptr();
        let entity = add_resident(&mut world, actor);
        world
            .run_player_action(Rules::default(), 1, true, true)
            .unwrap();
        let player = world.player(1).unwrap();
        assert_eq!(player.entity, entity);
        assert_eq!(player.view.inventory.slots.as_ptr(), inventory);
        assert_eq!(player.view.inventory.slots[0].count, u32::from(!allowed));
        assert_eq!(player.weapon.binding.is_some(), !allowed);
        assert!(player.input.dig);
        assert_eq!(
            world.terrain().value(cell + IVec3::Z),
            if allowed { BOW } else { 0 }
        );
        assert_eq!(
            world.outbox().iter().filter(|(id, event)| {
                *id == 1 && matches!(event, sc_world::protocol::ServerMessage::Effect(name) if name == "place")
            }).count(),
            usize::from(allowed)
        );
    }
}

#[test]
fn bow_release_creates_a_resident_projectile_and_publishes_sound_and_save() {
    let (mut world, mut actor) = fixture(BOW);
    load_bow(&mut actor);
    world.time_mut().elapsed = 10.;
    world.time_mut().calendar.game_time = 3.;
    let entity = add_resident(&mut world, actor);
    world
        .run_player_action(Rules::default(), 1, true, true)
        .unwrap();
    assert!(world.outbox().iter().any(|(player, event)| {
        *player == 1 && matches!(event, sc_world::protocol::ServerMessage::MaterialSound(_))
    }));
    assert!(world.save_requested());
    assert_eq!(world.player(1).unwrap().entity, entity);
    assert_eq!(world.projectile_count(), 1);
    assert_eq!(world.projectiles().next().unwrap().creation_time, 10.);
}

#[test]
fn a_second_players_cancellation_leaves_the_first_players_resident_bow_and_stream_intact() {
    let (mut world, mut actor) = fixture(BOW);
    load_bow(&mut actor);
    let mut other = actor.clone();
    other.view.id = 2;
    let first_entity = add_resident(&mut world, actor);
    let second_entity = add_resident(&mut world, other);
    let before: [u64; 3] = std::array::from_fn(|i| world.weapon_randoms().weapons[i].state());
    world.cancel_weapon(Rules::default(), 2).unwrap();
    assert!(world.player(2).unwrap().weapon.binding.is_none());
    assert!(world.player(1).unwrap().weapon.binding.is_some());
    assert_eq!(
        before,
        std::array::from_fn(|i| world.weapon_randoms().weapons[i].state())
    );
    world.time_mut().calendar.game_time = 3.;
    world
        .run_player_action(Rules::default(), 1, true, true)
        .unwrap();
    assert_eq!(world.projectile_count(), 1);
    assert_eq!(world.player(1).unwrap().entity, first_entity);
    assert_eq!(world.player(2).unwrap().entity, second_entity);
}

#[test]
fn mining_publishes_the_break_and_revision_in_the_same_action() {
    let (mut world, mut actor) = fixture(9);
    actor.input.dig = true;
    actor.last_input = 90;
    world.set_tick(90);
    world.time_mut().calendar.game_time = 3.;
    let cell = aim_at_block(&mut world, &mut actor);
    let inventory = actor.view.inventory.slots.as_ptr();
    let entity = add_resident(&mut world, actor);
    world
        .run_player_action(
            Rules {
                survival: false,
                ..Default::default()
            },
            1,
            true,
            true,
        )
        .unwrap();
    let player = world.player(1).unwrap();
    assert_eq!(player.entity, entity);
    assert_eq!(player.view.inventory.slots.as_ptr(), inventory);
    assert_eq!(player.weapon.last_action, 3.);
    assert!(player.miner.cell.is_none());
    assert!(player.input.dig);
    assert_eq!(world.terrain().value(cell), 0);
    assert_eq!(world.revision(), 1);
    assert!(world.save_requested());
}

#[test]
fn held_touch_dig_retargets_outside_the_center_ray() {
    let (mut world, mut actor) = fixture(9);
    let center = aim_at_block(&mut world, &mut actor);
    let eye = Vec3::from_array(actor.view.position);
    let [left, right] = [center - IVec3::X, center + IVec3::X];
    let target = |cell: IVec3, revision| Input {
        active: true,
        dig: true,
        action_ray: ActionRay::Touch(
            (cell.as_vec3() + Vec3::splat(0.5) - eye)
                .normalize()
                .to_array(),
        ),
        target: Some(sc_world::protocol::Target {
            cell: cell.to_array(),
            value: 3,
            revision,
        }),
        ..Default::default()
    };
    world.terrain_mut().edit(left, 3);
    world.terrain_mut().edit(right, 3);
    actor.input = target(left, 0);
    let entity = add_resident(&mut world, actor);
    for (tick, time, cell) in [(90, 3., left), (102, 3.4, right)] {
        let input = target(
            cell,
            terrain_changes::chunk_revision(&world.world, sc_world::terrain::key(cell)),
        );
        assert!(validate_input(&input, false).is_ok());
        world.world.get_mut::<Controller>(entity).unwrap().input = input;
        world.set_tick(tick);
        world.time_mut().calendar.game_time = time;
        world
            .run_player_action(
                Rules {
                    survival: false,
                    ..default()
                },
                1,
                true,
                true,
            )
            .unwrap();
        assert_eq!(world.terrain().value(cell), 0);
        assert_eq!(world.terrain().value(center), 3);
    }
}

#[test]
fn held_creative_dig_advances_through_an_acknowledged_target_and_release_ends_the_hold() {
    let (mut world, mut actor) = fixture(9);
    actor.input.dig = true;
    let first = aim_at_block(&mut world, &mut actor);
    let second = first - IVec3::Z;
    let third = second - IVec3::Z;
    world.terrain_mut().edit(second, 3);
    world.terrain_mut().edit(third, 3);
    let entity = add_resident(&mut world, actor);
    let rules = || Rules {
        survival: false,
        ..Default::default()
    };
    for (tick, game_time, broken) in [(90, 3., first), (102, 3.4, second)] {
        world.set_tick(tick);
        world.time_mut().calendar.game_time = game_time;
        world.run_player_action(rules(), 1, true, true).unwrap();
        assert_eq!(world.terrain().value(broken), 0);
    }
    world.world.get_mut::<Controller>(entity).unwrap().input.dig = false;
    world.time_mut().calendar.game_time = 3.8;
    world.run_player_action(rules(), 1, true, true).unwrap();
    world.world.get_mut::<Controller>(entity).unwrap().input.dig = true;
    world.run_player_action(rules(), 1, true, true).unwrap();
    assert_eq!(
        world.terrain().value(third),
        3,
        "A new hold must validate its starting target"
    );
}

#[test]
fn off_center_touch_opened_workbench_validates_until_occluded() {
    let (mut world, mut actor) = fixture(0);
    let center = aim_at_block(&mut world, &mut actor);
    let bench = center + IVec3::X;
    let eye = Vec3::from_array(actor.view.position);
    world.terrain_mut().edit(center, 0);
    world.terrain_mut().edit(bench, 27);
    actor.input = sc_world::protocol::Input {
        active: true,
        yaw: actor.view.yaw,
        pitch: actor.view.pitch,
        use_item: true,
        action_ray: ActionRay::Touch(
            (bench.as_vec3() + Vec3::splat(0.5) - eye)
                .normalize()
                .to_array(),
        ),
        target: Some(sc_world::protocol::Target {
            cell: bench.to_array(),
            value: 27,
            revision: 0,
        }),
        ..Default::default()
    };
    add_resident(&mut world, actor);
    world
        .run_player_action(
            Rules {
                survival: true,
                ..Default::default()
            },
            1,
            true,
            true,
        )
        .unwrap();
    let table = world
        .table(&bench.to_array())
        .expect("off-center touch tap should open workbench");
    let target = sc_world::protocol::BenchTarget {
        cell: bench.to_array(),
        identity: table.identity,
    };
    assert!(world.validate_bench(1, &target, true).is_ok());

    world.terrain_mut().edit(bench + IVec3::Z, 3);
    assert!(world.validate_bench(1, &target, true).is_err());
}

#[test]
fn touch_short_tap_on_body_triggers_melee_without_changing_mouse_right_click() {
    let (mut world, mut attacker) = fixture(114);
    let mut target = attacker.clone();
    target.view.id = 2;
    target.view.name = "Target".into();
    target.view.position[2] -= 1.5;
    if let Some(body) = target.body.as_mut() {
        body.position[2] -= 1.5;
    }
    let eye = Vec3::from_array(attacker.view.position);
    let aim_dir = (Vec3::from_array(target.view.position) - eye)
        .normalize()
        .to_array();
    attacker.input = sc_world::protocol::Input {
        active: true,
        yaw: attacker.view.yaw,
        pitch: attacker.view.pitch,
        use_item: true,
        ..Default::default()
    };
    let entity = add_resident(&mut world, attacker);
    add_resident(&mut world, target);

    // Neither desktop view turns a right click into melee.
    assert!(matches!(
        world.resolve_interaction(1, true).unwrap(),
        interactions::Resolution::Done
    ));
    world.world.get_mut::<Controller>(entity).unwrap().input.action_ray = ActionRay::Center(aim_dir);
    assert!(matches!(
        world.resolve_interaction(1, true).unwrap(),
        interactions::Resolution::Done
    ));

    for (ray, survival) in [
        (ActionRay::View, false),
        (ActionRay::Center(aim_dir), true),
        (ActionRay::Center(aim_dir), false),
    ] {
        {
            let mut controller = world.world.get_mut::<Controller>(entity).unwrap();
            controller.input = Input {
                action_ray: ray,
                fire_weapon: true,
                active: true,
                ..default()
            };
        }
        assert!(matches!(
            world.resolve_interaction(1, survival).unwrap(),
            interactions::Resolution::Melee(request) if request.target == BodyId::Player(2)
        ));
        {
            let mut controller = world.world.get_mut::<Controller>(entity).unwrap();
            controller.input.fire_weapon = false;
            controller.input.dig = true;
        }
        assert!(matches!(
            world.resolve_interaction(1, survival).unwrap(),
            interactions::Resolution::Done
        ));
    }

    // Touch short tap on a body triggers melee.
    world.world.get_mut::<Controller>(entity).unwrap().input = Input {
        action_ray: ActionRay::Touch(aim_dir),
        active: true,
        use_item: true,
        ..default()
    };
    assert!(matches!(
        world.resolve_interaction(1, true).unwrap(),
        interactions::Resolution::Melee(request) if request.target == BodyId::Player(2)
    ));

    // Empty bucket (90) still milks instead of meleeing on touch tap.
    let mut equipment = world.world.get_mut::<Equipment>(entity).unwrap();
    equipment.inventory.slots.fill(Slot::default());
    assert!(equipment.inventory.add_slot(0, 90, 1));
    assert!(matches!(
        world.resolve_interaction(1, true).unwrap(),
        interactions::Resolution::Milk {
            target: BodyId::Player(2),
            ..
        }
    ));
}

fn saddle_scene(template: &str, survival: bool) -> (AuthorityWorld, u64) {
    let (mut world, mut actor) = fixture(158);
    if !survival {
        actor.view.inventory.enable_creative();
    }
    actor.input.use_item = true;
    actor.input.action_ray = ActionRay::Touch(Vec3::NEG_Z.to_array());
    add_resident(&mut world, actor);
    let id = world
        .spawn_creature_from_template(42, template, Vec3::new(0.5, 65., -3.), 1.2, 2.)
        .unwrap();
    (world, id)
}

#[test]
fn saddle_replaces_the_body_before_consuming_the_item() {
    for survival in [true, false] {
        let (mut world, id) = saddle_scene("Horse_Bay", survival);
        let velocity = [1., -2., 3.];
        world
            .configure_creature(id, |c| c.body.as_mut().unwrap().velocity = velocity)
            .unwrap();
        let old = world.creature(id).unwrap().entity;
        world
            .run_player_action(
                Rules {
                    survival,
                    ..default()
                },
                1,
                true,
                true,
            )
            .unwrap();
        assert!(world.world.get_entity(old).is_err());
        assert_eq!(world.creature_count(), 1);
        let new = world.creature(id).unwrap();
        assert_ne!(new.entity, old);
        assert_eq!(new.view.model, "Horse_Bay_Saddled");
        assert_eq!(new.view.yaw, 1.2);
        let body = new.body.as_ref().unwrap();
        assert_eq!(body.position, [0.5, 65., -3.]);
        assert_eq!(body.velocity, velocity);
        assert_eq!(new.model_state.as_ref().unwrap().spawn_duration, 0.);
        assert_eq!(
            world.player(1).unwrap().view.inventory.item(0),
            (!survival).then_some(158)
        );
        assert!(world.save_requested());
        assert!(world.outbox().iter().any(|(id, msg)| {
            *id == 1 && matches!(msg, sc_world::protocol::ServerMessage::Effect(name) if name == "place")
        }));
    }
}

#[test]
fn saddle_taps_stop_at_the_first_body_or_terrain_without_attacking() {
    for (template, health, blocked) in [
        ("Horse_Bay_Saddled", 1., false),
        ("Horse_Bay", 0., false),
        ("Zebra", 1., false),
        ("Camel", 1., true),
    ] {
        let (mut world, id) = saddle_scene(template, true);
        world
            .configure_creature(id, |c| c.view.health = health)
            .unwrap();
        let behind = world
            .spawn_creature_from_template(42, "Donkey", Vec3::new(0.5, 65., -4.), 0., 0.)
            .unwrap();
        if blocked {
            world.terrain_mut().edit(IVec3::new(0, 66, -1), 3);
        }
        let rules = Rules { survival: true, ..default() };
        let handled = world.run_world_interaction(rules, 1, true, true).unwrap();
        assert_eq!(handled, !blocked);
        assert_eq!(world.creature(id).unwrap().view.health, health);
        assert_eq!(world.creature(behind).unwrap().view.health, 1.);
        assert_eq!(world.player(1).unwrap().view.inventory.item(0), Some(158));
        assert!(!world.save_requested());
        assert!(world.outbox().is_empty());
    }
}

#[test]
fn boat_placement_uses_the_surface_hit_and_respects_inventory_and_limit() {
    for (value, survival, nearby) in [(3, true, 0), (18, false, 0), (18, true, 5), (3, true, 6)] {
        let (mut world, mut actor) = fixture(178);
        if !survival {
            actor.view.inventory.enable_creative();
        }
        let eye = Vec3::from_array(actor.view.position);
        let cell = eye.floor().as_ivec3() - IVec3::Y;
        world.terrain_mut().edit(cell, value);
        let hit = sc_world::raycast::action(
            world.terrain(),
            eye,
            Vec3::NEG_Y,
            Some(178),
            false,
            survival,
        )
        .unwrap();
        assert_eq!(hit.cell, cell);
        actor.input.use_item = true;
        actor.input.action_ray = ActionRay::Touch(Vec3::NEG_Y.to_array());
        actor.input.target = Some(sc_world::protocol::Target {
            cell: cell.to_array(),
            value,
            revision: 0,
        });
        add_resident(&mut world, actor);
        for i in 0..nearby {
            world
                .spawn_creature_from_template(
                    42,
                    "Boat",
                    hit.point + Vec3::X * (2. + i as f32),
                    0.,
                    0.,
                )
                .unwrap();
        }
        world
            .run_player_action(
                Rules {
                    survival,
                    ..default()
                },
                1,
                true,
                true,
            )
            .unwrap();
        let full = nearby == 6;
        assert_eq!(world.creature_count(), (nearby + 1).min(6));
        assert_eq!(
            world.player(1).unwrap().view.inventory.item(0),
            (full || !survival).then_some(178)
        );
        assert_eq!(world.save_requested(), !full);
        if full {
            assert!(world.outbox().iter().any(|(_, msg)| matches!(msg, sc_world::protocol::ServerMessage::Notification(text) if text == "Too many boats")));
        } else {
            let boat = world.creatures().next_back().unwrap();
            assert_eq!(boat.view.model, "Boat");
            assert_eq!(boat.view.position, hit.point.to_array());
            assert!((0. ..std::f32::consts::TAU).contains(&boat.view.yaw));
        }
    }
}

fn iron_armor(wear: u32) -> sc_world::clothing::State {
    let mut armor = sc_world::clothing::State::new(42);
    for piece in [10, 3, 4, 9] {
        let value = sc_world::item_damage::set(203 | (piece << 14), wear);
        armor.process_clothing(value, 1);
    }
    armor
}

#[test]
fn creative_machete_musket_and_thrown_spear_wear_villager_armor() {
    let loaded_musket = 212 | (15 << 14);
    for weapon in [124, loaded_musket, 82] {
        let (mut world, mut actor) = fixture(weapon);
        world.set_survival(false);
        world.time_mut().calendar.game_time = 3.;
        actor.view.inventory.enable_creative();
        let eye = Vec3::from_array(actor.view.position);
        let offset = if sc_world::slash::machete(weapon) {
            actor.input.fire_weapon = true;
            Vec3::NEG_Z * 1.4
        } else {
            actor.weapon.binding = Some((0, weapon));
            actor.weapon.direction = Vec3::NEG_Z;
            actor.weapon.state.start = Some(0.);
            Vec3::new(0.35, 0., -3.)
        };
        add_resident(&mut world, actor);
        let target = world.spawn_villager(eye + offset).unwrap();
        world
            .configure_player(target, |a| a.clothing = Some(iron_armor(0)))
            .unwrap();
        for _ in 0..20 {
            world.run_authority_tick().unwrap();
        }
        let villager = world.player(target).unwrap();
        let layers = &villager.view.clothes.layers;
        assert!(
            layers
                .iter()
                .flatten()
                .any(|&v| sc_world::item_damage::get(v) > 0),
            "weapon {weapon}"
        );
        assert_eq!(villager.view.health, 1.);
    }
}

#[test]
fn ownerless_bullets_break_worn_villager_armor_but_spare_creative_players() {
    let (mut world, actor) = fixture(124);
    world.set_survival(false);
    let eye = Vec3::from_array(actor.view.position);
    add_resident(&mut world, actor);
    let target = world.spawn_villager(eye + 3. * Vec3::X).unwrap();
    // Each worn piece can absorb 75 of the bullet's 80 power.
    let armor = iron_armor(4);
    for (id, speed) in [(1, -120.), (target, 120.)] {
        world
            .configure_player(id, |a| a.clothing = Some(armor.clone()))
            .unwrap();
        let bullet = sc_world::explosions::Debris {
            value: 214,
            position: (eye + 1.5 * Vec3::X).to_array(),
            velocity: [speed, 0., 0.],
            angular: [0.; 3],
            stop: 1,
            incendiary: false,
            trail: None,
        };
        world.add_projectile(bullet, 0., None).unwrap();
    }
    world.run_authority_tick().unwrap();
    let human = world.player(1).unwrap();
    // Even a protected hit rolls a body slot. A missed shot would leave this unchanged.
    assert_ne!(
        human.clothing.as_ref().unwrap().random.state(),
        armor.random.state()
    );
    assert_eq!(human.view.clothes.layers, armor.layers);
    assert_eq!(human.view.health, 1.);
    let villager = world.player(target).unwrap();
    assert_eq!(villager.view.clothes.layers.iter().flatten().count(), 3);
    assert!(0. < villager.view.health && villager.view.health < 1.);
}

#[test]
fn moving_machete_sweeps_two_wolves_and_wears_once() {
    let (mut world, mut actor) = fixture(124);
    actor.view.selected = 0;
    let owner = actor.view.id;
    add_resident(&mut world, actor);
    let wolves = [-0.02, 1.02].map(|x| {
        world
            .spawn_creature_from_template(42, "Wolf_Gray", Vec3::new(x, 65., -1.42), 0., 0.25)
            .unwrap()
    });
    let mut visible = false;
    for tick in 0..26 {
        let command = controls::Command {
            player: owner,
            sequence: tick + 1,
            tick: world.tick(),
            intent: sc_world::protocol::Intent::Input(Input {
                active: true,
                axes: [0., 0., -1.],
                pitch: -0.24,
                fire_weapon: tick == 2,
                ..default()
            }),
        };
        let (results, _) = world.run_control(
            world.active_rules(),
            world.phase_frame(),
            controls::Pass::Commands(vec![command]),
        );
        assert!(results.0[0].2.is_ok());
        world.run_authority_tick().unwrap();
        let player = world.player(owner).unwrap();
        let view = player.network_view(world.tick(), false);
        assert_eq!(view.slash, player.remote_view(world.tick()).slash);
        visible |= view.slash.is_some();
    }
    let player = world.player(owner).unwrap();
    assert!(visible && player.view.position[2] < 0.);
    let combat = player.combat.as_ref().unwrap();
    assert_eq!((combat.attempts, combat.hits), (1, 1));
    assert_eq!(player.view.inventory.item(0), Some(124 | (1 << 18)));
    for wolf in wolves {
        assert!(world.creature(wolf).unwrap().view.health < 1.);
    }
}

#[test]
fn machete_uses_touch_attack_and_ignores_legacy_dig() {
    let (mut world, mut actor) = fixture(124);
    actor.input.dig = true;
    let block = aim_at_block(&mut world, &mut actor);
    let entity = add_resident(&mut world, actor);
    let rules = || Rules {
        survival: false,
        ..Default::default()
    };
    world.time_mut().calendar.game_time = 3.;
    world.run_player_action(rules(), 1, true, true).unwrap();
    assert_eq!(world.terrain().value(block), 3);
    assert!(
        world
            .player(1)
            .unwrap()
            .network_view(world.tick(), false)
            .slash
            .is_none()
    );
    let mut controller = world.world.get_mut::<Controller>(entity).unwrap();
    controller.input.dig = false;
    controller.input.use_item = true;
    controller.input.action_ray = ActionRay::Touch([0., 0., -1.]);
    world.run_player_action(rules(), 1, true, true).unwrap();
    assert!(
        world
            .player(1)
            .unwrap()
            .network_view(world.tick(), false)
            .slash
            .is_some()
    );
    let (_, results) = world.run_control(
        world.active_rules(),
        world.phase_frame(),
        controls::Pass::Connections(vec![controls::Change {
            player: 1,
            connection: controls::Connection::Left,
        }]),
    );
    assert!(results.0[0].1.is_ok());
    assert!(
        world
            .player(1)
            .unwrap()
            .network_view(world.tick(), false)
            .slash
            .is_none()
    );
}

#[test]
fn center_attack_never_breaks_a_block_and_holding_can_mine_even_with_a_blade() {
    for item in [0, 9, 124] {
        let (mut world, mut actor) = fixture(item);
        if item == 0 {
            actor.view.inventory.slots.fill(Slot::default());
        }
        let block = aim_at_block(&mut world, &mut actor);
        actor.input.action_ray = ActionRay::Center(Vec3::NEG_Z.to_array());
        actor.input.fire_weapon = item != 124;
        let entity = add_resident(&mut world, actor);
        let rules = || Rules {
            survival: false,
            ..default()
        };
        world.set_tick(1);
        world.time_mut().calendar.game_time = 3.;
        world.run_player_action(rules(), 1, true, true).unwrap();
        assert_eq!(world.terrain().value(block), 3);
        if item == 0 {
            let fist = sc_world::slash::Moves::bundled().fist;
            assert_eq!(
                world
                    .player(1)
                    .unwrap()
                    .network_view(1, false)
                    .slash
                    .unwrap()
                    .clip,
                fist
            );
            world.set_step_delta(fist.duration);
            world.run_player_action(rules(), 1, true, true).unwrap();
            world.set_step_delta(DT);
        } else if item != 124 {
            assert!(world.player(1).unwrap().view.poking > 0.);
        }
        world.world.get_mut::<Controller>(entity).unwrap().input.dig = true;
        world.set_tick(16);
        world.time_mut().calendar.game_time = 3.5;
        world.run_player_action(rules(), 1, true, true).unwrap();
        assert_eq!(world.terrain().value(block), 0);
    }
}

fn swing_step(
    world: &mut AuthorityWorld,
    entity: Entity,
    fire: bool,
) -> Option<sc_world::slash::View> {
    let tick = world.tick() + 1;
    world.set_tick(tick);
    world.set_step_delta(DT);
    world.time_mut().calendar.game_time += f64::from(DT);
    let mut controller = world.world.get_mut::<Controller>(entity).unwrap();
    controller.last_input = tick;
    controller.input.fire_weapon = fire;
    world
        .run_player_action(
            Rules {
                survival: true,
                ..default()
            },
            1,
            true,
            true,
        )
        .unwrap();
    world.player(1).unwrap().network_view(tick, false).slash
}

#[test]
fn machete_buffers_one_click_and_resets_after_a_pause() {
    let (mut world, actor) = fixture(124);
    let entity = add_resident(&mut world, actor);
    let clips = sc_world::slash::Moves::bundled().machete;
    for (index, clip) in clips.into_iter().enumerate() {
        let view = swing_step(&mut world, entity, index == 0).unwrap();
        assert_eq!(view.clip, clip);
        let start = world.tick();
        for _ in 0..2 {
            swing_step(&mut world, entity, index < 3);
        }
        while swing_step(&mut world, entity, false).is_some() {}
        let interval = (world.tick() + 1 - start) as f32 * DT;
        assert!((0.66..0.66 + DT).contains(&interval));
    }
    for _ in 0..10 {
        assert!(swing_step(&mut world, entity, false).is_none());
    }
    assert_eq!(
        world.player(1).unwrap().combat.as_ref().unwrap().attempts,
        4
    );
    assert_eq!(swing_step(&mut world, entity, true).unwrap().clip, clips[0]);
    while swing_step(&mut world, entity, false).is_some() {}
    for _ in 0..10 {
        swing_step(&mut world, entity, false);
    }
    assert_eq!(swing_step(&mut world, entity, true).unwrap().clip, clips[0]);
}

#[test]
fn buffered_machete_keeps_the_touch_direction() {
    let (mut world, actor) = fixture(124);
    let entity = add_resident(&mut world, actor);
    swing_step(&mut world, entity, true);
    let mut controller = world.world.get_mut::<Controller>(entity).unwrap();
    controller.input.use_item = true;
    controller.input.action_ray = ActionRay::Touch([0.6, 0., -0.8]);
    swing_step(&mut world, entity, false);
    world.world.get_mut::<Controller>(entity).unwrap().input.action_ray = ActionRay::View;
    while swing_step(&mut world, entity, false).is_some() {}
    let next = swing_step(&mut world, entity, false).unwrap();
    assert!((next.yaw + 0.6f32.asin()).abs() < 1e-5);
}

fn standing_target(world: &mut AuthorityWorld, mut actor: Actor, id: PlayerId, x: f32, distance: f32) {
    actor.view.id = id;
    actor.view.position[0] = x;
    actor.view.position[2] -= distance;
    let body = sc_world::locomotion::Body::from_eye(actor.view.position.into());
    let initial = body.position;
    actor.body = Some(body);
    let entity = add_resident(world, actor);
    world.world.get_mut::<IntegrationResult>(entity).unwrap().initial = initial;
}

#[test]
fn broken_machete_cancels_the_buffered_swing() {
    use sc_world::item_damage::{properties, set};
    let (mut world, actor) = fixture(set(124, properties(124).durability as u32));
    standing_target(&mut world, actor.clone(), 2, 0.5, 1.2);
    let entity = add_resident(&mut world, actor);
    for tick in 0..25 {
        // The first cut breaks the blade. Trying to punch cannot skip recovery.
        let swing = swing_step(&mut world, entity, tick < 2 || tick == 12);
        if world.player(1).unwrap().view.inventory.item(0).is_none() {
            assert!(swing.is_none());
        }
    }
    let owner = world.player(1).unwrap();
    assert_eq!(owner.view.inventory.item(0), None);
    assert_eq!(owner.combat.as_ref().unwrap().attempts, 1);
}

#[test]
fn empty_hand_hits_two_bodies_once_and_plays_one_swoosh() {
    let (mut world, mut actor) = fixture(0);
    actor.view.inventory.slots.fill(Slot::default());
    for (id, x) in [(2, 0.32), (3, 0.88)] {
        standing_target(&mut world, actor.clone(), id, x, 0.75);
    }
    let entity = add_resident(&mut world, actor);
    assert_eq!(
        swing_step(&mut world, entity, true).unwrap().clip,
        sc_world::slash::Moves::bundled().fist
    );
    while swing_step(&mut world, entity, false).is_some() {}
    let owner = world.player(1).unwrap();
    let combat = owner.combat.as_ref().unwrap();
    assert_eq!((combat.attempts, combat.hits), (1, 1));
    assert_eq!(owner.view.inventory.item(0), None);
    for id in [2, 3] {
        assert!(world.player(id).unwrap().view.health < 1.);
    }
    let pitches: Vec<_> = world
        .outbox()
        .iter()
        .filter_map(|(id, message)| match message {
            sc_world::protocol::ServerMessage::MaterialSound(sound)
                if *id == 1 && sound.name == "Audio/Swoosh" =>
            {
                Some(sound.pitch)
            }
            _ => None,
        })
        .collect();
    assert_eq!(pitches.len(), 1);
    assert!((-0.2..=0.2).contains(&pitches[0]));
}
