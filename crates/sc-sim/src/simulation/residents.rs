//! Resident creature components and explicit cold-scene boundaries.
//! Runtime readers borrow components; only persistence builds owned legacy records.
use super::{entities::*, *};
use crate::authority::Creature;
use sc_world::{
    locomotion::Body,
    protocol::CreatureView,
};

#[derive(Resource, Default)]
pub(super) struct Registry(pub Vec<u64>);

pub enum CreatureInput {
    Residents,
    /// An isolated import/export scene used by component replay harnesses.
    Scene(Vec<Creature>),
}
impl From<Vec<Creature>> for CreatureInput {
    fn from(value: Vec<Creature>) -> Self {
        Self::Scene(value)
    }
}

#[derive(serde::Serialize, Debug)]
#[serde(transparent)]
pub struct BodyRead<'w>(pub(super) Option<&'w Body>);
impl<'w> BodyRead<'w> {
    pub fn as_ref(&self) -> Option<&'w Body> {
        self.0
    }
    pub fn is_some(&self) -> bool {
        self.0.is_some()
    }
    pub fn is_none(&self) -> bool {
        self.0.is_none()
    }
}
#[derive(serde::Serialize, Debug)]
pub struct ViewRead<'w> {
    pub id: u64,
    pub model: &'w String,
    pub position: [f32; 3],
    pub yaw: f32,
    pub phase: f32,
    pub speed: f32,
    pub health: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pose: &'w Option<sc_world::creatures::model::View>,
}
impl ViewRead<'_> {
    pub fn owned(&self) -> CreatureView {
        CreatureView {
            id: self.id,
            model: self.model.clone(),
            position: self.position,
            yaw: self.yaw,
            phase: self.phase,
            speed: self.speed,
            health: self.health,
            pose: self.pose.clone(),
        }
    }
}
pub struct CreatureRead<'w> {
    pub entity: Entity,
    pub view: ViewRead<'w>,
    pub body: BodyRead<'w>,
    pub constant_spawn: bool,
    pub home: [f32; 2],
    pub udder: &'w Option<sc_world::milking::State>,
    pub navigation: &'w Option<sc_world::creatures::navigation::State>,
    pub model_state: &'w Option<sc_world::creatures::model::State>,
    pub loot: &'w Option<sc_world::loot::State>,
    pub life: &'w Option<sc_world::health::State>,
}
impl CreatureRead<'_> {
    pub fn saved(&self) -> Creature {
        Creature {
            view: self.view.owned(),
            body: self.body.as_ref().cloned(),
            home: self.home,
            constant_spawn: self.constant_spawn,
            udder: self.udder.clone(),
            navigation: self.navigation.clone(),
            model_state: self.model_state.clone(),
            loot: self.loot.clone(),
            life: self.life.clone(),
        }
    }
}
fn read(world: &World, id: u64) -> Option<CreatureRead<'_>> {
    let entity = *world.resource::<Identities>().creatures.get(&id)?;
    let mut creature = read_entity(world, entity, id)?;
    if world.get::<BodyPending>(entity).is_some() {
        creature.body.0 = None;
    }
    Some(creature)
}

pub(super) fn read_entity(world: &World, entity: Entity, id: u64) -> Option<CreatureRead<'_>> {
    let identity = world.get::<CreatureIdentity>(entity)?;
    let physical = world.get::<PhysicalBody>(entity)?;
    let life = world.get::<Life>(entity)?;
    let behavior = world.get::<CreatureBehavior>(entity)?;
    let model = world.get::<CreatureModel>(entity)?;
    let facing = world.get::<CreatureFacing>(entity)?;
    let view = &world.get::<CreatureProjection>(entity)?.0;
    Some(CreatureRead {
        entity,
        view: ViewRead {
            id,
            model: &identity.model,
            position: view.position,
            yaw: facing.0,
            phase: view.phase,
            speed: view.speed,
            health: life.health,
            pose: &view.pose,
        },
        body: BodyRead(Some(&physical.body)),
        constant_spawn: identity.constant_spawn,
        home: identity.home,
        udder: &behavior.udder,
        navigation: &behavior.navigation,
        loot: &behavior.loot,
        model_state: &model.0,
        life: &life.state,
    })
}

