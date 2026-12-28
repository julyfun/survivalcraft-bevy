//! Ordered default-component AI operates on the same entities as damage and motion.
use super::{entities::*, *};
pub use super::mod_brains::{BrainEntry, BrainRegistry, ModBrainSlot, ModBrains};
use sc_world::{
    animal_eating, combat,
    creature_chase::{self, Body},
    creature_motion::Rotation,
    material_audio,
    pickables::Pickable,
    protocol::ServerMessage,
};
use std::collections::HashMap;

#[derive(Resource, Default)]
pub struct Paths(pub sc_world::pathfinding::Scheduler);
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
        .init_resource::<BrainRegistry>()
        .init_resource::<mod_brains::RemovedModBrains>()
        .init_schedule(BrainStep)
        .add_systems(BrainStep, advance)
        .add_systems(
            actors::ActorsStep,
            (riding::advance, advance).chain().in_set(Phase::Brains),
        );
    app.add_systems(
        AuthorityStep,
        (riding::advance, advance)
            .chain()
            .in_set(FixturePhase::Brains),
    );
}
pub(super) fn entity(world: &World, id: BodyId) -> Option<Entity> {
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
                .resource::<Catalog>()
                .creatures
                .combat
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
            .resource::<Catalog>()
            .creatures
            .fish
            .contains_key(&kind.model)
        {
            sc_world::fish_model::eye(position, axes[1], rotation.forward(), body.profile.size)
        } else {
            position
                + axes[1] * 0.95 * body.profile.size[1]
                + rotation.forward() * 0.45 * body.profile.size[2]
        };
        (
            rotation,
            eye,
            world
                .resource::<Catalog>()
                .creatures
                .escape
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
        let name = world
            .get::<CreatureIdentity>(entity)
            .ok_or("Brain creature identity missing")?
            .model
            .clone();
        let profile = world
            .resource::<Catalog>()
            .creatures
            .bodies
            .get(&name)
            .copied();
        let position = {
            let mut physical = world
                .get_mut::<PhysicalBody>(entity)
                .ok_or("Brain body missing")?;
            if let Some(profile) = profile {
                physical.body.profile = profile;
            }
            Vec3::from_array(physical.body.position)
        };
        let center = sc_world::terrain::key(position.floor().as_ivec3());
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
    world.resource_mut::<items::Registry>().0 = points.iter().copied().collect();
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
    light: &'a sc_world::lighting::State,
    paths: &'a mut sc_world::pathfinding::Scheduler,
    frame: Frame,
    rules: Rules,
    sky: f32,
    food_index: HashMap<u64, Entity>,
    item_order: Vec<Entity>,
    next_item_order: usize,
    audience: BTreeMap<PlayerId, Vec3>,
    events: &'a mut Events,
}
/// Maximum nearby living bodies forwarded to each mod brain per tick.
pub const MAX_NEARBY_BODIES: usize = 16;
/// Upper bound on native A* node budget requested by a mod's `move_to`.
const MAX_MOD_PATH_POSITIONS: u32 = 512;

struct ActiveBatchItem {
    base_seed: u32,
    has_combat: bool,
    hit: bool,
    mass: f32,
    reach: f32,
    name: String,
    me: Body,
    bodies: Vec<Body>,
}

struct QueuedBatchItem {
    entity: Entity,
    id: u64,
    slot_index: usize,
    active_ctx: Option<ActiveBatchItem>,
}

struct PendingBatch {
    batch: std::sync::Arc<dyn mod_brains::BrainBatch>,
    items: Vec<QueuedBatchItem>,
    inputs: Vec<sc_mod_api::BrainInput>,
    removed: Vec<u64>,
}

impl PendingBatch {
    fn new(batch: std::sync::Arc<dyn mod_brains::BrainBatch>) -> Self {
        Self {
            batch,
            items: Vec::new(),
            inputs: Vec::new(),
            removed: Vec::new(),
        }
    }
}

fn sanitize_importance(value: f32) -> f32 {
    if value.is_finite() && value > 0. {
        value
    } else {
        0.
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_mod_output(
    terrain: &Terrain,
    slot: &mut ModBrainSlot,
    b: &mut sc_world::creature_behavior::State,
    n: &mut sc_world::creature_navigation::State,
    me: &Body,
    bodies: &mut Vec<Body>,
    frames: &BTreeMap<BodyId, Body>,
    active: bool,
    has_combat: bool,
    hit: bool,
    reach: f32,
    next: f32,
    pilot: sc_mod_api::Pilot,
    pending_hits: &mut Vec<(BodyId, Vec3)>,
) {
    slot.importance = sanitize_importance(next);
    if !active {
        slot.last_move = None;
        return;
    }
    match pilot.movement {
        sc_mod_api::MoveIntent::Keep => {}
        sc_mod_api::MoveIntent::Stop => {
            b.path.stop(&mut n.pilot, me.position);
            slot.last_move = None;
        }
        sc_mod_api::MoveIntent::MoveTo(order) => {
            if mod_brains::finite3(order.point)
                && order.speed.is_finite()
                && order.range.is_finite()
            {
                let dest = Vec3::from_array(order.point);
                let changed = b.path.target.point.is_none()
                    || slot.last_move.is_none_or(|prev| {
                        Vec3::from_array(prev.point).distance_squared(dest) > 0.0625
                            || (prev.speed - order.speed).abs() > 0.05
                            || (prev.range - order.range).abs() > 0.05
                            || prev.max_positions != order.max_positions
                    });
                if changed {
                    b.path.set_search(
                        sc_world::navigation::Target {
                            point: Some(dest),
                            speed: order.speed.clamp(0., 1.5),
                            range: order.range.max(0.1),
                            ..Default::default()
                        },
                        order.max_positions.min(MAX_MOD_PATH_POSITIONS) as usize,
                        false,
                    );
                    slot.last_move = Some(order);
                }
            }
        }
    }
    if let Some(p) = pilot.look_at.filter(|&p| mod_brains::finite3(p)) {
        n.look_at = Some(Vec3::from_array(p));
    }
    if pilot.jump.is_finite() && pilot.jump > 0. {
        n.collision_jump = n.collision_jump.max(pilot.jump.clamp(0., 1.));
    }
    if let Some(api_target) = pilot.attack {
        let target_id = mod_brains::from_api_id(api_target);
        if let Some(target_body) = frames.get(&target_id).cloned() {
            if !bodies.iter().any(|body| body.id == target_id) {
                bodies.push(target_body.clone());
            }
            if creature_chase::in_range(me, &target_body, bodies) {
                n.attack_order = true;
            }
            if has_combat
                && hit
                && let Some((hit_id, point)) =
                    creature_chase::get_hit(terrain, me, &target_body, bodies, reach)
            {
                pending_hits.push((hit_id, point));
            }
        }
    }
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
        let herds: BTreeMap<_, _> = {
            let defs = &self.ecs.resource::<Catalog>().creatures;
            creatures
                .iter()
                .filter_map(|&(id, entity)| {
                    let name = &self.ecs.get::<CreatureIdentity>(entity)?.model;
                    defs.fear
                        .get(name)
                        .map(|p| (BodyId::Creature(id), p.herd.clone()))
                })
                .collect()
        };
        let riders: BTreeMap<_, _> = ids
            .players
            .values()
            .filter_map(|&e| {
                let rider = self.ecs.get::<riding::Rider>(e)?;
                self.ecs.get::<Simulated>(e)?;
                Some((rider.mount, e))
            })
            .collect();
        let player_held: BTreeMap<BodyId, (u32, bool)> =
            if self.ecs.resource::<BrainRegistry>().is_empty() {
                BTreeMap::new()
            } else {
                ids.players
                    .iter()
                    .filter_map(|(&pid, &e)| {
                        self.ecs.get::<Simulated>(e)?;
                        let selected = self.ecs.get::<CharacterValues>(e)?.selected as usize;
                        let value = self
                            .ecs
                            .get::<Equipment>(e)?
                            .inventory
                            .slot(selected)
                            .value;
                        let holding_food = value != 0
                            && sc_world::food::properties(value).is_some_and(|p| p.nutrition > 0.);
                        Some((BodyId::Player(pid), (value, holding_food)))
                    })
                    .collect()
            };
        let mut frames = frames;
        let mut pending_batches: BTreeMap<String, PendingBatch> = BTreeMap::new();
        for (id, entity) in creatures {
            self.update(
                id,
                entity,
                riders.get(&id).copied(),
                &mut frames,
                &herds,
                &player_held,
                &mut pending_batches,
            )?;
            if self.events.error.is_some() {
                break;
            }
        }
        let has_removed = self
            .ecs
            .get_resource::<mod_brains::RemovedModBrains>()
            .is_some_and(|r| !r.0.is_empty());
        if self.events.error.is_none() && (!pending_batches.is_empty() || has_removed) {
            self.flush_mod_batches(pending_batches, &mut frames);
        }
        Ok(())
    }
    #[allow(clippy::too_many_arguments)]
    fn update(
        &mut self,
        id: u64,
        entity: Entity,
        rider: Option<Entity>,
        frames: &mut BTreeMap<BodyId, Body>,
        herds: &BTreeMap<BodyId, String>,
        player_held: &BTreeMap<BodyId, (u32, bool)>,
        pending_batches: &mut BTreeMap<String, PendingBatch>,
    ) -> Result<(), String> {
        use crate::creature_reactions::{VoiceCall, select_voice};
        use sc_world::herding::Behavior::*;
        use sc_world::{creature_behavior as behavior, creature_fear as fear};
        let dt = self.frame.dt;
        let mode = self.rules.mode;
        let name = self
            .ecs
            .get::<CreatureIdentity>(entity)
            .ok_or("Brain identity missing")?
            .model
            .clone();
        let defs = &self.ecs.resource::<Catalog>().creatures;
        let Some(profile) = defs.navigation.get(&name).cloned() else {
            return Ok(());
        };
        let (xp_fly, xp_swim) = defs
            .escape
            .get(&name)
            .map(|xp| (xp.fly, xp.swim))
            .ok_or_else(|| format!("Missing escape profile {name}"))?;
        let radius = defs
            .chase_profile(&name)
            .map_or(16., |p| p.day_range.max(p.night_range).max(30.));
        let idle_profile = defs.roaming.get(&name).map(|p| (p.walk, p.look, p.fly, p.swim));
        let behavior_flags = defs.behavior.get(&name).map_or([false, false], |p| [p.walk, p.look]);
        let fp = defs.fear.get(&name).filter(|p| p.run).cloned();
        let herd_profile = defs.fear.get(&name).cloned();
        let cp = defs.chase_profile(&name).cloned();
        let has_herd = defs.milking.get(&name).and_then(|p| p.herd.as_ref()).is_some();
        let ep = defs.animal_food.get(&name).cloned();
        let rp = defs.random_feed.get(&name).copied();
        let lp = defs.eggs.get(&name).copied();
        let egg_index = defs.egg_type(&name).map(|e| e.index);
        let mount_profile = defs.mounts.get(&name).cloned();
        let seed = self.rules.seed ^ id as u32;
        let mod_importances: Vec<f32> = if !self.ecs.resource::<BrainRegistry>().is_empty() {
            let missing = self.ecs.get::<ModBrains>(entity).is_none();
            if missing
                && let Some(entries) = self
                    .ecs
                    .resource::<BrainRegistry>()
                    .get(&name)
                    .filter(|e| !e.is_empty())
                    .map(<[_]>::to_vec)
            {
                self.ecs
                    .entity_mut(entity)
                    .insert(ModBrains::from_entries(id, &entries, seed));
            }
            self.ecs
                .get::<ModBrains>(entity)
                .map(|mb| mb.slots.iter().map(|s| s.importance).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let radius = if mod_importances.is_empty() {
            radius
        } else {
            radius.max(24.)
        };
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
                sc_world::creature_navigation::State::new(seed ^ 0x50494c54, seed ^ 0x4c4f434f, yaw)
            });
            state.initialize(&profile);
            state.motion.speeds[0]
        };
        self.ecs
            .get_mut::<PhysicalBody>(entity)
            .ok_or("Brain body missing")?
            .body
            .profile
            .walk = speed;
        let me = body_frame(self.ecs, BodyId::Creature(id)).ok_or("Brain frame missing")?;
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
        let [cx, _, cz] = body.motion.collision;
        let blocked = (cx != 0. || cz != 0.) && me.velocity.xz().length_squared() < 0.25;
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
        let Some((idle_walk, idle_look, idle_fly, idle_swim)) = idle_profile else {
            n.pilot.stop(me.position);
            self.ecs
                .get_mut::<CreatureBehavior>(entity)
                .ok_or("Brain behavior disappeared")?
                .navigation = Some(n);
            return Ok(());
        };
        debug_assert_eq!([idle_walk, idle_look], behavior_flags);
        if idle_fly && n.fly.is_none() {
            n.fly = Some(sc_world::creature_roaming::State::new(seed ^ 0x464c5952));
        }
        if idle_swim && n.swim.is_none() {
            n.swim = Some(sc_world::creature_roaming::State::new(seed ^ 0x53574d52));
        }
        let mut b = n.behavior.take().unwrap_or_else(|| {
            behavior::State::new([
                seed ^ 0x57414c4b,
                seed ^ 0x4c4f4f4b,
                seed ^ 0x50415448,
                seed ^ 0x4c4f4f50,
            ])
        });
        b.initialize_components(&mut n.pilot, me.position, [idle_walk, idle_look]);
        if fp.is_some() && n.fear.is_none() {
            n.fear = Some(fear::State::new(seed ^ 0x46454152));
        }
        if xp_fly && n.fly_escape.is_none() {
            n.fly_escape = Some(sc_world::creature_escape::Fly::new(seed ^ 0x464c5941));
        }
        if xp_swim && n.swim_escape.is_none() {
            n.swim_escape = Some(sc_world::creature_escape::Swim::new(seed ^ 0x53574d41));
        }
        if cp.is_some() && n.chase.is_none() {
            n.chase = Some(creature_chase::State::new(seed ^ 0x43484153));
        }
        if has_herd && n.herd.is_none() {
            n.herd = Some(sc_world::herding::State::new(seed ^ 0x48455244));
        }
        if ep.is_some() && n.eating.is_none() {
            n.eating = Some(sc_world::animal_eating::State::new(seed ^ 0x45415450));
        }
        if rp.is_some() && n.random_feed.is_none() {
            n.random_feed = Some(sc_world::random_feed::State::new(seed ^ 0x52464545));
        }
        if let Some(r) = n.random_feed.as_mut() {
            r.initialize();
        }
        if lp.is_some() && n.laying.is_none() {
            n.laying = Some(sc_world::lay_egg::State::new(seed ^ 0x4c415945));
        }
        let mount_behavior = if let Some(mount) = mount_profile.as_ref() {
            let nearby = bodies.iter().any(|b| {
                b.player && b.health > 0. && b.position.distance_squared(me.position) < 16.
            });
            let fed = n
                .eating
                .as_ref()
                .is_some_and(|e| e.satiation > 0. || e.feed);
            n.steed(seed).behavior(
                mount,
                self.frame.game_time,
                dt,
                rider.is_some(),
                nearby,
                fed,
            )
        } else {
            sc_world::riding::Behavior::Free
        };
        let idle_candidates = [(Walk, b.walk.importance), (Look, b.look.importance)];
        let actions = [
            (Fear, n.fear.as_ref().map_or(0., |s| s.importance)),
            (Chase, n.chase.as_ref().map_or(0., |s| s.importance)),
            (Herd, n.herd.as_ref().map_or(0., |s| s.importance)),
            (Eat, n.eating.as_ref().map_or(0., |s| s.importance)),
            (
                RandomFeed,
                n.random_feed.as_ref().map_or(0., |s| s.importance),
            ),
            (LayEgg, n.laying.as_ref().map_or(0., |s| s.importance)),
            (Fly, n.fly.as_ref().map_or(0., |s| s.importance)),
            (Swim, n.swim.as_ref().map_or(0., |s| s.importance)),
            (
                FlyEscape,
                n.fly_escape.as_ref().map_or(0., |s| s.importance),
            ),
            (
                SwimEscape,
                n.swim_escape.as_ref().map_or(0., |s| s.importance),
            ),
            (Mount, mount_behavior.importance()),
            (Respond, n.signal.map_or(0., |s| s.importance(self.frame.game_time))),
        ];
        let mod_candidates = mod_importances
            .iter()
            .enumerate()
            .map(|(i, &value)| (Mod(i as u8), value));
        let selected = sc_world::herding::select(
            me.health > 0.,
            idle_candidates
                .into_iter()
                .chain(actions)
                .chain(mod_candidates),
        );
        let mount_active = selected == Some(Mount);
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
            actions
                .iter()
                .map(|&(_, value)| value)
                .chain(mod_importances.iter().copied())
                .fold(0_f32, f32::max),
            [idle_walk, idle_look],
        );
        for (kind, state) in [(Fly, n.fly.as_mut()), (Swim, n.swim.as_mut())] {
            if let Some(state) = state {
                idle += state.update(
                    &crate::roaming_server::Environment {
                        terrain: self.terrain,
                        light: self.light,
                    },
                    &mut b.path,
                    &mut n.pilot,
                    &sc_world::creature_roaming::Context {
                        position: me.position,
                        center: 0.5 * (me.min + me.max),
                        dt,
                        active: selected == Some(kind),
                        fly: kind == Fly,
                    },
                );
            }
        }
        for _ in 0..idle {
            let tone = select_voice(
                &self.ecs.resource::<Catalog>().creatures,
                &mut n.voice,
                seed ^ 0x564f4943,
                &name,
                VoiceCall::Idle,
                self.frame.game_time,
            );
            self.emit_creature_tone(tone, me.position);
        }
        if !mount_active {
            b.path.update_with_search(
                &mut b.path_random,
                &mut n.pilot,
                &sc_world::creature_path::Context {
                    time: self.frame.game_time,
                    position: me.position,
                    walk: n.motion.speeds[0],
                    size,
                    auto_interact: cp.as_ref().map_or(0., |p| p.auto_interact),
                    climb: profile.climb,
                },
                |request, result| self.paths.queue(id, request, result),
            );
        }
        if let (Some(f), Some(p)) = (n.fear.as_mut(), fp.as_ref()) {
            f.active = selected == Some(Fear);
            if p.flee_mask != 0
                && f.attacker.is_none()
                && let Some(threat) = bodies
                    .iter()
                    .filter(|b| {
                        b.id != me.id
                            && b.health > 0.
                            && (b.category & p.flee_mask) != 0
                            && b.position.distance_squared(me.position) < 36.
                    })
                    .min_by(|a, b| {
                        a.position
                            .distance_squared(me.position)
                            .total_cmp(&b.position.distance_squared(me.position))
                    })
            {
                f.attacked(threat.id, threat.position);
            }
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
                        && herds.get(&id).is_some_and(|h| h.as_str() == p.herd)
                    {
                        let delta = me.position - other.position;
                        if sc_world::navigation::dot(delta, delta) < p.herd_range * p.herd_range {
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
                    &self.ecs.resource::<Catalog>().creatures,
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
                    frames.get(&id).map(|b| sc_world::creature_escape::Threat {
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
                &sc_world::creature_escape::FlyContext {
                    position: me.position,
                    forward: me.rotation.forward(),
                    health: me.health,
                    change,
                    time: self.frame.game_time,
                    active: selected == Some(FlyEscape),
                    threats: &threats,
                },
            );
            if let Some(pitch) = actions.wings {
                self.creature_wings(me.position, pitch);
                let tone = select_voice(
                    &self.ecs.resource::<Catalog>().creatures,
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
            let herd = herd_profile.as_ref().and_then(|p| {
                sc_world::herding::center(
                    &p.herd,
                    p.herd_range,
                    me.position,
                    frames.iter().filter_map(|(id, b)| {
                        matches!(id, BodyId::Creature(_)).then_some((
                            b.position,
                            b.health,
                            herds.get(id).map(String::as_str),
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
                &sc_world::creature_escape::SwimContext {
                    position: me.position,
                    center: me.center(),
                    health: me.health,
                    change,
                    dt,
                    active: selected == Some(SwimEscape),
                    attacker,
                    herd,
                },
            );
        }
        let mut voices = Vec::new();
        let reach = if self.rules.survival { 5. } else { 7.5 };
        if let (Some(chase), Some(p)) = (n.chase.as_mut(), cp.as_ref()) {
            chase.active = selected == Some(Chase);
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
                reach,
            };
            let mut actions = chase.begin_update(&context, self.terrain);
            if let Some((target, point, direction)) = actions.hit {
                let health = self.apply_melee_hit(
                    &mut n.combat,
                    seed,
                    &me,
                    mass,
                    &name,
                    frames,
                    target,
                    point,
                    direction,
                );
                chase.complete_hit(target, health);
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
        let herd_idle = if let (Some(h), Some(p)) = (n.herd.as_mut(), herd_profile.as_ref()) {
                let idle = h.update(
                    &mut b.path,
                    &sc_world::herding::Context {
                        active: selected == Some(Herd),
                        periodic: sc_world::vitals::periodic(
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
                        sc_world::herding::center(
                            &p.herd,
                            p.herd_range,
                            me.position,
                            frames.iter().filter_map(|(id, b)| {
                                matches!(id, BodyId::Creature(_)).then_some((
                                    b.position,
                                    b.health,
                                    herds.get(id).map(String::as_str),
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
        let eating = if let (Some(e), Some(p)) = (n.eating.as_mut(), ep.as_ref()) {
            e.update(
                &mut b.path,
                &mut Food {
                    world: &mut *self.ecs,
                    index: &self.food_index,
                    order: &self.item_order,
                },
                p,
                &sc_world::animal_eating::Context {
                    position: me.position,
                    eye: me.eye,
                    time: self.frame.game_time,
                    dt,
                    active: selected == Some(Eat),
                    periodic: sc_world::vitals::periodic(
                        self.frame.game_time,
                        dt,
                        0.25,
                        f64::from(me.hash % 100) * 0.01,
                    ),
                },
            )
        } else {
            sc_world::animal_eating::Actions::default()
        };
        if eating.consumed {
            self.events.save = true;
        }
        if eating.look_at.is_some() {
            n.look_at = eating.look_at;
        }
        b.look_random_order |= eating.look_random;
        let random_feed = if let (Some(f), Some(auto)) = (n.random_feed.as_mut(), rp) {
            f.update(
                &mut b.path,
                &sc_world::random_feed::Context {
                    position: me.position,
                    forward: me.rotation.forward(),
                    active: selected == Some(RandomFeed),
                    standing,
                    dt,
                    auto,
                },
                |x, z| self.terrain.top_height(x, z),
            )
        } else {
            sc_world::random_feed::Actions::default()
        };
        b.look_random_order |= random_feed.look_random;
        let laying = if let (Some(s), Some(frequency)) = (n.laying.as_mut(), lp) {
            s.update(
                &mut b.path,
                &sc_world::lay_egg::Context {
                    position: me.position,
                    forward: me.rotation.forward(),
                    up: me.rotation.axes()[1],
                    right: me.rotation.right(),
                    min: me.min,
                    max: me.max,
                    look: n.motion.look,
                    clock: self.frame.game_time,
                    dt,
                    active: selected == Some(LayEgg),
                    standing,
                },
                frequency,
                egg_index,
                |x, z| self.terrain.top_height(x, z),
            )
        } else {
            sc_world::lay_egg::Actions::default()
        };
        if let Some(look) = laying.look {
            n.motion.look_order = look;
        }
        if !mod_importances.is_empty() {
            let has_combat = self
                .ecs
                .resource::<Catalog>()
                .creatures
                .combat
                .contains_key(&name);
            let chase_mask = cp.as_ref().map_or(0, |p| p.mask);
            let flee_mask = herd_profile.as_ref().map_or(0, |p| p.flee_mask);
            let last_attacker = self.ecs.get::<ModBrains>(entity).and_then(|mb| mb.last_attacker);
            let mut ranked_nearby: Vec<(u8, f32, sc_mod_api::BodyId, &Body)> = bodies
                .iter()
                .filter(|body| body.id != me.id && body.added && body.health > 0.)
                .map(|body| {
                    let api_id = mod_brains::to_api_id(body.id);
                    let tier = if body.player || last_attacker == Some(api_id) {
                        0
                    } else if (body.category & flee_mask) != 0 {
                        1
                    } else if (body.category & chase_mask) != 0 {
                        2
                    } else {
                        3
                    };
                    (tier, body.position.distance_squared(me.position), api_id, body)
                })
                .collect();
            let cmp_nearby = |a: &(u8, f32, sc_mod_api::BodyId, &Body),
                              b: &(u8, f32, sc_mod_api::BodyId, &Body)| {
                a.0.cmp(&b.0)
                    .then_with(|| a.1.total_cmp(&b.1))
                    .then_with(|| a.2.cmp(&b.2))
            };
            if ranked_nearby.len() > MAX_NEARBY_BODIES {
                ranked_nearby.select_nth_unstable_by(MAX_NEARBY_BODIES, cmp_nearby);
                ranked_nearby.truncate(MAX_NEARBY_BODIES);
                ranked_nearby.sort_unstable_by(cmp_nearby);
            }
            let mut nearby: Vec<sc_mod_api::PerceivedBody> = ranked_nearby
                .into_iter()
                .map(|(_, _, api_id, body)| {
                    let (held_item, holding_food) =
                        player_held.get(&body.id).copied().unwrap_or((0, false));
                    sc_mod_api::PerceivedBody {
                        id: api_id,
                        position: body.position.to_array(),
                        velocity: body.velocity.to_array(),
                        health: body.health,
                        category: body.category,
                        player: body.player,
                        held_item,
                        holding_food,
                    }
                })
                .collect();
            let world_view = mod_brains::TerrainWorld(self.terrain);
            let mut pending_hits: Vec<(BodyId, Vec3)> = Vec::new();
            if let Some(mut mb) = self.ecs.get_mut::<ModBrains>(entity) {
                let slot_count = mb.slots.len();
                let last_attacker = mb.last_attacker;
                for (i, slot) in mb.slots.iter_mut().enumerate() {
                    let active = selected == Some(Mod(i as u8));
                    let slot_nearby = if i + 1 == slot_count {
                        std::mem::take(&mut nearby)
                    } else {
                        nearby.clone()
                    };
                    let make_input = |slot_dt: f32, slot_nearby: Vec<sc_mod_api::PerceivedBody>| {
                        sc_mod_api::BrainInput {
                            id,
                            seed: slot.seed,
                            active,
                            dt: slot_dt,
                            game_time: self.frame.game_time,
                            sky_light: self.sky,
                            position: me.position.to_array(),
                            velocity: me.velocity.to_array(),
                            forward: me.rotation.forward().to_array(),
                            size: size.to_array(),
                            health: me.health,
                            health_change: change,
                            standing,
                            climbing: n.motion.climbing.is_some(),
                            immersion,
                            chase_mask,
                            flee_mask,
                            path_stuck: b.path.stuck,
                            path_idle: b.path.target.point.is_none(),
                            hit_moment: hit,
                            last_attacker,
                            nearby: slot_nearby,
                        }
                    };
                    match &mut slot.kind {
                        mod_brains::SlotKind::Inline(brain) => {
                            let input = make_input(dt, slot_nearby);
                            let ctx = sc_mod_api::BrainContext {
                                input: &input,
                                world: &world_view,
                            };
                            let mut pilot = sc_mod_api::Pilot::default();
                            let next = brain.update(&ctx, &mut pilot);
                            apply_mod_output(
                                self.terrain,
                                slot,
                                &mut b,
                                &mut n,
                                &me,
                                &mut bodies,
                                frames,
                                active,
                                has_combat,
                                hit,
                                reach,
                                next,
                                pilot,
                                &mut pending_hits,
                            );
                        }
                        mod_brains::SlotKind::Batch(batch) => {
                            slot.pending_dt += dt;
                            let decimate = slot.ticked
                                && !active
                                && change >= 0.
                                && slot_nearby.is_empty()
                                && ((self.frame.tick ^ id) & 3) != 0
                                && slot.pending_dt < dt * 4.5;
                            if decimate {
                                slot.last_move = None;
                                continue;
                            }
                            let batch_dt = slot.pending_dt;
                            slot.pending_dt = 0.;
                            slot.ticked = true;
                            let active_ctx = active.then(|| ActiveBatchItem {
                                base_seed: seed,
                                has_combat,
                                hit,
                                mass,
                                reach,
                                name: name.clone(),
                                me: me.clone(),
                                bodies: std::mem::take(&mut bodies),
                            });
                            let mod_id = batch.mod_id();
                            let entry = match pending_batches.get_mut(mod_id) {
                                Some(entry) => entry,
                                None => pending_batches
                                    .entry(mod_id.to_owned())
                                    .or_insert_with(|| PendingBatch::new(batch.clone())),
                            };
                            entry.items.push(QueuedBatchItem {
                                entity,
                                id,
                                slot_index: i,
                                active_ctx,
                            });
                            entry.inputs.push(make_input(batch_dt, slot_nearby));
                        }
                    }
                }
            }
            for (hit_id, point) in pending_hits {
                self.apply_melee_hit(
                    &mut n.combat,
                    seed,
                    &me,
                    mass,
                    &name,
                    frames,
                    hit_id,
                    point,
                    me.rotation.forward(),
                );
                voices.push(creature_chase::Voice::Attack);
            }
        }
        if let Some(signal) = &mut n.signal {
            use sc_world::herding::Signal;
            if selected == Some(Respond) && rider.is_none() {
                let ids = self.ecs.resource::<Identities>();
                let neighbors = bodies.iter().filter_map(|other| {
                    let BodyId::Creature(id) = other.id else {
                        return None;
                    };
                    if other.id == me.id
                        || other.health <= 0.
                        || herds.get(&other.id) != herds.get(&me.id)
                    {
                        return None;
                    }
                    let state = self.ecs.get::<CreatureBehavior>(*ids.creatures.get(&id)?)?;
                    let Signal::Drive { force, .. } = state.navigation.as_ref()?.signal? else {
                        return None;
                    };
                    Some((other.position, force))
                });
                if !signal.update(
                    &mut b.path,
                    self.frame.game_time,
                    dt,
                    &me,
                    frames,
                    neighbors,
                ) {
                    b.path.stop(&mut n.pilot, me.position);
                    n.signal = None;
                }
            } else if let Signal::Drive { force, active } = signal {
                *active = false;
                *force -= force.normalize_or_zero() * dt;
                if force.length_squared() < 0.01 {
                    n.signal = None;
                }
            } else if rider.is_some() || signal.importance(self.frame.game_time) > 0. {
                n.signal = None;
            }
        }
        let mut stubborn_refused = false;
        if mount_active && let Some(steed) = n.steed.as_mut() {
            b.path.stop(&mut n.pilot, me.position);
            n.pilot.orders = default();
            n.pilot.next = self.frame.game_time;
            let (drive, refused) = riding::orders(
                self.ecs,
                steed,
                mount_behavior,
                rider,
                blocked,
                &self.frame,
                self.rules.survival,
            );
            steed.drive = Some(drive);
            stubborn_refused = refused;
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
        if stubborn_refused {
            self.creature_voice(id, crate::creature_reactions::VoiceCall::Pain);
        }
        if let Some(egg) = laying.egg {
            self.egg_laid(egg);
        }
        for sound in random_feed.sounds {
            match sound {
                sc_world::random_feed::Sound::Idle => self.creature_idle(id),
                sc_world::random_feed::Sound::Footstep => self.creature_footfall(id, 2.),
            }
        }
        for sound in eating.sounds {
            match sound {
                sc_world::animal_eating::Sound::IdleRecent => {
                    self.creature_voice(id, VoiceCall::IdleRecent)
                }
                sc_world::animal_eating::Sound::Footstep => self.creature_footfall(id, 2.),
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
    fn emit_creature_tone(&mut self, tone: Option<(String, f32, f32)>, position: Vec3) {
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
        self.ecs
            .resource_mut::<items::Registry>()
            .0
            .insert(order, entity);
        self.item_order.push(entity);
    }
    fn egg_laid(&mut self, egg: sc_world::lay_egg::Laid) {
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
        let material = sc_world::footsteps::material(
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
                    .resource::<Catalog>()
                    .creatures
                    .quadrupeds
                    .get(&kind.model)
            })
            .and_then(|p| p.custom.get(material))
            .cloned();
        let extra_dirs = self
            .ecs
            .resource::<Catalog>()
            .creatures
            .quadruped_directories
            .clone();
        let clock = self.frame.game_time;
        let sounds = self
            .audio()
            .0
            .as_mut()
            .map(|audio| {
                audio
                    .footstep_with_extra(
                        material_audio::Footstep {
                            material,
                            custom: custom.as_deref(),
                            wetness: None,
                            position,
                            loudness,
                            clock,
                        },
                        &extra_dirs,
                    )
                    .1
            })
            .unwrap_or_default();
        for sound in sounds {
            self.sound(sound, true);
        }
    }
    fn body_health(&self, id: BodyId) -> f32 {
        entity(self.ecs, id)
            .and_then(|entity| self.ecs.get::<Life>(entity))
            .map_or(0., |life| life.health)
    }
    fn flush_mod_batches(
        &mut self,
        mut pending_batches: BTreeMap<String, PendingBatch>,
        frames: &mut BTreeMap<BodyId, Body>,
    ) {
        if let Some(mut removed_res) = self.ecs.get_resource_mut::<mod_brains::RemovedModBrains>() {
            for (mod_id, (batch, mut ids)) in std::mem::take(&mut removed_res.0) {
                if ids.is_empty() {
                    continue;
                }
                let entry = pending_batches
                    .entry(mod_id)
                    .or_insert_with(|| PendingBatch::new(batch));
                entry.removed.append(&mut ids);
            }
        }
        let world_view = mod_brains::TerrainWorld(self.terrain);
        for pending in pending_batches.into_values() {
            let raw_outputs =
                pending
                    .batch
                    .update_batch(&world_view, &pending.inputs, &pending.removed);
            if pending.items.is_empty() {
                continue;
            }
            let valid_ids: std::collections::BTreeSet<u64> =
                pending.items.iter().map(|item| item.id).collect();
            let mut outputs = BTreeMap::new();
            for out in raw_outputs.into_iter().take(pending.inputs.len()) {
                if valid_ids.contains(&out.id) {
                    outputs.entry(out.id).or_insert(out);
                }
            }
            for item in pending.items {
                let Some(out) = outputs.remove(&item.id) else {
                    if let Some(mut mb) = self.ecs.get_mut::<ModBrains>(item.entity)
                        && let Some(slot) = mb.slots.get_mut(item.slot_index)
                    {
                        slot.importance = 0.;
                        slot.last_move = None;
                    }
                    continue;
                };
                let Some(mut active_ctx) = item.active_ctx else {
                    if let Some(mut mb) = self.ecs.get_mut::<ModBrains>(item.entity)
                        && let Some(slot) = mb.slots.get_mut(item.slot_index)
                    {
                        slot.importance = sanitize_importance(out.importance);
                        slot.last_move = None;
                    }
                    continue;
                };
                let Some(mut n) = self
                    .ecs
                    .get_mut::<CreatureBehavior>(item.entity)
                    .and_then(|mut bh| bh.navigation.take())
                else {
                    continue;
                };
                let Some(mut b) = n.behavior.take() else {
                    if let Some(mut bh) = self.ecs.get_mut::<CreatureBehavior>(item.entity) {
                        bh.navigation = Some(n);
                    }
                    continue;
                };
                let mut pending_hits: Vec<(BodyId, Vec3)> = Vec::new();
                if let Some(mut mb) = self.ecs.get_mut::<ModBrains>(item.entity)
                    && let Some(slot) = mb.slots.get_mut(item.slot_index)
                {
                    apply_mod_output(
                        self.terrain,
                        slot,
                        &mut b,
                        &mut n,
                        &active_ctx.me,
                        &mut active_ctx.bodies,
                        frames,
                        true,
                        active_ctx.has_combat,
                        active_ctx.hit,
                        active_ctx.reach,
                        out.importance,
                        out.pilot,
                        &mut pending_hits,
                    );
                }
                for (hit_id, point) in pending_hits {
                    self.apply_melee_hit(
                        &mut n.combat,
                        active_ctx.base_seed,
                        &active_ctx.me,
                        active_ctx.mass,
                        &active_ctx.name,
                        frames,
                        hit_id,
                        point,
                        active_ctx.me.rotation.forward(),
                    );
                    self.creature_attack_voice(item.id);
                }
                n.behavior = Some(b);
                if let Some(mut bh) = self.ecs.get_mut::<CreatureBehavior>(item.entity) {
                    bh.navigation = Some(n);
                }
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn apply_melee_hit(
        &mut self,
        combat: &mut Option<sc_world::combat::Miner>,
        seed: u32,
        me: &Body,
        mass: f32,
        template: &str,
        frames: &mut BTreeMap<BodyId, Body>,
        target: BodyId,
        point: Vec3,
        direction: Vec3,
    ) -> f32 {
        let miner = combat.get_or_insert_with(|| sc_world::combat::Miner::new(seed ^ 0x4d494e52));
        let health = self.npc_melee(
            &sc_world::npc_combat::Source {
                body: me,
                mass,
                template,
            },
            miner,
            target,
            point,
            direction,
        );
        if let Some(body) = frames.get_mut(&target) {
            body.health = health;
        }
        health
    }
    fn npc_melee(
        &mut self,
        source: &sc_world::npc_combat::Source,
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
        source: &sc_world::npc_combat::Source,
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
        let profile = self
            .ecs
            .resource::<Catalog>()
            .creatures
            .combat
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
                    sc_world::clothing::Effect::Drop(value) => self.point(value, at, None),
                    sc_world::clothing::Effect::Message(text) => self
                        .events
                        .messages
                        .push((clothing.player, ServerMessage::Notification(text))),
                    sc_world::clothing::Effect::Sound { directory, pitch } => {
                        let effect = sc_world::blast::Effect::Sound {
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
                    sc_world::clothing::Effect::Debris => {
                        self.events.unsupported.insert("ClothingBreakDebris".into());
                    }
                }
            }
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

#[cfg(test)]
#[path = "brains_tests.rs"]
mod tests;
