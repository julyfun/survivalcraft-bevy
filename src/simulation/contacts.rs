//! Original collision callbacks run against canonical bodies and behavior state.
use super::{entities::*, *};
use crate::{creature_chase, creature_escape, creature_motion::Rotation};
use std::sync::{Arc, OnceLock};

#[derive(Resource, Clone)]
pub struct Profiles(Arc<Data>);
struct Data {
    chase: BTreeMap<String, creature_chase::Profile>,
    escape: BTreeMap<String, creature_escape::Profile>,
    player_category: u32,
}
impl Profiles {
    pub fn load() -> Result<Self, String> {
        static DATA: OnceLock<Result<Profiles, String>> = OnceLock::new();
        DATA.get_or_init(|| {
            Self::from_sources(
                include_str!("../data/chase24.json"),
                include_str!("../data/escape24.json"),
                include_str!("../data/combat24.json"),
            )
        })
        .clone()
    }
    pub(crate) fn from_sources(chase: &str, escape: &str, combat: &str) -> Result<Self, String> {
        let chase: BTreeMap<String, creature_chase::Profile> = serde_json::from_str(chase)
            .map_err(|error| format!("Invalid chase profiles: {error}"))?;
        for (name, profile) in &chase {
            for (field, value) in [
                ("day_range", profile.day_range),
                ("night_range", profile.night_range),
                ("day_time", profile.day_time),
                ("night_time", profile.night_time),
                ("non_player", profile.non_player),
                ("attacked", profile.attacked),
                ("touch", profile.touch),
                ("auto_interact", profile.auto_interact),
            ] {
                if !value.is_finite() || value < 0. {
                    return Err(format!(
                        "Chase {name}.{field} must be finite and nonnegative"
                    ));
                }
            }
        }
        let escape: creature_escape::Data = serde_json::from_str(escape)
            .map_err(|error| format!("Invalid escape profiles: {error}"))?;
        for (name, profile) in &escape.profiles {
            // Abstract templates can have no category; concrete categories are bits.
            if profile.category.count_ones() > 1 {
                return Err(format!("Invalid collision category for {name}"));
            }
        }
        let combat: crate::combat::Data = serde_json::from_str(combat)
            .map_err(|error| format!("Invalid combat profiles: {error}"))?;
        let player_category = combat
            .profiles
            .get("Player")
            .ok_or("Player combat profile is missing")?
            .category;
        if player_category.count_ones() != 1 {
            return Err("Invalid player collision category".into());
        }
        Ok(Self(Arc::new(Data {
            chase,
            escape: escape.profiles,
            player_category,
        })))
    }
}

pub fn configure(app: &mut App) {
    app.add_systems(AuthorityStep, react.in_set(Phase::Contacts));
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

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Catalogs<'w> {
    behavior: Res<'w, Profiles>,
    models: Res<'w, models::Profiles>,
}

fn body_frame(
    data: FrameDataItem<'_>,
    profiles: &Data,
    fish: &crate::fish_profile::Profiles,
) -> Option<creature_chase::Body> {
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
                profiles.player_category,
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
            let eye = if fish.contains_key(&creature.model) {
                crate::fish_model::eye(position, axes[1], rotation.forward(), body.profile.size)
            } else {
                position
                    + axes[1] * 0.95 * body.profile.size[1]
                    + rotation.forward() * 0.45 * body.profile.size[2]
            };
            (
                eye,
                rotation,
                profiles
                    .escape
                    .get(&creature.model)
                    .map_or(2, |p| p.category),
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
    catalogs: Catalogs,
    identities: Res<Identities>,
    events: Res<motion::Events>,
    mut bodies: ParamSet<(Geometry, Behaviors)>,
) {
    let profiles = &catalogs.behavior.0;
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
                && let Some(frame) = body_frame(data, profiles, &catalogs.models.fish)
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
            if profiles.escape.get(&creature.model).is_some_and(|p| p.fly) {
                let seed = rules.seed ^ id as u32;
                let state = behavior.navigation.get_or_insert_with(|| {
                    crate::creature_navigation::State::new(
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
            let Some(profile) = profiles.chase.get(&creature.model).filter(|p| p.chase) else {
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