fn milk(
    In(id): In<u64>,
    identities: Res<Identities>,
    clock: Res<timeflow::WorldTime>,
    catalog: Res<Catalog>,
    mut creatures: Query<(&CreatureIdentity, &mut CreatureBehavior)>,
) -> Option<bool> {
    let entity = *identities.creatures.get(&id)?;
    let (creature, mut behavior) = creatures.get_mut(entity).ok()?;
    let udder = catalog
        .creatures
        .milking
        .get(&creature.model)?
        .udder
        .as_ref()?;
    let mut state = behavior
        .udder
        .clone()
        .unwrap_or(sc_world::milking::State { last: udder.last });
    let success = state.milk(udder, clock.elapsed);
    if success {
        behavior.udder = Some(state);
    }
    Some(success)
}
pub(super) fn milk_creature(world: &mut World, id: u64) -> Result<Option<bool>, String> {
    world
        .run_system_cached_with(milk, id)
        .map_err(|error| format!("Milking system failed: {error}"))
}
pub(super) struct Scope {
    owned: bool,
    cold: BTreeSet<u64>,
}
impl AuthorityWorld {
    pub fn creature(&self, id: u64) -> Option<CreatureRead<'_>> {
        read(&self.world, id)
    }
    pub fn creatures(&self) -> impl DoubleEndedIterator<Item = CreatureRead<'_>> {
        self.world
            .resource::<Registry>()
            .0
            .iter()
            .filter_map(|&id| read(&self.world, id))
    }
    /// Apply a cold course edit to an existing entity without suspending it.
    pub fn configure_creature(
        &mut self,
        id: u64,
        edit: impl FnOnce(&mut Creature),
    ) -> Result<(), String> {
        let entity = *self
            .world
            .resource::<Identities>()
            .creatures
            .get(&id)
            .ok_or("Unknown creature edit")?;
        if !self
            .world
            .get::<Identity>(entity)
            .is_some_and(|i| i.id == BodyId::Creature(id))
        {
            return Err("Creature edit identity is invalid".into());
        }
        let mut creature = read(&self.world, id)
            .ok_or("Creature edit components are incomplete")?
            .saved();
        edit(&mut creature);
        if creature.view.id != id {
            return Err("A creature edit cannot change its stable identity".into());
        }
        let pending = creature.body.is_none();
        let CreatureBundle {
            identity,
            creature,
            behavior,
            model,
            facing,
            projection,
            body,
            life,
            ..
        } = CreatureBundle::from(creature);
        let mut entity = self.world.entity_mut(entity);
        entity.insert((
            identity, creature, behavior, model, facing, projection, body, life,
        ));
        if pending {
            entity.insert(BodyPending);
        } else {
            entity.remove::<BodyPending>();
        }
        Ok(())
    }
    pub fn creature_count(&self) -> usize {
        self.world.resource::<Registry>().0.len()
    }
    pub fn add_creature(&mut self, creature: Creature) -> Result<Entity, String> {
        spawn_creature(&mut self.world, creature)
    }
    pub fn spawn_creature_from_template(
        &mut self,
        seed: u32,
        template: &str,
        position: Vec3,
        yaw: f32,
        duration: f32,
    ) -> Result<u64, String> {
        spawn_from_template(&mut self.world, seed, template, position, yaw, duration)
    }
    pub fn remove_creature(&mut self, id: u64) {
        remove_creature(&mut self.world, id);
    }
    pub fn clear_creatures(&mut self) {
        let ids = self.world.resource::<Registry>().0.clone();
        for id in ids {
            self.remove_creature(id);
        }
    }
    pub fn restore_creatures(&mut self, creatures: Vec<Creature>) -> Result<(), String> {
        let mut ids = BTreeSet::new();
        if creatures.iter().any(|c| !ids.insert(c.view.id)) {
            return Err("Duplicate restored creature identity".into());
        }
        self.clear_creatures();
        for creature in creatures {
            self.add_creature(creature)?;
        }
        Ok(())
    }
    pub fn saved_creatures(&self) -> Vec<Creature> {
        self.creatures().map(|c| c.saved()).collect()
    }
    pub(super) fn set_creature_order(&mut self, source_order: bool) -> Result<(), String> {
        set_creature_order(&mut self.world, source_order)
    }

    pub(super) fn enter_creatures(
        &mut self,
        input: CreatureInput,
        source_order: bool,
    ) -> Result<Scope, String> {
        let owned = match input {
            CreatureInput::Residents => false,
            CreatureInput::Scene(creatures) => {
                if !self.world.resource::<Identities>().creatures.is_empty() {
                    return Err(
                        "Isolated creature scene requires an empty resident registry".into(),
                    );
                }
                self.restore_creatures(creatures)?;
                true
            }
        };
        let mut cold = BTreeSet::new();
        let ids = self.world.resource::<Registry>().0.clone();
        self.set_creature_order(source_order)?;
        let identities = self.world.resource::<Identities>();
        for id in ids {
            if identities
                .creatures
                .get(&id)
                .is_some_and(|&entity| self.world.get::<BodyPending>(entity).is_some())
            {
                cold.insert(id);
            }
        }
        Ok(Scope { owned, cold })
    }
    pub(super) fn finish_creatures(
        &mut self,
        scope: Scope,
        preserve_cold: bool,
        sorted: bool,
    ) -> Result<Vec<Creature>, String> {
        if sorted {
            self.world.resource_mut::<Registry>().0.sort_unstable();
        }
        let ids = self.world.resource::<Registry>().0.clone();
        if preserve_cold {
            for &id in &scope.cold {
                if let Some(&entity) = self.world.resource::<Identities>().creatures.get(&id) {
                    self.world.entity_mut(entity).insert(BodyPending);
                }
            }
        }
        if !scope.owned {
            return Ok(Vec::new());
        }
        let mut output = Vec::with_capacity(ids.len());
        for id in ids {
            let cold = self.creature(id).is_some_and(|c| c.body.is_none());
            let (mut creature, _) = take_creature(&mut self.world, id)?;
            if cold {
                creature.body = None;
            }
            output.push(creature);
        }
        Ok(output)
    }
}

