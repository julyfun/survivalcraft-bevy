use super::*;
use crate::{authority::Actor, inventory::Slot, noise::Random};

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
    world.set_catalog(Catalog::load(std::path::Path::new("assets")).unwrap());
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
    actor.input.target = Some(crate::protocol::Target {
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
                *id == 1 && matches!(event, crate::protocol::ServerMessage::Effect(name) if name == "place")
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
        *player == 1 && matches!(event, crate::protocol::ServerMessage::MaterialSound(_))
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
