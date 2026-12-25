use super::*;
use crate::authority::Actor;
use sc_world::{
    creature_chase,
    protocol::Input,
};

fn scene() -> (App, Actor) {
    let (mut app, mut actor) = crate::simulation::tests::fixture();
    app.world_mut()
        .insert_resource(Catalog::load(std::path::Path::new("assets")).unwrap());
    app.world_mut().insert_resource(brains::Policy {
        enabled: true,
        sky: 1.,
    });
    app.world_mut().resource_mut::<Rules>().seed = 42;
    actor.input = Input {
        active: true,
        axes: [0.3, 0., -0.4],
        ..Default::default()
    };
    actor.body.as_mut().unwrap().standing = Some(2);
    actor.view.inventory.add_slot(3, 2, 17);
    (app, actor)
}
fn populate(app: &mut App, actor: Actor) {
    let mut offline = actor.clone();
    offline.view.id = 2;
    offline.view.name = "Offline".into();
    offline.view.position = [50., 80., 50.];
    offline.body = None;
    spawn_player(app.world_mut(), offline, false).unwrap();
    spawn_player(app.world_mut(), actor, true).unwrap();
    for (id, name, at) in [
        (99, "Ostrich", [5.5, 65., 3.5]),
        (7, "Cow_Brown", [2.5, 65., 2.5]),
        (4, "Bull_Brown", [2.5, 65., 4.5]),
        (900, "Wolf_Gray", [0.5, 65., 1.5]),
        (20, "Duck", [4.5, 65., 4.5]),
    ] {
        let profile = app.world().resource::<Catalog>().creatures.bodies[name];
        let (mut creature, _) = CreatureBundle::born(CreatureBirth {
            defs: &app.world().resource::<Catalog>().creatures,
            id,
            template: name,
            position: Vec3::from_array(at),
            yaw: 0.,
            duration: 2.,
            seed: 42,
            age: 0.,
            profile,
        })
        .into_record()
        .unwrap();
        creature.body.as_mut().unwrap().standing = Some(2);
        spawn_creature(app.world_mut(), creature).unwrap();
    }
    let target = brains::body_frame(app.world(), BodyId::Player(1)).unwrap();
    let wolf = app.world().resource::<Identities>().creatures[&900];
    let mut chase = creature_chase::State::new(7);
    chase.attack(&target, 20., 30., true);
    app.world_mut()
        .get_mut::<CreatureBehavior>(wolf)
        .unwrap()
        .navigation
        .as_mut()
        .unwrap()
        .chase = Some(chase);
    app.world_mut()
        .get_mut::<CreatureModel>(wolf)
        .unwrap()
        .0
        .as_mut()
        .unwrap()
        .hit = true;
    app.world_mut().resource_mut::<items::Pool>().0.add(
        2,
        3,
        [5., 65., 5.],
        Some([0.; 3]),
        None,
        0.,
    );
}
fn clock(app: &mut App, tick: u64) {
    app.world_mut().insert_resource(Frame {
        tick,
        age: 2. + tick as f64 / 30.,
        game_time: 2. + tick as f64 / 30.,
        ..Default::default()
    });
}

// A test-only reconstruction of the removed production boundary. The original
// component systems run unchanged on both sides; only residency differs.
fn separated(world: &mut World) {
    world.run_schedule(brains::BrainStep);
    assert!(world.resource::<brains::Events>().error.is_none());
    let players: Vec<_> = world
        .query_filtered::<&Identity, With<Simulated>>()
        .iter(world)
        .filter_map(|id| match id.id {
            BodyId::Player(id) => Some(id),
            _ => None,
        })
        .collect();
    let players: Vec<_> = players
        .into_iter()
        .map(|id| take_player(world, id).unwrap().0)
        .collect();
    let mut creatures = Vec::new();
    while let Some(id) = world
        .resource::<Identities>()
        .creatures
        .keys()
        .next()
        .copied()
    {
        creatures.push(take_creature(world, id).unwrap().0);
    }
    for player in players {
        spawn_player(world, player, true).unwrap();
    }
    for creature in creatures {
        spawn_creature(world, creature).unwrap();
    }
    world.run_schedule(motion::MotionStep);
    footfalls::tests::legacy_before_models(world);
    let mut creatures = Vec::new();
    while let Some(id) = world
        .resource::<Identities>()
        .creatures
        .keys()
        .next()
        .copied()
    {
        creatures.push(take_creature(world, id).unwrap().0);
    }
    for (index, creature) in creatures.into_iter().enumerate() {
        let entity = spawn_creature(world, creature).unwrap();
        world.entity_mut(entity).insert(CreatureOrder(index as u64));
    }
    world.run_schedule(models::ModelsStep);
    footfalls::tests::legacy_after_models(world);
}
fn state(world: &mut World) -> serde_json::Value {
    let mut actors = BTreeMap::new();
    let mut creatures = BTreeMap::new();
    for (entity, id, body) in world
        .query::<(Entity, &Identity, &PhysicalBody)>()
        .iter(world)
    {
        match id.id {
            BodyId::Player(id) => {
                actors.insert(id, serde_json::json!({
                "actor": actor_snapshot(world, entity).unwrap(), "body": format!("{:?}", body.body),
                "footsteps": world.get::<Actions>(entity).map(|a| (a.footsteps.phase, a.footsteps.movement))
            }));
            }
            BodyId::Creature(id) => {
                creatures.insert(id, serde_json::json!({
                "creature": creature_snapshot(world, entity).unwrap(), "body": format!("{:?}", body.body),
                "brain": format!("{:?}", world.get::<CreatureBehavior>(entity).unwrap().navigation)
            }));
            }
        }
    }
    let mut items: Vec<_> = world
        .query::<&items::DroppedItem>()
        .iter(world)
        .map(|item| (item.order, item.state.clone()))
        .collect();
    items.sort_by_key(|(order, _)| *order);
    let motion = world.resource::<motion::Events>();
    let feet: Vec<_> = motion
        .footsteps
        .iter()
        .map(|f| {
            (
                f.material,
                &f.custom,
                f.wetness,
                f.position.to_array(),
                f.loudness,
            )
        })
        .collect();
    let events = world.resource::<brains::Events>();
    serde_json::json!({
        "players": actors, "creatures": creatures, "items": items,
        "feet": feet, "listeners": motion.listeners.iter().map(|(id, at)| (*id, at.to_array())).collect::<Vec<_>>(),
        "contacts": format!("{:?}", motion.contacts), "crushed": motion.crushed,
        "messages": events.messages, "save": events.save, "error": events.error,
        "paths_completed": world.resource::<brains::Paths>().0.completed,
        "combat": world.resource::<strikes::State>().0,
        "audio": world.resource::<reactions::Audio>().0,
        "footstep_messages": world.resource::<footfalls::Events>().messages,
        "model_error": world.resource::<models::Events>().error,
    })
}

