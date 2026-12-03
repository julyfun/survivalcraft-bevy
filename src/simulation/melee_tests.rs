use super::*;
use crate::simulation::tests::{fixture, model_creature};

fn request(player: PlayerId, target: BodyId) -> Request {
    Request {
        player,
        target,
        point: Vec3::new(0.5, 66., -0.5),
        direction: Vec3::NEG_Z,
    }
}
fn armed() -> (App, crate::authority::Actor) {
    let (mut app, mut actor) = fixture();
    actor.view.inventory.add_slot(0, 29, 1);
    actor.view.level = 20.;
    app.world_mut().resource_mut::<Rules>().seed = 42;
    app.world_mut().resource_mut::<Frame>().game_time = 10.;
    (app, actor)
}
fn run(app: &mut App, request: Request) -> Report {
    app.world_mut().resource_mut::<Requests>().0.push(request);
    app.world_mut().run_schedule(MeleeStep);
    app.world_mut()
        .resource_mut::<Events>()
        .results
        .pop()
        .unwrap()
        .unwrap()
}

#[test]
fn ecs_melee_source_rng_statistics_and_wear_match_the_original_swing_kernel() {
    let (mut app, actor) = armed();
    let strength = actor.level_factors(2).strength;
    let source = spawn_player(app.world_mut(), actor, true).unwrap();
    let mut creature = model_creature(7, "Cow_Brown", [0.5, 65., -1.]);
    creature.view.health = 0.0001;
    creature.body.as_mut().unwrap().velocity = [0.; 3];
    spawn_creature(app.world_mut(), creature).unwrap();
    let mut expected = combat::Miner::new(42 ^ 1 ^ 0x4d454c45);
    expected.dig_blocked = true;
    let metadata = combat::Profiles::load().unwrap();
    let swing = expected
        .hit_with(
            metadata.data(),
            &combat::Hit {
                time: 10.,
                item: 29,
                power: metadata.data().profiles["Player"].power,
                strength,
                target_velocity: Vec3::ZERO,
                player: true,
                sufficient: true,
            },
        )
        .unwrap();
    assert!(swing.hit);
    let report = run(&mut app, request(1, BodyId::Creature(7)));
    let attempt = report.attempt.unwrap();
    assert_eq!(attempt.swing.power, swing.power);
    assert_eq!(attempt.swing.swoosh, swing.swoosh);
    assert!(report.damage.unwrap().outcome.killed);
    expected.kills += 1;
    let actions = app.world().get::<Actions>(source).unwrap();
    assert_eq!(
        serde_json::to_value(actions.combat.as_ref().unwrap()).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
    let worn = app
        .world()
        .get::<Equipment>(source)
        .unwrap()
        .inventory
        .slot(0);
    assert_eq!(worn.value, crate::item_damage::damage(29, 1));
    assert_eq!(worn.count, 1);
    assert_eq!(
        app.world()
            .get::<PlayerProjection>(source)
            .unwrap()
            .0
            .poking,
        actions.miner.phase
    );
    let random = actions.combat.as_ref().unwrap().random.state();
    app.world_mut().resource_mut::<Frame>().game_time = 10.66;
    let cooldown = run(&mut app, request(1, BodyId::Creature(7)));
    assert!(cooldown.attempt.is_none());
    assert_eq!(
        app.world()
            .get::<Actions>(source)
            .unwrap()
            .combat
            .as_ref()
            .unwrap()
            .random
            .state(),
        random
    );
    assert_eq!(
        app.world()
            .get::<Equipment>(source)
            .unwrap()
            .inventory
            .slot(0),
        worn
    );
}

#[test]
fn ecs_melee_misses_do_not_wear_tools_but_disabled_pvp_hits_do() {
    let metadata = combat::Profiles::load().unwrap();
    let seed = (0..100)
        .find(|seed| {
            let mut miner = combat::Miner::new(seed ^ 1 ^ 0x4d454c45);
            !miner
                .hit_with(
                    metadata.data(),
                    &combat::Hit {
                        time: 10.,
                        item: 29,
                        power: 1.,
                        strength: 1.,
                        target_velocity: Vec3::X * 2.,
                        player: true,
                        sufficient: true,
                    },
                )
                .unwrap()
                .hit
        })
        .unwrap();
    let (mut app, actor) = armed();
    let source = spawn_player(app.world_mut(), actor, true).unwrap();
    let mut target = model_creature(7, "Cow_Brown", [0.5, 65., -1.]);
    target.body.as_mut().unwrap().velocity = [2., 0., 0.];
    spawn_creature(app.world_mut(), target).unwrap();
    app.world_mut().resource_mut::<Rules>().seed = seed;
    let miss = run(&mut app, request(1, BodyId::Creature(7)));
    assert!(!miss.attempt.unwrap().swing.hit);
    assert!(miss.damage.is_none());
    assert_eq!(
        app.world()
            .get::<Equipment>(source)
            .unwrap()
            .inventory
            .slot(0)
            .value,
        29
    );
    assert!(app.world().resource::<strikes::State>().0.is_none());
    let (mut app, actor) = armed();
    let mut target = actor.clone();
    target.view.id = 2;
    target.body.as_mut().unwrap().position[2] = -1.;
    let source = spawn_player(app.world_mut(), actor, true).unwrap();
    let target = spawn_player(app.world_mut(), target, true).unwrap();
    app.world_mut()
        .resource_mut::<strikes::Policy>()
        .friendly_fire = false;
    let blocked = run(&mut app, request(1, BodyId::Player(2)));
    assert!(blocked.attempt.unwrap().swing.hit);
    assert!(blocked.damage.unwrap().blocked);
    assert_eq!(app.world().get::<Life>(target).unwrap().health, 1.);
    assert_eq!(
        app.world()
            .get::<Equipment>(source)
            .unwrap()
            .inventory
            .slot(0)
            .value,
        crate::item_damage::damage(29, 1)
    );
    assert_eq!(
        app.world()
            .get::<Actions>(source)
            .unwrap()
            .combat
            .as_ref()
            .unwrap()
            .kills,
        0
    );
}

#[test]
fn ecs_melee_later_attackers_cannot_swing_after_an_earlier_command_kills_them() {
    let (mut app, actor) = armed();
    let mut second = actor.clone();
    second.view.id = 2;
    second.view.health = 0.0001;
    second.body.as_mut().unwrap().position[2] = -1.;
    let first = spawn_player(app.world_mut(), actor, true).unwrap();
    let second = spawn_player(app.world_mut(), second, true).unwrap();
    app.world_mut().resource_mut::<Requests>().0 =
        vec![request(1, BodyId::Player(2)), request(2, BodyId::Player(1))];
    app.world_mut().run_schedule(MeleeStep);
    let mut events = std::mem::take(&mut *app.world_mut().resource_mut::<Events>());
    let second_report = events.results.pop().unwrap().unwrap();
    let first_report = events.results.pop().unwrap().unwrap();
    assert!(first_report.damage.unwrap().outcome.killed);
    assert!(second_report.attempt.is_none());
    assert_eq!(app.world().get::<Life>(second).unwrap().health, 0.);
    assert_eq!(app.world().get::<Life>(first).unwrap().health, 1.);
    assert!(app.world().get::<Actions>(second).unwrap().combat.is_none());
}

#[test]
fn ecs_melee_reads_component_inventory_and_injected_tool_requirements() {
    let (mut app, actor) = armed();
    let source = spawn_player(app.world_mut(), actor, true).unwrap();
    let mut target = model_creature(7, "Cow_Brown", [0.5, 65., -1.]);
    target.body.as_mut().unwrap().velocity = [0.; 3];
    spawn_creature(app.world_mut(), target).unwrap();
    let mut json: serde_json::Value =
        serde_json::from_str(include_str!("../data/miner24.json")).unwrap();
    let block = json["blocks"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| p["id"] == 29)
        .unwrap();
    block["level"] = 50.into();
    app.insert_resource(crate::miner::Profiles::from_json(&json.to_string()).unwrap());
    let mut projection = app.world_mut().get_mut::<PlayerProjection>(source).unwrap();
    projection.0.level = 999.;
    projection.0.selected = 9;
    projection.0.health = 0.;
    let failed = run(&mut app, request(1, BodyId::Creature(7)));
    let attempt = failed.attempt.unwrap();
    assert!(attempt.swing.insufficient);
    assert_eq!((attempt.item, attempt.required_level), (29, 50));
    assert!(failed.damage.is_none());
    let actions = app.world().get::<Actions>(source).unwrap();
    assert_eq!(actions.combat.as_ref().unwrap().attempts, 0);
    assert_eq!(actions.combat.as_ref().unwrap().last, 10.);
    assert_eq!(
        app.world()
            .get::<Equipment>(source)
            .unwrap()
            .inventory
            .slot(0)
            .value,
        29
    );
}

#[test]
fn ecs_melee_preserves_other_damage_queues_and_ignores_cold_or_missing_bodies() {
    let (mut app, actor) = armed();
    let source = spawn_player(app.world_mut(), actor, true).unwrap();
    let target = spawn_creature(
        app.world_mut(),
        model_creature(7, "Cow_Brown", [0.5, 65., -1.]),
    )
    .unwrap();
    app.world_mut().entity_mut(target).insert(BodyPending);
    app.world_mut()
        .resource_mut::<strikes::Requests>()
        .0
        .push(strikes::Request {
            target: BodyId::Creature(7),
            source: None,
            power: 1.,
            direction: Vec3::X,
            melee: false,
            experience: false,
        });
    app.world_mut()
        .resource_mut::<strikes::Events>()
        .results
        .push(Ok(None));
    let cold = run(&mut app, request(1, BodyId::Creature(7)));
    assert!(cold.attempt.is_none());
    assert!(app.world().get::<Actions>(source).unwrap().combat.is_none());
    assert_eq!(app.world().resource::<strikes::Requests>().0.len(), 1);
    assert_eq!(app.world().resource::<strikes::Events>().results.len(), 1);
    assert!(app.world().resource::<strikes::State>().0.is_none());
    let missing = run(&mut app, request(1, BodyId::Creature(999)));
    assert!(missing.attempt.is_none());
    let self_hit = run(&mut app, request(1, BodyId::Player(1)));
    assert!(self_hit.attempt.is_none());
}

#[test]
fn ecs_melee_adapter_moves_player_containers_without_copying_and_preserves_stats_on_reload() {
    let (_, mut actor) = armed();
    actor.view.personal_crafting.slots[0] = crate::inventory::Slot { value: 2, count: 3 };
    let inventory = actor.view.inventory.slots.as_ptr();
    let crafting = actor.view.personal_crafting.slots.as_ptr();
    let mut target = model_creature(7, "Cow_Brown", [0.5, 65., -1.]);
    target.body.as_mut().unwrap().velocity = [0.; 3];
    let mut world = AuthorityWorld::new().unwrap();
    let output = world
        .melee(
            Rules {
                seed: 42,
                ..Default::default()
            },
            Frame {
                game_time: 10.,
                ..Default::default()
            },
            Batch {
                requests: vec![request(1, BodyId::Creature(7))],
                players: BTreeMap::from([(1, actor)]),
                creatures: vec![target],
                shared: None,
                policy: strikes::Policy::default(),
            },
        )
        .unwrap();
    assert!(output.events.results[0].as_ref().unwrap().damage.is_some());
    let actor = output.players.into_values().next().unwrap();
    assert_eq!(actor.view.inventory.slots.as_ptr(), inventory);
    assert_eq!(actor.view.personal_crafting.slots.as_ptr(), crafting);
    assert_eq!(actor.view.personal_crafting.slots[0].count, 3);
    let bytes = serde_json::to_vec(&actor).unwrap();
    let restored: crate::authority::Actor = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        serde_json::to_value(&restored.combat).unwrap(),
        serde_json::to_value(&actor.combat).unwrap()
    );
    assert_eq!(
        restored.view.inventory.slot(0),
        actor.view.inventory.slot(0)
    );
    assert!(world.world.resource::<Identities>().players.is_empty());
    assert!(world.world.resource::<Identities>().creatures.is_empty());
}