pub(super) fn replace_template(
    world: &mut World,
    id: u64,
    template: &str,
    duration: f32,
) -> Result<bool, String> {
    let Some(creature) = read(world, id).filter(|c| c.view.health > 0.) else {
        return Ok(false);
    };
    let body = creature.body.as_ref().ok_or("Missing creature body")?;
    let old = creature.entity;
    let mut bundle = creature_bundle(
        world,
        id,
        world.resource::<Rules>().seed,
        template,
        Vec3::from_array(body.position),
        creature.view.yaw,
        duration,
    )?;
    bundle.creature.constant_spawn = creature.constant_spawn;
    bundle.creature.home = creature.home;
    bundle.life = world.get::<Life>(old).ok_or("Missing creature life")?.clone();
    bundle.body.body.velocity = body.velocity;
    bundle.order = world
        .get::<CreatureOrder>(old)
        .ok_or("Resident creature order is missing")?
        .clone();
    let entity = world.spawn((bundle, Simulated)).id();
    world
        .resource_mut::<Identities>()
        .creatures
        .insert(id, entity);
    world.despawn(old);
    Ok(true)
}

pub(super) fn saddle(world: &mut World, id: u64) -> Result<bool, String> {
    let Some(template) = read(world, id).and_then(|c| {
        world
            .resource::<Catalog>()
            .creatures
            .saddled
            .get(c.view.model)
            .cloned()
    }) else {
        return Ok(false);
    };
    replace_template(world, id, &template, 0.)
}

pub(super) fn spawn_from_template(
    world: &mut World,
    seed: u32,
    template: &str,
    position: Vec3,
    yaw: f32,
    duration: f32,
) -> Result<u64, String> {
    let id = world
        .resource::<population::Allocation>()
        .next
        .unwrap_or_else(|| {
            world
                .resource::<Identities>()
                .creatures
                .last_key_value()
                .map_or(1, |(&id, _)| id.saturating_add(1))
        });
    if id == 0 || id >= u64::MAX / 2 {
        return Err("Creature identity space exhausted".into());
    }
    let bundle = creature_bundle(world, id, seed, template, position, yaw, duration)?;
    spawn_creature_bundle(world, bundle, false)?;
    world.resource_mut::<population::Allocation>().next = Some(id + 1);
    world
        .resource_mut::<SpatialIndex>()
        .0
        .update(BodyId::Creature(id), position);
    Ok(id)
}

fn creature_bundle(
    world: &World,
    id: u64,
    seed: u32,
    template: &str,
    position: Vec3,
    yaw: f32,
    duration: f32,
) -> Result<CreatureBundle, String> {
    let defs = &world.resource::<Catalog>().creatures;
    let profile = *defs.bodies.get(template).ok_or("Unknown creature body")?;
    Ok(CreatureBundle::born(CreatureBirth {
        defs,
        id,
        template,
        position,
        yaw,
        duration,
        seed,
        age: world.resource::<timeflow::WorldTime>().elapsed,
        profile,
    }))
}

pub(super) fn remove_creature(world: &mut World, id: u64) {
    if let Some(entity) = world.resource_mut::<Identities>().creatures.remove(&id) {
        world.despawn(entity);
    }
    world
        .resource_mut::<Registry>()
        .0
        .retain(|other| *other != id);
    world
        .resource_mut::<SpatialIndex>()
        .0
        .remove(BodyId::Creature(id));
}

pub(super) fn set_creature_order(world: &mut World, source_order: bool) -> Result<(), String> {
    let ids = world.resource::<Registry>().0.clone();
    for (order, id) in ids.into_iter().enumerate() {
        let entity = *world
            .resource::<Identities>()
            .creatures
            .get(&id)
            .ok_or("Resident creature identity is missing")?;
        let order = if source_order { order as u64 } else { id };
        let mut component = world
            .get_mut::<CreatureOrder>(entity)
            .ok_or("Resident creature order is missing")?;
        if component.0 != order {
            component.0 = order;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "residents_tests.rs"]
mod tests;