#[derive(Resource, Default)]
struct Residency {
    before: BTreeMap<BodyId, Entity>,
    after: BTreeMap<BodyId, Entity>,
}
fn before_motion(bodies: Query<(Entity, &Identity)>, mut trace: ResMut<Residency>) {
    trace.before = bodies.iter().map(|(entity, id)| (id.id, entity)).collect();
}
fn after_motion(bodies: Query<(Entity, &Identity)>, mut trace: ResMut<Residency>) {
    trace.after = bodies.iter().map(|(entity, id)| (id.id, entity)).collect();
}

#[test]
fn continuous_actor_schedule_matches_the_old_boundary_for_health_body_rng_and_effects() {
    let (mut resident, actor) = scene();
    let (mut reference, _) = scene();
    populate(&mut resident, actor.clone());
    populate(&mut reference, actor);
    resident.init_resource::<Residency>().add_systems(
        ActorsStep,
        (
            before_motion.after(Phase::Brains).before(Phase::Drive),
            after_motion.after(Phase::Models),
        ),
    );
    let initial: BTreeMap<_, _> = resident
        .world_mut()
        .query::<(Entity, &Identity)>()
        .iter(resident.world())
        .map(|(e, id)| (id.id, e))
        .collect();
    let mut sounds = 0;
    for tick in 1..=180 {
        clock(&mut resident, tick);
        clock(&mut reference, tick);
        resident.world_mut().run_schedule(ActorsStep);
        separated(reference.world_mut());
        assert_eq!(
            state(resident.world_mut()),
            state(reference.world_mut()),
            "frame {tick}"
        );
        sounds += resident
            .world()
            .resource::<footfalls::Events>()
            .messages
            .len();
        let trace = resident.world().resource::<Residency>();
        assert_eq!(trace.before, initial);
        assert_eq!(trace.after, initial);
    }
    assert!(sounds > 0);
    let player = initial[&BodyId::Player(1)];
    assert!(resident.world().get::<Life>(player).unwrap().health < 1.);
    assert_ne!(
        resident
            .world()
            .get::<PhysicalBody>(player)
            .unwrap()
            .body
            .position[0],
        0.5
    );
    let offline = initial[&BodyId::Player(2)];
    assert!(resident.world().get::<BodyPending>(offline).is_some());
    assert_eq!(resident.world().get::<Life>(offline).unwrap().health, 1.);
}

#[test]
fn brain_failure_stops_motion_and_clears_previous_motion_events_without_replacing_entities() {
    let (mut app, actor) = scene();
    populate(&mut app, actor);
    clock(&mut app, 1);
    app.world_mut().run_schedule(ActorsStep);
    let ids = app.world().resource::<Identities>().players.clone();
    let at = app
        .world()
        .get::<PhysicalBody>(ids[&1])
        .unwrap()
        .body
        .position;
    app.world_mut()
        .resource_mut::<motion::Events>()
        .crushed
        .push(1);
    app.world_mut().resource_mut::<Frame>().game_time = f64::NAN;
    app.world_mut().run_schedule(ActorsStep);
    assert!(app.world().resource::<brains::Events>().error.is_some());
    assert_eq!(app.world().resource::<Identities>().players, ids);
    assert_eq!(
        app.world()
            .get::<PhysicalBody>(ids[&1])
            .unwrap()
            .body
            .position,
        at
    );
    let events = app.world().resource::<motion::Events>();
    assert!(
        events.crushed.is_empty()
            && events.contacts.is_empty()
            && events.footsteps.is_empty()
            && events.listeners.is_empty()
    );
}