#[test]
fn ecs_melee_body_selection_stops_digging_even_beyond_strike_range() {
    let (mut app, mut actor) = armed();
    actor.miner.cell = Some([0, 64, 0]);
    actor.view.mining = Some(([0, 64, 0], 0.5));
    let source = spawn_player(app.world_mut(), actor, true).unwrap();
    spawn_creature(
        app.world_mut(),
        model_creature(7, "Cow_Brown", [0.5, 65., -3.]),
    )
    .unwrap();
    let mut far = request(1, BodyId::Creature(7));
    far.point.z = -3.;
    let report = run(&mut app, far);
    assert!(report.attempt.is_none() && report.damage.is_none());
    let actions = app.world().get::<Actions>(source).unwrap();
    assert!(actions.miner.cell.is_none());
    let combat = actions.combat.as_ref().unwrap();
    assert!(combat.dig_blocked);
    assert_eq!((combat.attempts, combat.last), (0, 0.));
    assert_eq!(
        combat.random.state(),
        combat::Miner::new(42 ^ 1 ^ 0x4d454c45).random.state()
    );
    assert!(
        app.world()
            .get::<PlayerProjection>(source)
            .unwrap()
            .0
            .mining
            .is_none()
    );
    assert_eq!(
        app.world()
            .get::<Equipment>(source)
            .unwrap()
            .inventory
            .slot(0)
            .value,
        29
    );
    assert!(app.world().resource::<strikes::State>().0.is_none());
}

#[test]
fn mining_catalog_rejects_bad_data_and_shares_validated_metadata() {
    let first = crate::miner::Profiles::load().unwrap();
    let second = crate::miner::Profiles::load().unwrap();
    assert!(std::ptr::eq(first.all(), second.all()));
    assert!(crate::miner::Profiles::from_json("{").is_err());
    for change in 0..4 {
        let mut bad: serde_json::Value =
            serde_json::from_str(include_str!("../data/miner24.json")).unwrap();
        match change {
            0 => bad["blocks"] = serde_json::json!([]),
            1 => bad["blocks"][0]["method"] = 9.into(),
            2 => bad["blocks"][1]["id"] = bad["blocks"][0]["id"].clone(),
            _ => bad["blocks"][0]["power"] = serde_json::json!([-1., 1., 1.]),
        }
        assert!(crate::miner::Profiles::from_json(&bad.to_string()).is_err());
    }
    assert!(first.sufficient(999, 1., false, true));
}
