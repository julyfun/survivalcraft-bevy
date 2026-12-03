//! Ordered default-component AI operates on the same entities as damage and motion.
use super::{entities::*, *};
use crate::{
    animal_eating, combat,
    creature_chase::{self, Body},
    creature_motion::Rotation,
    material_audio,
    pickables::Pickable,
    protocol::ServerMessage,
};
use std::collections::HashMap;

#[derive(Resource, Default)]
pub struct Paths(pub crate::pathfinding::Scheduler);
#[derive(Resource)]
pub struct Policy {
    pub enabled: bool,
    pub sky: f32,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            enabled: false,
            sky: 1.,
        }
    }
}
#[derive(Resource, Default)]
pub struct Events {
    pub messages: Vec<(PlayerId, ServerMessage)>,
    pub clothing_random: BTreeMap<PlayerId, crate::noise::Random>,
    pub unsupported: BTreeSet<String>,
    pub save: bool,
    pub error: Option<String>,
}
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct BrainStep;
pub fn configure(app: &mut App) {
    app.init_resource::<Paths>()
        .init_resource::<Policy>()
        .init_resource::<Events>()
        .init_schedule(BrainStep)
        .add_systems(BrainStep, advance)
        .add_systems(AuthorityStep, advance.in_set(Phase::Brains));
}
fn entity(world: &World, id: BodyId) -> Option<Entity> {
    let ids = world.resource::<Identities>();
    match id {
        BodyId::Player(id) => ids.players.get(&id),
        BodyId::Creature(id) => ids.creatures.get(&id),
    }
    .copied()
}
pub(super) fn body_frame(world: &World, id: BodyId) -> Option<Body> {
    let entity = entity(world, id)?;
    if world.get::<BodyPending>(entity).is_some() {
        return None;
    }
    let body = &world.get::<PhysicalBody>(entity)?.body;
    let health = world.get::<Life>(entity)?.health;
    let (min, max) = body.bounds();
    let player = matches!(id, BodyId::Player(_));
    let (rotation, eye, category) = if player {
        let yaw = world.get::<CharacterValues>(entity)?.yaw;
        (
            Rotation::yaw(yaw),
            body.eye_with_yaw(yaw),
            world
                .resource::<combat::Profiles>()
                .data()
                .profiles
                .get("Player")?
                .category,
        )
    } else {
        let kind = world.get::<CreatureIdentity>(entity)?;
        let yaw = world.get::<CreatureFacing>(entity)?.0;
        let rotation = world
            .get::<CreatureBehavior>(entity)?
            .navigation
            .as_ref()
            .map_or_else(|| Rotation::yaw(yaw), |n| n.rotation);
        let axes = rotation.axes();
        let position = Vec3::from_array(body.position);
        let eye = if world
            .resource::<models::Profiles>()
            .fish
            .contains_key(&kind.model)
        {
            crate::fish_model::eye(position, axes[1], rotation.forward(), body.profile.size)
        } else {
            position
                + axes[1] * 0.95 * body.profile.size[1]
                + rotation.forward() * 0.45 * body.profile.size[2]
        };
        (
            rotation,
            eye,
            crate::creature_escape::data()
                .profiles
                .get(&kind.model)
                .map_or(2, |p| p.category),
        )
    };
    Some(Body {
        id,
        position: Vec3::from_array(body.position),
        velocity: Vec3::from_array(body.velocity),
        min,
        max,
        eye,
        rotation,
        category,
        player,
        added: world.get::<Simulated>(entity).is_some(),
        health,
        immersion: body.immersion_depth,
        parent: None,
        standing: body.standing_body,
        hash: creature_chase::body_hash(id),
    })
}
struct Food<'a> {
    world: &'a mut World,
    index: &'a HashMap<u64, Entity>,
    order: &'a [Entity],
}
impl animal_eating::Food for Food<'_> {
    fn visit(&self, mut visitor: impl FnMut(&Pickable)) {
        for &entity in self.order {
            if let Some(item) = self.world.get::<items::DroppedItem>(entity) {
                visitor(&item.state);
            }
        }
    }
    fn get(&self, id: u64) -> Option<&Pickable> {
        Some(
            &self
                .world
                .get::<items::DroppedItem>(*self.index.get(&id)?)?
                .state,
        )
    }
    fn get_mut(&mut self, id: u64) -> Option<&mut Pickable> {
        Some(
            &mut self
                .world
                .get_mut::<items::DroppedItem>(*self.index.get(&id)?)?
                .into_inner()
                .state,
        )
    }
}
fn prepare(world: &mut World) -> Result<Vec<(u64, Entity)>, String> {
    let mut creatures: Vec<_> = world
        .query_filtered::<(Entity, &Identity), With<Simulated>>()
        .iter(world)
        .filter_map(|(entity, identity)| match identity.id {
            BodyId::Creature(id) => Some((id, entity)),
            _ => None,
        })
        .collect();
    creatures.sort_by_key(|(id, _)| *id);
    for (order, &(id, entity)) in creatures.iter().enumerate() {
        let original = world
            .get::<CreatureIdentity>(entity)
            .ok_or("Brain creature identity missing")?
            .model
            .clone();
        let name = crate::chase_server::template(&original);
        if name != original {
            world
                .get_mut::<CreatureIdentity>(entity)
                .ok_or("Brain creature identity missing")?
                .model = name.into();
            world
                .get_mut::<Identity>(entity)
                .ok_or("Brain identity missing")?
                .name = name.into();
            world
                .get_mut::<CreatureProjection>(entity)
                .ok_or("Brain projection missing")?
                .0
                .model = name.into();
            world.resource_mut::<Events>().save = true;
        }
        let profile = world.resource::<Catalog>().bodies.get(name).copied();
        let position = {
            let mut physical = world
                .get_mut::<PhysicalBody>(entity)
                .ok_or("Brain body missing")?;
            if let Some(profile) = profile {
                physical.body.profile = profile;
            }
            Vec3::from_array(physical.body.position)
        };
        let center = crate::terrain::key(position.floor().as_ivec3());
        for x in -1..=1 {
            for z in -1..=1 {
                world
                    .resource_mut::<Terrain>()
                    .ensure(center + IVec2::new(x, z));
            }
        }
        world
            .entity_mut(entity)
            .remove::<BodyPending>()
            .insert(CreatureOrder(order as u64));
        world
            .resource_mut::<SpatialIndex>()
            .0
            .update(BodyId::Creature(id), position);
    }
    let mut players: Vec<_> = world
        .query_filtered::<(Entity, &Identity, &PhysicalBody), With<Simulated>>()
        .iter(world)
        .filter_map(|(entity, identity, body)| {
            matches!(identity.id, BodyId::Player(_)).then_some((
                entity,
                identity.id,
                body.body.position,
            ))
        })
        .collect();
    players.sort_by_key(|(_, id, _)| *id);
    for (entity, id, position) in players {
        world.entity_mut(entity).remove::<BodyPending>();
        world
            .resource_mut::<SpatialIndex>()
            .0
            .update(id, Vec3::from_array(position));
    }
    Ok(creatures)
}
fn advance(world: &mut World) {
    *world.resource_mut::<Events>() = Events::default();
    if !world.resource::<Policy>().enabled {
        return;
    }
    let f = world.resource::<Frame>();
    let frame = Frame {
        tick: f.tick,
        age: f.age,
        game_time: f.game_time,
        dt: f.dt,
    };
    let r = world.resource::<Rules>();
    let rules = Rules {
        seed: r.seed,
        survival: r.survival,
        mode: r.mode,
        mechanics: r.mechanics,
    };
    let sky = world.resource::<Policy>().sky;
    if !frame.age.is_finite()
        || !frame.game_time.is_finite()
        || !frame.dt.is_finite()
        || frame.dt < 0.
        || !sky.is_finite()
    {
        world.resource_mut::<Events>().error =
            Some("Brains require finite nonnegative clocks and sky".into());
        return;
    }
    let creatures = match prepare(world) {
        Ok(value) => value,
        Err(error) => {
            world.resource_mut::<Events>().error = Some(error);
            return;
        }
    };
    let mut points: Vec<_> = world
        .query::<(Entity, &items::DroppedItem)>()
        .iter(world)
        .map(|(e, p)| (p.order, e))
        .collect();
    points.sort_by_key(|(order, _)| *order);
    let mut next = points
        .last()
        .map_or(0, |(order, _)| order.saturating_add(1));
    for item in std::mem::take(&mut world.resource_mut::<items::Pool>().0.items) {
        points.push((
            next,
            world
                .spawn(items::DroppedItem {
                    state: item,
                    order: next,
                })
                .id(),
        ));
        next += 1;
    }
    let order: Vec<_> = points.into_iter().map(|(_, entity)| entity).collect();
    let index = order
        .iter()
        .filter_map(|&entity| {
            world
                .get::<items::DroppedItem>(entity)
                .map(|p| (p.state.id, entity))
        })
        .collect();
    let audience = world
        .query_filtered::<(&Identity, &PlayerProjection), With<Simulated>>()
        .iter(world)
        .filter_map(|(id, p)| match id.id {
            BodyId::Player(id) => Some((id, Vec3::from_array(p.0.position))),
            _ => None,
        })
        .collect();
    let mut events = std::mem::take(&mut *world.resource_mut::<Events>());
    let result = world.resource_scope(|world, terrain: Mut<Terrain>| {
        world.resource_scope(|world, light: Mut<population::LogicalLight>| {
            world.resource_scope(|world, mut paths: Mut<Paths>| {
                Engine {
                    ecs: world,
                    terrain: &terrain,
                    light: &light.0,
                    paths: &mut paths.0,
                    frame,
                    rules,
                    sky,
                    food_index: index,
                    item_order: order,
                    next_item_order: next,
                    audience,
                    events: &mut events,
                }
                .run(creatures)
            })
        })
    });
    if let Err(error) = result {
        events.error = Some(error);
    }
    *world.resource_mut::<Events>() = events;
}
struct Engine<'a> {
    ecs: &'a mut World,
    terrain: &'a Terrain,
    light: &'a crate::lighting::State,
    paths: &'a mut crate::pathfinding::Scheduler,
    frame: Frame,
    rules: Rules,
    sky: f32,
    food_index: HashMap<u64, Entity>,
    item_order: Vec<Entity>,
    next_item_order: usize,
    audience: BTreeMap<PlayerId, Vec3>,
    events: &'a mut Events,
}
impl Engine<'_> {
    fn run(&mut self, creatures: Vec<(u64, Entity)>) -> Result<(), String> {
        // Delayed feeds precede paths and every default-order component.
        let mut deliveries = Vec::new();
        for &(_, entity) in &creatures {
            let Some(n) = self
                .ecs
                .get::<CreatureBehavior>(entity)
                .and_then(|b| b.navigation.as_ref())
            else {
                continue;
            };
            if !n.random_feed.as_ref().is_some_and(|f| {
                f.pending
                    .iter()
                    .any(|&t| t >= 0. && self.frame.game_time >= t)
            }) {
                continue;
            }
            let position = n.chase.as_ref().and_then(|c| {
                c.target.and_then(|id| {
                    body_frame(self.ecs, id)
                        .map_or_else(|| c.retained_target_position(), |b| Some(b.position))
                })
            });
            deliveries.push((entity, position));
        }
        for (entity, target) in deliveries {
            if let Some(f) = self
                .ecs
                .get_mut::<CreatureBehavior>(entity)
                .and_then(|b| b.into_inner().navigation.as_mut())
                .and_then(|n| n.random_feed.as_mut())
            {
                f.dispatch(self.frame.game_time, target);
            }
        }
        if let Some((id, result)) = self.paths.poll(self.terrain, self.frame.game_time)
            && let Some(entity) = entity(self.ecs, BodyId::Creature(id))
            && let Some(b) = self
                .ecs
                .get_mut::<CreatureBehavior>(entity)
                .and_then(|b| b.into_inner().navigation.as_mut())
                .and_then(|n| n.behavior.as_mut())
        {
            b.path.result = result;
        }
        let ids = self.ecs.resource::<Identities>();
        let frames: BTreeMap<_, _> = ids
            .players
            .keys()
            .copied()
            .map(BodyId::Player)
            .chain(ids.creatures.keys().copied().map(BodyId::Creature))
            .filter_map(|id| body_frame(self.ecs, id))
            .filter(|b| b.added)
            .map(|b| (b.id, b))
            .collect();
        let herds: BTreeMap<_, _> = creatures
            .iter()
            .filter_map(|&(id, entity)| {
                let name = &self.ecs.get::<CreatureIdentity>(entity)?.model;
                crate::creature_fear::data()
                    .profiles
                    .get(name)
                    .map(|p| (BodyId::Creature(id), p.herd.as_str()))
            })
            .collect();
        let mut frames = frames;
        for (id, entity) in creatures {
            self.update(id, entity, &mut frames, &herds)?;
            if self.events.error.is_some() {
                break;
            }
        }
        Ok(())
    }
    fn update(
        &mut self,
        id: u64,
        entity: Entity,
        frames: &mut BTreeMap<BodyId, Body>,
        herds: &BTreeMap<BodyId, &str>,
    ) -> Result<(), String> {
        use crate::{
            chase_server::chase_profile,
            creature_behavior as behavior, creature_fear as fear,
            creature_reactions::{VoiceCall, select_voice},
        };
        let dt = self.frame.dt;
        let mode = self.rules.mode;
        let name = self
            .ecs
            .get::<CreatureIdentity>(entity)
            .ok_or("Brain identity missing")?
            .model
            .clone();
        let Some(profile) = crate::navigation::data().profiles.get(&name) else {
            return Ok(());
        };
        let xp = crate::creature_escape::data()
            .profiles
            .get(&name)
            .ok_or_else(|| format!("Missing escape profile {name}"))?;
        let seed = self.rules.seed ^ id as u32;
        let yaw = self
            .ecs
            .get::<CreatureFacing>(entity)
            .ok_or("Brain facing missing")?
            .0;
        let speed = {
            let mut behavior = self
                .ecs
                .get_mut::<CreatureBehavior>(entity)
                .ok_or("Brain behavior missing")?;
            let state = behavior.navigation.get_or_insert_with(|| {
                crate::creature_navigation::State::new(seed ^ 0x50494c54, seed ^ 0x4c4f434f, yaw)
            });
            state.initialize(profile);
            state.motion.speeds[0]
        };
        self.ecs
            .get_mut::<PhysicalBody>(entity)
            .ok_or("Brain body missing")?
            .body
            .profile
            .walk = speed;
        let me = body_frame(self.ecs, BodyId::Creature(id)).ok_or("Brain frame missing")?;
        let radius = chase_profile(&name).map_or(16., |p| p.day_range.max(p.night_range).max(30.));
        let mut bodies: Vec<_> = self
            .ecs
            .resource::<SpatialIndex>()
            .0
            .around(me.position, radius)
            .into_iter()
            .filter_map(|id| frames.get(&id).cloned())
            .collect();
        if let Some(target) = self
            .ecs
            .get::<CreatureBehavior>(entity)
            .and_then(|b| b.navigation.as_ref())
            .and_then(|n| n.chase.as_ref())
            .and_then(|c| c.target)
            .and_then(|id| frames.get(&id))
            && !bodies.iter().any(|b| b.id == target.id)
        {
            bodies.push(target.clone());
        }
        let body = &self
            .ecs
            .get::<PhysicalBody>(entity)
            .ok_or("Brain body missing")?
            .body;
        let standing = body.standing.is_some();
        let immersion = body.immersion_factor;
        let size = Vec3::from_array(body.profile.size);
        let mass = body.profile.mass;
        let embedded = body.embedded_in_ice();
        let change = self
            .ecs
            .get::<Life>(entity)
            .and_then(|l| l.state.as_ref())
            .map_or(0., |l| l.change);
        let hit = self
            .ecs
            .get::<CreatureModel>(entity)
            .and_then(|m| m.0.as_ref())
            .is_some_and(|m| m.hit);
        let mut n = self
            .ecs
            .get_mut::<CreatureBehavior>(entity)
            .ok_or("Brain behavior missing")?
            .navigation
            .take()
            .ok_or("Brain navigation missing")?;
        n.attack_order = false;
        n.look_at = None;
        let Some(idle_profile) = crate::creature_roaming::profiles().get(&name) else {
            n.pilot.stop(me.position);
            self.ecs
                .get_mut::<CreatureBehavior>(entity)
                .ok_or("Brain behavior disappeared")?
                .navigation = Some(n);
            return Ok(());
        };
        debug_assert_eq!(
            [idle_profile.walk, idle_profile.look],
            behavior::data()
                .profiles
                .get(&name)
                .map_or([false, false], |p| [p.walk, p.look])
        );
        if idle_profile.fly && n.fly.is_none() {
            n.fly = Some(crate::creature_roaming::State::new(seed ^ 0x464c5952));
        }
        if idle_profile.swim && n.swim.is_none() {
            n.swim = Some(crate::creature_roaming::State::new(seed ^ 0x53574d52));
        }
        let mut b = n.behavior.take().unwrap_or_else(|| {
            behavior::State::new([
                seed ^ 0x57414c4b,
                seed ^ 0x4c4f4f4b,
                seed ^ 0x50415448,
                seed ^ 0x4c4f4f50,
            ])
        });
        b.initialize_components(
            &mut n.pilot,
            me.position,
            [idle_profile.walk, idle_profile.look],
        );
        let fp = fear::data().profiles.get(&name).filter(|p| p.run);
        if fp.is_some() && n.fear.is_none() {
            n.fear = Some(fear::State::new(seed ^ 0x46454152));
        }
        if xp.fly && n.fly_escape.is_none() {
            n.fly_escape = Some(crate::creature_escape::Fly::new(seed ^ 0x464c5941));
        }
        if xp.swim && n.swim_escape.is_none() {
            n.swim_escape = Some(crate::creature_escape::Swim::new(seed ^ 0x53574d41));
        }
        let cp = chase_profile(&name);
        if cp.is_some() && n.chase.is_none() {
            n.chase = Some(creature_chase::State::new(seed ^ 0x43484153));
        }
        let hp = crate::milking::profile(&name).and_then(|p| p.herd.as_ref());
        if hp.is_some() && n.herd.is_none() {
            n.herd = Some(crate::herding::State::new(seed ^ 0x48455244));
        }
        let ep = crate::animal_eating::data().profiles.get(&name);
        if ep.is_some() && n.eating.is_none() {
            n.eating = Some(crate::animal_eating::State::new(seed ^ 0x45415450));
        }
        let rp = crate::random_feed::profiles().get(&name);
        if rp.is_some() && n.random_feed.is_none() {
            n.random_feed = Some(crate::random_feed::State::new(seed ^ 0x52464545));
        }
        if let Some(r) = n.random_feed.as_mut() {
            r.initialize();
        }
        let lp = crate::eggs::data().profiles.get(&name);
        if lp.is_some() && n.laying.is_none() {
            n.laying = Some(crate::lay_egg::State::new(seed ^ 0x4c415945));
        }
        let li = n.laying.as_ref().map_or(0., |s| s.importance);
        let ri = n.random_feed.as_ref().map_or(0., |r| r.importance);
        let ei = n.eating.as_ref().map_or(0., |e| e.importance);
        let fi = n.fear.as_ref().map_or(0., |f| f.importance);
        let ci = n.chase.as_ref().map_or(0., |c| c.importance);
        // Stable equal-priority order: Walk, Look, RunAway, Chase, Herd, EatPickable, RandomFeed, LayEgg.
        // Original hash-code ordering is process dependent.
        let hi = n.herd.as_ref().map_or(0., |h| h.importance);
        let ai = n.fly.as_ref().map_or(0., |s| s.importance);
        let wi = n.swim.as_ref().map_or(0., |s| s.importance);
        let xi = n.fly_escape.as_ref().map_or(0., |s| s.importance);
        let si = n.swim_escape.as_ref().map_or(0., |s| s.importance);
        let selected = crate::herding::selected(
            me.health > 0.,
            [
                b.walk.importance,
                b.look.importance,
                fi,
                ci,
                hi,
                ei,
                ri,
                li,
                ai,
                wi,
                xi,
                si,
            ],
        );
        let fear_active = selected == Some(2);
        let chase_active = selected == Some(3);
        let mut idle = b.update_components(
            self.terrain,
            &mut n.pilot,
            &behavior::Context {
                position: me.position,
                standing,
                immersion,
                health: me.health,
                embedded,
                time: self.frame.game_time,
                dt,
            },
            fi.max(ci)
                .max(hi)
                .max(ei)
                .max(ri)
                .max(li)
                .max(ai)
                .max(wi)
                .max(xi)
                .max(si),
            [idle_profile.walk, idle_profile.look],
        );
        for (fly, state, slot) in [(true, n.fly.as_mut(), 8), (false, n.swim.as_mut(), 9)] {
            if let Some(state) = state {
                idle += state.update(
                    &crate::roaming_server::Environment {
                        terrain: self.terrain,
                        light: self.light,
                    },
                    &mut b.path,
                    &mut n.pilot,
                    &crate::creature_roaming::Context {
                        position: me.position,
                        center: 0.5 * (me.min + me.max),
                        dt,
                        active: selected == Some(slot),
                        fly,
                    },
                );
            }
        }
        for _ in 0..idle {
            let tone = select_voice(
                &mut n.voice,
                seed ^ 0x564f4943,
                &name,
                VoiceCall::Idle,
                self.frame.game_time,
            );
            self.emit_creature_tone(tone, me.position);
        }
        b.path.update_with_search(
            &mut b.path_random,
            &mut n.pilot,
            &crate::creature_path::Context {
                time: self.frame.game_time,
                position: me.position,
                walk: n.motion.speeds[0],
                size,
                auto_interact: cp.map_or(0., |p| p.auto_interact),
            },
            |request, result| self.paths.queue(id, request, result),
        );
        if let (Some(f), Some(p)) = (n.fear.as_mut(), fp) {
            f.active = fear_active;
            let attacker = f
                .attacker
                .and_then(|id| frames.get(&id))
                .map(|b| fear::Attacker {
                    position: b.position,
                    health: b.health,
                    added: b.added,
                });
            let mut sum = Vec3::ZERO;
            let mut count = 0;
            if !p.herd.is_empty() {
                for id in self
                    .ecs
                    .resource::<SpatialIndex>()
                    .0
                    .around(me.position, p.herd_range)
                {
                    if let Some(other) = frames.get(&id)
                        && other.health > 0.
                        && herds.get(&id).is_some_and(|h| *h == p.herd)
                    {
                        let delta = me.position - other.position;
                        if crate::navigation::dot(delta, delta) < p.herd_range * p.herd_range {
                            sum += other.position;
                            count += 1;
                        }
                    }
                }
            }

            if f.update(
                self.terrain,
                &mut b.path,
                &fear::Context {
                    position: me.position,
                    health: me.health,
                    change,
                    dt,
                    attacker,
                    herd: (count > 0).then(|| sum / count as f32),
                },
            ) {
                let tone = select_voice(
                    &mut n.voice,
                    seed ^ 0x564f4943,
                    &name,
                    VoiceCall::Pain,
                    self.frame.game_time,
                );
                self.emit_creature_tone(tone, me.position);
                self.make_noise(Some(me.id), me.position, 0.25, 6.);
            }
        }
        if let Some(s) = n.fly_escape.as_mut() {
            let threats: Vec<_> = self
                .ecs
                .resource::<SpatialIndex>()
                .0
                .around(me.position, 16.)
                .into_iter()
                .filter_map(|id| {
                    frames.get(&id).map(|b| crate::creature_escape::Threat {
                        position: b.position,
                        category: b.category,
                        mine: id == me.id,
                    })
                })
                .collect();
            let actions = s.update(
                &crate::roaming_server::Environment {
                    terrain: self.terrain,
                    light: self.light,
                },
                &mut b.path,
                &crate::creature_escape::FlyContext {
                    position: me.position,
                    forward: me.rotation.forward(),
                    health: me.health,
                    change,
                    time: self.frame.game_time,
                    active: selected == Some(10),
                    threats: &threats,
                },
            );
            if let Some(pitch) = actions.wings {
                self.creature_wings(me.position, pitch);
                let tone = select_voice(
                    &mut n.voice,
                    seed ^ 0x564f4943,
                    &name,
                    VoiceCall::Pain,
                    self.frame.game_time,
                );
                self.emit_creature_tone(tone, me.position);
                self.make_noise(Some(me.id), me.position, 0.25, 6.);
            }
        }
        if let Some(s) = n.swim_escape.as_mut() {
            let herd = fear::data().profiles.get(&name).and_then(|p| {
                crate::herding::center(
                    &p.herd,
                    p.herd_range,
                    me.position,
                    frames.iter().filter_map(|(id, b)| {
                        matches!(id, BodyId::Creature(_)).then_some((
                            b.position,
                            b.health,
                            herds.get(id).copied(),
                        ))
                    }),
                )
            });
            let attacker = s
                .attacker
                .and_then(|id| frames.get(&id))
                .map(|b| b.position);
            s.update(
                &crate::roaming_server::Environment {
                    terrain: self.terrain,
                    light: self.light,
                },
                &mut b.path,
                &crate::creature_escape::SwimContext {
                    position: me.position,
                    center: me.center(),
                    health: me.health,
                    change,
                    dt,
                    active: selected == Some(11),
                    attacker,
                    herd,
                },
            );
        }
        let mut voices = Vec::new();
        if let (Some(chase), Some(p)) = (n.chase.as_mut(), cp) {
            chase.active = chase_active;
            let context = creature_chase::Context {
                me: &me,
                bodies: &bodies,
                time: self.frame.game_time,
                dt,
                light: self.sky,
                mode,
                fixed: true,
                hit_moment: hit,
                feed_available: n.random_feed.is_some(),
                reach: if self.rules.survival { 5. } else { 7.5 },
            };
            let mut actions = chase.begin_update(&context, self.terrain);
            if let Some((target, point, direction)) = actions.hit {
                let miner = n
                    .combat
                    .get_or_insert_with(|| crate::combat::Miner::new(seed ^ 0x4d494e52));
                let health = self.npc_melee(
                    &crate::npc_combat::Source {
                        body: &me,
                        mass,
                        template: &name,
                    },
                    miner,
                    target,
                    point,
                    direction,
                );
                chase.complete_hit(target, health);
                if let Some(body) = frames.get_mut(&target) {
                    body.health = health;
                }
            }
            chase.finish_update(p, &context, &mut b.path, &mut n.pilot, &mut actions);
            if let Some(time) = actions.feed_at
                && let Some(f) = n.random_feed.as_mut()
            {
                f.pending.push(time);
            }
            n.attack_order = actions.attack;
            n.look_at = actions.look;
            voices = actions.voices;
        }
        let herd_idle =
            if let (Some(h), Some(p)) = (n.herd.as_mut(), fear::data().profiles.get(&name)) {
                let idle = h.update(
                    &mut b.path,
                    &crate::herding::Context {
                        active: selected == Some(4),
                        periodic: crate::vitals::periodic(
                            self.frame.game_time,
                            dt,
                            1.,
                            f64::from((me.hash % 256) as f32 / 256.),
                        ),
                        dt,
                        position: me.position,
                        look: n.motion.look,
                    },
                    || {
                        crate::herding::center(
                            &p.herd,
                            p.herd_range,
                            me.position,
                            frames.iter().filter_map(|(id, b)| {
                                matches!(id, BodyId::Creature(_)).then_some((
                                    b.position,
                                    b.health,
                                    herds.get(id).copied(),
                                ))
                            }),
                        )
                    },
                );
                if let Some(order) = h.look_order {
                    n.motion.look_order = order;
                }
                idle
            } else {
                0
            };
        let eating = if let (Some(e), Some(p)) = (n.eating.as_mut(), ep) {
            e.update(
                &mut b.path,
                &mut Food {
                    world: &mut *self.ecs,
                    index: &self.food_index,
                    order: &self.item_order,
                },
                p,
                &crate::animal_eating::Context {
                    position: me.position,
                    eye: me.eye,
                    time: self.frame.game_time,
                    dt,
                    active: selected == Some(5),
                    periodic: crate::vitals::periodic(
                        self.frame.game_time,
                        dt,
                        0.25,
                        f64::from(me.hash % 100) * 0.01,
                    ),
                },
            )
        } else {
            crate::animal_eating::Actions::default()
        };
        if eating.consumed {
            self.events.save = true;
        }
        if eating.look_at.is_some() {
            n.look_at = eating.look_at;
        }
        b.look_random_order |= eating.look_random;
        let random_feed = if let (Some(f), Some(&auto)) = (n.random_feed.as_mut(), rp) {
            f.update(
                &mut b.path,
                &crate::random_feed::Context {
                    position: me.position,
                    forward: me.rotation.forward(),
                    active: selected == Some(6),
                    standing,
                    dt,
                    auto,
                },
                |x, z| self.terrain.top_height(x, z),
            )
        } else {
            crate::random_feed::Actions::default()
        };
        b.look_random_order |= random_feed.look_random;
        let laying = if let (Some(s), Some(&frequency)) = (n.laying.as_mut(), lp) {
            s.update(
                &mut b.path,
                &crate::lay_egg::Context {
                    position: me.position,
                    forward: me.rotation.forward(),
                    up: me.rotation.axes()[1],
                    right: me.rotation.right(),
                    min: me.min,
                    max: me.max,
                    look: n.motion.look,
                    clock: self.frame.game_time,
                    dt,
                    active: selected == Some(7),
                    standing,
                },
                frequency,
                crate::eggs::egg_type(&name).map(|e| e.index),
                |x, z| self.terrain.top_height(x, z),
            )
        } else {
            crate::lay_egg::Actions::default()
        };
        if let Some(look) = laying.look {
            n.motion.look_order = look;
        }
        n.behavior = Some(b);
        self.ecs
            .get_mut::<CreatureBehavior>(entity)
            .ok_or("Brain behavior disappeared")?
            .navigation = Some(n);
        for voice in voices {
            match voice {
                creature_chase::Voice::Idle => self.creature_idle(id),
                creature_chase::Voice::Attack => self.creature_attack_voice(id),
            }
        }
        for _ in 0..herd_idle {
            self.creature_idle(id);
        }
        if let Some(egg) = laying.egg {
            self.egg_laid(egg);
        }
        for sound in random_feed.sounds {
            match sound {
                crate::random_feed::Sound::Idle => self.creature_idle(id),
                crate::random_feed::Sound::Footstep => self.creature_footfall(id, 2.),
            }
        }
        for sound in eating.sounds {
            match sound {
                crate::animal_eating::Sound::IdleRecent => {
                    self.creature_voice(id, VoiceCall::IdleRecent)
                }
                crate::animal_eating::Sound::Footstep => self.creature_footfall(id, 2.),
            }
        }
        Ok(())
    }
    fn react(&mut self, operation: reactions::Operation) {
        if self.events.error.is_some() {
            return;
        }
        let events = reactions::apply(self.ecs, operation);
        self.events.save |= events.save;
        self.events.messages.extend(
            events
                .sounds
                .into_iter()
                .map(|(id, sound)| (id, ServerMessage::MaterialSound(sound))),
        );
        if events.error.is_some() {
            self.events.error = events.error;
        }
    }
    fn emit_creature_tone(&mut self, tone: Option<(&'static str, f32, f32)>, position: Vec3) {
        if tone.is_some() {
            self.react(reactions::Operation::Tone { tone, position });
        }
    }
    fn make_noise(&mut self, source: Option<BodyId>, position: Vec3, loudness: f32, range: f32) {
        self.react(reactions::Operation::Noise {
            source,
            position,
            loudness,
            range,
        });
    }
    fn creature_wings(&mut self, position: Vec3, pitch: f32) {
        self.react(reactions::Operation::Wings { position, pitch });
    }
    fn creature_voice(&mut self, id: u64, call: crate::creature_reactions::VoiceCall) {
        self.react(reactions::Operation::Voice { creature: id, call });
    }
    fn creature_idle(&mut self, id: u64) {
        self.creature_voice(id, crate::creature_reactions::VoiceCall::Idle);
    }
    fn creature_attack_voice(&mut self, id: u64) {
        self.creature_voice(id, crate::creature_reactions::VoiceCall::Attack);
    }
    fn sound(&mut self, sound: material_audio::Sound, delay: bool) {
        for (&id, &at) in &self.audience {
            self.events.messages.push((
                id,
                ServerMessage::MaterialSound(
                    sound.for_listeners_with_delay(std::iter::once(at), delay),
                ),
            ));
        }
    }
    fn audio(&mut self) -> Mut<'_, reactions::Audio> {
        let mut audio = self.ecs.resource_mut::<reactions::Audio>();
        audio.0.get_or_insert_with(|| {
            material_audio::State::new(self.rules.seed ^ 0x534d5049, self.rules.seed ^ 0x534d434c)
        });
        audio
    }
    fn point(&mut self, value: u32, position: Vec3, velocity: Option<[f32; 3]>) {
        let state = self.ecs.resource_mut::<items::Pool>().0.create(
            value,
            1,
            position.to_array(),
            velocity,
            None,
            self.frame.age,
        );
        let order = self.next_item_order;
        self.next_item_order += 1;
        let entity = self.ecs.spawn(items::DroppedItem { state, order }).id();
        self.item_order.push(entity);
    }
    fn egg_laid(&mut self, egg: crate::lay_egg::Laid) {
        self.point(egg.value, egg.position, Some(egg.velocity.to_array()));
        let clock = self.frame.game_time;
        let sound = self.audio().0.as_mut().map(|audio| {
            audio.fixed(
                "Audio/EggLaid".into(),
                1.,
                egg.pitch,
                egg.position,
                2.,
                clock,
            )
        });
        if let Some(sound) = sound {
            self.sound(sound, true);
        }
        self.events.save = true;
    }
    fn creature_footfall(&mut self, id: u64, loudness: f32) {
        let Some(entity) = entity(self.ecs, BodyId::Creature(id)) else {
            return;
        };
        let Some(body) = self.ecs.get::<PhysicalBody>(entity) else {
            return;
        };
        let body = &body.body;
        let position = Vec3::from_array(body.position);
        let material = crate::footsteps::material(
            self.terrain
                .value((position + Vec3::Y * 0.1).floor().as_ivec3()),
            body.standing,
            body.immersion_depth,
            body.immersion_fluid == Some(18),
            body.motion.ladder,
        );
        if material.is_empty() {
            return;
        }
        let custom = self
            .ecs
            .get::<CreatureIdentity>(entity)
            .and_then(|kind| {
                self.ecs
                    .resource::<models::Profiles>()
                    .quadrupeds
                    .profiles
                    .get(&kind.model)
            })
            .and_then(|p| p.custom.get(material))
            .cloned();
        let clock = self.frame.game_time;
        let sounds = self
            .audio()
            .0
            .as_mut()
            .map(|audio| {
                audio
                    .footstep(material_audio::Footstep {
                        material,
                        custom: custom.as_deref(),
                        wetness: None,
                        position,
                        loudness,
                        clock,
                    })
                    .1
            })
            .unwrap_or_default();
        self.events.save = true;
        for sound in sounds {
            self.sound(sound, true);
        }
    }
    fn body_health(&self, id: BodyId) -> f32 {
        entity(self.ecs, id)
            .and_then(|entity| self.ecs.get::<Life>(entity))
            .map_or(0., |life| life.health)
    }
    fn npc_melee(
        &mut self,
        source: &crate::npc_combat::Source,
        miner: &mut combat::Miner,
        id: BodyId,
        _point: Vec3,
        direction: Vec3,
    ) -> f32 {
        let result = self.strike(source, miner, id, direction);
        match result {
            Ok(health) => health,
            Err(error) => {
                self.events.error = Some(error);
                self.body_health(id)
            }
        }
    }
    fn strike(
        &mut self,
        source: &crate::npc_combat::Source,
        miner: &mut combat::Miner,
        id: BodyId,
        direction: Vec3,
    ) -> Result<f32, String> {
        let Some(entity) = entity(self.ecs, id) else {
            return Ok(0.);
        };
        if self.ecs.get::<BodyPending>(entity).is_some() {
            return Ok(0.);
        }
        let velocity = Vec3::from_array(
            self.ecs
                .get::<PhysicalBody>(entity)
                .ok_or("AI strike body missing")?
                .body
                .velocity,
        );
        let profiles = self.ecs.resource::<combat::Profiles>().clone();
        let profile = profiles
            .data()
            .profiles
            .get(source.template)
            .ok_or_else(|| format!("Unknown combat source {}", source.template))?;
        let Some(swing) = miner.hit_with(
            profiles.data(),
            &combat::Hit {
                time: self.frame.game_time,
                item: 0,
                power: profile.power,
                strength: 1.,
                target_velocity: velocity,
                player: false,
                sufficient: true,
            },
        ) else {
            return Ok(self.body_health(id));
        };
        let report = strikes::apply(
            self.ecs,
            strikes::Request {
                target: id,
                source: Some(strikes::Source {
                    id: source.body.id,
                    mass: source.mass,
                    name: profile.name.clone(),
                    verbs: profile.verbs.clone(),
                }),
                power: swing.power,
                direction,
                melee: true,
                experience: false,
            },
        )?;
        let Some(mut report) = report else {
            return Ok(self.body_health(id));
        };
        if let Some(clothing) = report.clothing.take() {
            let at = Vec3::from_array(clothing.position);
            for effect in clothing.effects {
                match effect {
                    crate::clothing::Effect::Drop(value) => self.point(value, at, None),
                    crate::clothing::Effect::Message(text) => self
                        .events
                        .messages
                        .push((clothing.player, ServerMessage::Notification(text))),
                    crate::clothing::Effect::Sound { directory, pitch } => {
                        let effect = crate::blast::Effect::Sound {
                            directory,
                            pitch,
                            position: at.to_array(),
                            minimum: 4.,
                        };
                        for (&listener, &position) in &self.audience {
                            if position.distance_squared(at) <= 160f32.powi(2) {
                                self.events
                                    .messages
                                    .push((listener, ServerMessage::BlastEffect(effect.clone())));
                            }
                        }
                    }
                    crate::clothing::Effect::Debris => {
                        self.events.unsupported.insert("ClothingBreakDebris".into());
                    }
                }
            }
        }
        if let Some((id, random)) = report.clothing_random {
            self.events.clothing_random.insert(id, random);
        }
        self.events.save |= report.save_requested;
        if report.outcome.attacked
            && let BodyId::Creature(target) = id
        {
            self.react(reactions::Operation::Attacked {
                creature: target,
                attacker: source.body.id,
                position: source.body.position,
                frame: Some(source.body.clone()),
            });
        }
        if let Some(pitch) = report.outcome.body_pitch {
            let clock = self.frame.game_time;
            let sound = self.audio().0.as_mut().and_then(|audio| {
                audio.select_paths(
                    &profiles.data().body_sounds,
                    1.,
                    pitch,
                    Vec3::from_array(report.position),
                    4.,
                    clock,
                )
            });
            if let Some(sound) = sound {
                self.sound(sound, false);
            }
        }
        if report.outcome.killed
            && let BodyId::Creature(id) = id
        {
            models::apply_death_side(self.ecs, id, source.body.center())?;
        }
        self.events.save = true;
        Ok(report.health)
    }
}

