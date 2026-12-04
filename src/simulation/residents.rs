//! Resident creature components and explicit cold-scene boundaries.
//! Runtime readers borrow components; only persistence builds owned legacy records.
use super::{entities::*, *};
use crate::{authority::Creature, locomotion::Body, protocol::CreatureView};

#[derive(Resource, Default)]
pub(super) struct Registry(pub Vec<u64>);

pub enum CreatureInput {
    Residents,
    /// An isolated import/export scene used by component replay harnesses.
    #[cfg(test)]
    Scene(Vec<Creature>),
}
#[cfg(test)]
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
    pub pose: &'w Option<crate::creature_model::View>,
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
    #[cfg(test)]
    pub entity: Entity,
    pub view: ViewRead<'w>,
    pub body: BodyRead<'w>,
    pub constant_spawn: bool,
    pub home: [f32; 2],
    pub udder: &'w Option<crate::milking::State>,
    pub navigation: &'w Option<crate::creature_navigation::State>,
    pub model_state: &'w Option<crate::creature_model::State>,
    pub loot: &'w Option<crate::loot::State>,
    pub life: &'w Option<crate::health::State>,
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
    let identity = world.get::<CreatureIdentity>(entity)?;
    let physical = world.get::<PhysicalBody>(entity)?;
    let life = world.get::<Life>(entity)?;
    let behavior = world.get::<CreatureBehavior>(entity)?;
    let model = world.get::<CreatureModel>(entity)?;
    let facing = world.get::<CreatureFacing>(entity)?;
    let view = &world.get::<CreatureProjection>(entity)?.0;
    Some(CreatureRead {
        #[cfg(test)]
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
        body: BodyRead(
            world
                .get::<BodyPending>(entity)
                .is_none()
                .then_some(&physical.body),
        ),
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
    mut creatures: Query<(&CreatureIdentity, &mut CreatureBehavior)>,
) -> Option<bool> {
    let entity = *identities.creatures.get(&id)?;
    let (creature, mut behavior) = creatures.get_mut(entity).ok()?;
    let udder = crate::milking::profile(&creature.model)?.udder.as_ref()?;
    let mut state = behavior
        .udder
        .clone()
        .unwrap_or(crate::milking::State { last: udder.last });
    let success = state.milk(udder, clock.elapsed);
    if success {
        behavior.udder = Some(state);
    }
    Some(success)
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
    pub fn milk_creature(&mut self, id: u64) -> Result<Option<bool>, String> {
        self.world
            .run_system_cached_with(milk, id)
            .map_err(|error| format!("Milking system failed: {error}"))
    }
    pub fn creature_frame(&self, id: u64) -> Option<crate::creature_chase::Body> {
        brains::body_frame(&self.world, BodyId::Creature(id))
    }
    /// Cold course/import edits borrow the actual components and retain their entity.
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
        let pending = self.world.get::<BodyPending>(entity).is_some();
        let mut bundle = self
            .world
            .entity_mut(entity)
            .take::<CreatureBundle>()
            .ok_or("Creature edit components are incomplete")?;
        let order = bundle.order.0;
        let result = std::mem::take(&mut bundle.result);
        let (mut creature, control) = bundle.into_legacy()?;
        if pending {
            creature.body = None;
        }
        edit(&mut creature);
        let changed_identity = creature.view.id != id;
        creature.view.id = id;
        let pending = creature.body.is_none();
        let mut bundle = CreatureBundle::from(creature);
        bundle.order.0 = order;
        bundle.control = control;
        bundle.result = result;
        let mut entity = self.world.entity_mut(entity);
        entity.insert(bundle);
        if pending {
            entity.insert(BodyPending);
        } else {
            entity.remove::<BodyPending>();
        }
        if changed_identity {
            return Err("A creature edit cannot change its stable identity".into());
        }
        Ok(())
    }
    pub fn sort_creatures(&mut self) {
        self.world.resource_mut::<Registry>().0.sort_unstable();
    }
    pub fn creature_body_mut(
        &mut self,
        id: u64,
    ) -> Option<bevy::ecs::change_detection::Mut<'_, Body>> {
        let entity = *self.world.resource::<Identities>().creatures.get(&id)?;
        self.world.entity_mut(entity).remove::<BodyPending>();
        Some(
            self.world
                .get_mut::<PhysicalBody>(entity)?
                .map_unchanged(|body| &mut body.body),
        )
    }
    pub fn creature_count(&self) -> usize {
        self.world.resource::<Registry>().0.len()
    }
    pub fn add_creature(&mut self, creature: Creature) -> Result<Entity, String> {
        spawn_creature(&mut self.world, creature)
    }
    pub fn remove_creature(&mut self, id: u64) {
        if let Some(entity) = self
            .world
            .resource_mut::<Identities>()
            .creatures
            .remove(&id)
        {
            self.world.despawn(entity);
        }
        self.world
            .resource_mut::<Registry>()
            .0
            .retain(|other| *other != id);
        self.body_space_mut().remove(BodyId::Creature(id));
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
    pub(super) fn enter_creatures(
        &mut self,
        input: CreatureInput,
        source_order: bool,
    ) -> Result<Scope, String> {
        let owned = match input {
            CreatureInput::Residents => false,
            #[cfg(test)]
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
        for (order, id) in ids.into_iter().enumerate() {
            let entity = *self
                .world
                .resource::<Identities>()
                .creatures
                .get(&id)
                .ok_or("Resident creature identity is missing")?;
            if self.world.get::<BodyPending>(entity).is_some() {
                cold.insert(id);
            }
            self.world
                .entity_mut(entity)
                .insert(CreatureOrder(if source_order { order as u64 } else { id }));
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

#[cfg(test)]
#[path = "residents_tests.rs"]
mod tests;
