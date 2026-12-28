//! Original collision callbacks run against canonical bodies and behavior state.
use super::{entities::*, *};
use sc_world::{
    creature_chase,
    creature_escape,
    creature_motion::Rotation,
    creatures::CreatureDefs,
};

pub fn configure(app: &mut App) {
    app.add_systems(AuthorityStep, react.in_set(FixturePhase::Contacts));
}

type FrameData = (
    &'static Identity,
    &'static PhysicalBody,
    &'static Life,
    Option<&'static CharacterValues>,
    Option<&'static CreatureIdentity>,
    Option<&'static CreatureBehavior>,
    Option<&'static CreatureFacing>,
);
type ContactData = (
    &'static CreatureIdentity,
    &'static CreatureFacing,
    &'static mut CreatureBehavior,
);
type Geometry<'w, 's> = Query<'w, 's, FrameData, With<Simulated>>;
type Behaviors<'w, 's> = Query<'w, 's, ContactData, With<Simulated>>;

fn body_frame(data: FrameDataItem<'_>, defs: &CreatureDefs) -> Option<creature_chase::Body> {
    let (identity, physical, life, values, creature, behavior, facing) = data;
    let body = &physical.body;
    let (min, max) = body.bounds();
    let position = Vec3::from_array(body.position);
    let (eye, rotation, category, player) = match identity.id {
        BodyId::Player(_) => {
            let yaw = values?.yaw;
            (
                body.eye_with_yaw(yaw),
                Rotation::yaw(yaw),
                defs.combat.get("Player")?.category,
                true,
            )
        }
        BodyId::Creature(_) => {
            let creature = creature?;
            let yaw = facing?.0;
            let rotation = behavior?
                .navigation
                .as_ref()
                .map_or_else(|| Rotation::yaw(yaw), |n| n.rotation);
            let axes = rotation.axes();
            let eye = if defs.fish.contains_key(&creature.model) {
                sc_world::fish_model::eye(position, axes[1], rotation.forward(), body.profile.size)
            } else {
                position
                    + axes[1] * 0.95 * body.profile.size[1]
                    + rotation.forward() * 0.45 * body.profile.size[2]
            };
            (
                eye,
                rotation,
                defs.escape.get(&creature.model).map_or(2, |p| p.category),
                false,
            )
        }
    };
    Some(creature_chase::Body {
        id: identity.id,
        position,
        velocity: Vec3::from_array(body.velocity),
        min,
        max,
        eye,
        rotation,
        category,
        player,
        added: true,
        health: life.health,
        immersion: body.immersion_depth,
        parent: None,
        standing: body.standing_body,
        hash: creature_chase::body_hash(identity.id),
    })
}

type FrameDataItem<'a> = (
    &'a Identity,
    &'a PhysicalBody,
    &'a Life,
    Option<&'a CharacterValues>,
    Option<&'a CreatureIdentity>,
    Option<&'a CreatureBehavior>,
    Option<&'a CreatureFacing>,
);

pub(super) fn react(
    frame: Res<Frame>,
    rules: Res<Rules>,
    terrain: Res<Terrain>,
    catalog: Res<Catalog>,
    identities: Res<Identities>,
    events: Res<motion::Events>,
    mut bodies: ParamSet<(Geometry, Behaviors)>,
) {
    let defs = &catalog.creatures;
    // Only contact participants need geometry snapshots. No actor/save DTOs are
    // constructed, and mutation starts after releasing the geometry query.
    let ids: BTreeSet<_> = events.contacts.iter().flat_map(|&(a, b)| [a, b]).collect();
    let mut frames = BTreeMap::new();
    {
        let geometry = bodies.p0();
        for id in ids {
            let entity = match id {
                BodyId::Player(id) => identities.players.get(&id),
                BodyId::Creature(id) => identities.creatures.get(&id),
            };
            if let Some(&entity) = entity
                && let Ok(data) = geometry.get(entity)
                && let Some(frame) = body_frame(data, defs)
            {
                frames.insert(id, frame);
            }
        }
    }
    let mut creatures = bodies.p1();
    for &(one, two) in &events.contacts {
        // Original Body collision invokes both components on every contact.
        for (me, target) in [(one, two), (two, one)] {
            let BodyId::Creature(id) = me else { continue };
            let (Some(me), Some(target), Some(&entity)) = (
                frames.get(&me),
                frames.get(&target),
                identities.creatures.get(&id),
            ) else {
                continue;
            };
            let Ok((creature, facing, mut behavior)) = creatures.get_mut(entity) else {
                continue;
            };
            if defs.escape.get(&creature.model).is_some_and(|p| p.fly) {
                let seed = rules.seed ^ id as u32;
                let state = behavior.navigation.get_or_insert_with(|| {
                    sc_world::creature_navigation::State::new(
                        seed ^ 0x50494c54,
                        seed ^ 0x4c4f434f,
                        facing.0,
                    )
                });
                state
                    .fly_escape
                    .get_or_insert_with(|| creature_escape::Fly::new(seed ^ 0x464c5941))
                    .collided(me.health);
            }
            let Some(profile) = defs.chase.get(&creature.model).filter(|p| p.chase) else {
                continue;
            };
            let Some(navigation) = behavior.navigation.as_mut() else {
                continue;
            };
            let Some(chase) = navigation.chase.as_mut() else {
                continue;
            };
            let context = creature_chase::Context {
                me,
                bodies: &[],
                time: frame.game_time,
                dt: frame.dt,
                light: terrain.environment.sky,
                mode: rules.mode,
                fixed: true,
                hit_moment: false,
                feed_available: navigation.random_feed.is_some(),
                reach: if rules.survival { 5. } else { 7.5 },
            };
            navigation.collision_jump = navigation
                .collision_jump
                .max(chase.collided(profile, &context, target));
        }
    }
}