pub struct Context<'a> {
    pub terrain: &'a mut Terrain,
    pub catalog: &'a mut Catalog,
    pub lighting: &'a mut crate::lighting::State,
    pub spatial: &'a mut crate::body_space::BodySpace,
    pub paths: &'a mut crate::pathfinding::Scheduler,
    pub frame: Frame,
    pub rules: Rules,
    pub sky: f32,
}
pub struct Batch {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub connected: BTreeSet<PlayerId>,
    pub creatures: Vec<crate::authority::Creature>,
    pub pickables: crate::pickables::Pickables,
    pub shared: Option<combat::Shared>,
    pub audio: Option<material_audio::State>,
    pub friendly_fire: bool,
}
pub struct Output {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub creatures: Vec<crate::authority::Creature>,
    pub pickables: crate::pickables::Pickables,
    pub shared: Option<combat::Shared>,
    pub audio: Option<material_audio::State>,
    pub events: Events,
}
impl AuthorityWorld {
    pub fn brains(&mut self, context: Context<'_>, batch: Batch) -> Result<Output, String> {
        let mut players = Vec::new();
        for actor in batch.players.into_values() {
            let online = batch.connected.contains(&actor.view.id);
            players.push((actor.view.id, !online && actor.body.is_none()));
            spawn_player(&mut self.world, actor, online)?;
        }
        for creature in batch.creatures {
            spawn_creature(&mut self.world, creature)?;
        }
        self.world.insert_resource(context.frame);
        self.world.insert_resource(context.rules);
        self.world.insert_resource(Policy {
            enabled: true,
            sky: context.sky,
        });
        self.world.insert_resource(items::Pool(batch.pickables));
        self.world.insert_resource(strikes::State(batch.shared));
        self.world.insert_resource(strikes::Policy {
            friendly_fire: batch.friendly_fire,
        });
        self.world.insert_resource(reactions::Audio(batch.audio));
        self.world.resource_mut::<reactions::Audience>().0 = None;
        std::mem::swap(context.terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(context.catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(
            context.lighting,
            &mut self.world.resource_mut::<population::LogicalLight>().0,
        );
        std::mem::swap(
            context.spatial,
            &mut self.world.resource_mut::<SpatialIndex>().0,
        );
        std::mem::swap(context.paths, &mut self.world.resource_mut::<Paths>().0);
        self.world.run_schedule(BrainStep);
        std::mem::swap(context.terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(context.catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(
            context.lighting,
            &mut self.world.resource_mut::<population::LogicalLight>().0,
        );
        std::mem::swap(
            context.spatial,
            &mut self.world.resource_mut::<SpatialIndex>().0,
        );
        std::mem::swap(context.paths, &mut self.world.resource_mut::<Paths>().0);
        let mut output_players = BTreeMap::new();
        for (id, cold) in players {
            let (mut actor, _) = take_player(&mut self.world, id)?;
            if cold {
                actor.body = None;
            }
            output_players.insert(id, actor);
        }
        let ids: Vec<_> = self
            .world
            .resource::<Identities>()
            .creatures
            .keys()
            .copied()
            .collect();
        let mut creatures = Vec::new();
        for id in ids {
            creatures.push(take_creature(&mut self.world, id)?.0);
        }
        let mut order: Vec<_> = self
            .world
            .query::<(Entity, &items::DroppedItem)>()
            .iter(&self.world)
            .map(|(e, p)| (p.order, e))
            .collect();
        order.sort_by_key(|(order, _)| *order);
        let mut pickables = std::mem::take(&mut self.world.resource_mut::<items::Pool>().0);
        for (_, entity) in order {
            let item = self
                .world
                .entity_mut(entity)
                .take::<items::DroppedItem>()
                .ok_or("Brain point item missing")?;
            pickables.items.push(item.state);
            self.world.despawn(entity);
        }
        Ok(Output {
            players: output_players,
            creatures,
            pickables,
            shared: self.world.resource_mut::<strikes::State>().0.take(),
            audio: self.world.resource_mut::<reactions::Audio>().0.take(),
            events: std::mem::take(&mut *self.world.resource_mut::<Events>()),
        })
    }
}

#[cfg(test)]
#[path = "brains_tests.rs"]
mod tests;
