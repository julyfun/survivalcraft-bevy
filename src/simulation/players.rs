//! Canonical player components, borrowed readers, and trusted cold scene edits.
use super::{entities::*, *};
use crate::{authority::Actor, protocol::PlayerView};

#[derive(Resource, Default)]
pub(super) struct Loans(BTreeMap<PlayerId, PlayerLoan>);

pub enum Input {
    Residents(Vec<(PlayerId, bool)>),
    #[cfg(test)]
    Scene(Vec<(Actor, bool)>),
}
impl Input {
    pub fn active(ids: impl IntoIterator<Item = PlayerId>) -> Self {
        Self::Residents(ids.into_iter().map(|id| (id, true)).collect())
    }
    pub fn roster(mut self, connected: &BTreeSet<PlayerId>) -> Self {
        match &mut self {
            Self::Residents(rows) => {
                for (id, active) in rows {
                    *active = connected.contains(id);
                }
            }
            #[cfg(test)]
            Self::Scene(rows) => {
                for (actor, active) in rows {
                    *active = connected.contains(&actor.view.id);
                }
            }
        }
        self
    }
}
#[cfg(test)]
impl From<BTreeMap<PlayerId, Actor>> for Input {
    fn from(value: BTreeMap<PlayerId, Actor>) -> Self {
        Self::Scene(value.into_values().map(|actor| (actor, true)).collect())
    }
}
#[cfg(test)]
impl From<Vec<controls::Participant>> for Input {
    fn from(value: Vec<controls::Participant>) -> Self {
        Self::Scene(value.into_iter().map(|p| (p.actor, p.connected)).collect())
    }
}

#[derive(Debug)]
pub struct View<'w> {
    projection: &'w PlayerView,
    pub id: PlayerId,
    pub name: &'w String,
    pub health: f32,
    pub food: f32,
    pub air: f32,
    pub level: f32,
    pub selected: u8,
    pub flying: bool,
    pub yaw: f32,
    pub pitch: f32,
    pub acknowledged: u64,
    pub lightning_strikes: u64,
    pub inventory: &'w crate::inventory::Inventory,
    pub personal_crafting: &'w crate::crafting_table::Table,
    pub clothes: &'w crate::clothing::View,
}
impl std::ops::Deref for View<'_> {
    type Target = PlayerView;
    fn deref(&self) -> &PlayerView {
        self.projection
    }
}
impl View<'_> {
    pub fn owned(&self) -> PlayerView {
        let mut view = self.projection.clone();
        view.id = self.id;
        view.name = self.name.clone();
        view.health = self.health;
        view.food = self.food;
        view.air = self.air;
        view.level = self.level;
        view.selected = self.selected;
        view.flying = self.flying;
        view.yaw = self.yaw;
        view.pitch = self.pitch;
        view.acknowledged = self.acknowledged;
        view.lightning_strikes = self.lightning_strikes;
        view.inventory = self.inventory.clone();
        view.personal_crafting = self.personal_crafting.clone();
        view.clothes = self.clothes.clone();
        view
    }
}
impl serde::Serialize for View<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.owned().serialize(serializer)
    }
}
pub struct Read<'w> {
    #[cfg(test)]
    pub entity: Entity,
    pub view: View<'w>,
    pub token: &'w String,
    pub body: residents::BodyRead<'w>,
    pub grounded: bool,
    pub weapon: &'w crate::weapon_aim::Session,
    pub ranged: &'w Option<crate::weapon_aim::Statistics>,
    pub inspecting_stats: bool,
    pub sleep: &'w Option<crate::sleep::State>,
    pub fatigue: &'w Option<crate::sleep::Fatigue>,
    pub sleep_statistics: &'w crate::sleep::Statistics,
    pub personal_spawn: Option<[f32; 3]>,
    pub sleep_overlay: &'w crate::sleep::Overlay,
    pub inactive_inventory: &'w Option<crate::inventory_modes::Inactive>,
    pub combat: &'w Option<crate::combat::Miner>,
    pub life: &'w Option<crate::health::State>,
    pub input: &'w crate::protocol::Input,
    pub last_input: u64,
    pub miner: &'w crate::miner::State,
    pub step_distance: f32,
    pub footsteps: &'w crate::footsteps::Phase,
    pub open_bench: Option<[i32; 3]>,
    pub crossbow_drag: Option<usize>,
    pub clothing: &'w Option<crate::clothing::State>,
    pub clothing_motion: bool,
    pub vitals: &'w crate::vitals::State,
    pub vital_sounds: &'w Option<(f64, crate::noise::Random)>,
    pub metabolism: &'w Option<crate::metabolism::State>,
    pub sickness: &'w Option<crate::sickness::State>,
    pub food_statistics: &'w crate::sickness::Statistics,
    conditions: &'w Conditions,
    equipment: &'w Equipment,
    values: &'w CharacterValues,
    metabolism_component: &'w Metabolism,
}
impl Read<'_> {
    pub fn saved(&self) -> Actor {
        Actor {
            view: self.view.owned(),
            token: self.token.clone(),
            body: self.body.as_ref().cloned(),
            grounded: self.grounded,
            weapon: self.weapon.clone(),
            ranged: self.ranged.clone(),
            inspecting_stats: self.inspecting_stats,
            sleep: self.sleep.clone(),
            fatigue: self.fatigue.clone(),
            sleep_statistics: self.sleep_statistics.clone(),
            personal_spawn: self.personal_spawn,
            sleep_overlay: self.sleep_overlay.clone(),
            inactive_inventory: self.inactive_inventory.clone(),
            combat: self.combat.clone(),
            life: self.life.clone(),
            input: self.input.clone(),
            last_input: self.last_input,
            miner: self.miner.clone(),
            step_distance: self.step_distance,
            footsteps: self.footsteps.clone(),
            open_bench: self.open_bench,
            crossbow_drag: self.crossbow_drag,
            clothing: self.clothing.clone(),
            clothing_motion: self.clothing_motion,
            vitals: self.vitals.clone(),
            vital_sounds: self.vital_sounds.clone(),
            metabolism: self.metabolism.clone(),
            sickness: self.sickness.clone(),
            food_statistics: self.food_statistics.clone(),
        }
    }
    pub fn network_view(&self, tick: u64) -> PlayerView {
        let mut view = self.view.owned();
        view.aim = self.weapon.view.clone();
        view.ranged = self.ranged.clone();
        view.sickness = self.sickness.as_ref().map(crate::sickness::State::view);
        view.life = self.life.as_ref().map(|state| {
            let mut life = state.view(tick);
            let (min, max) = self
                .body
                .as_ref()
                .map(crate::locomotion::Body::bounds)
                .unwrap_or_else(|| {
                    crate::locomotion::Body::from_eye(Vec3::from_array(view.position)).bounds()
                });
            life.center = ((min + max) / 2.).to_array();
            life
        });
        view
    }
    pub fn bounds(&self, inset: f32) -> (Vec3, Vec3) {
        let feet = self.body.as_ref().map_or_else(
            || Vec3::from_array(self.view.position) - Vec3::Y * crate::locomotion::EYE,
            |b| Vec3::from_array(b.position),
        );
        let height = self
            .body
            .as_ref()
            .map_or(crate::locomotion::HEIGHT, crate::locomotion::Body::height);
        let bounds = placement::player_bounds(feet, height, inset);
        (bounds.min, bounds.max)
    }
    pub fn sleep_blocked(&self) -> bool {
        self.conditions.sleep_blocked()
    }
    pub fn level_factors(&self, mode: u8) -> crate::level::Factors {
        self.conditions
            .level_factors(self.values, self.equipment, self.metabolism_component, mode)
    }
}
#[cfg(test)]
impl serde::Serialize for Read<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.saved().serialize(serializer)
    }
}
fn read(world: &World, id: PlayerId) -> Option<Read<'_>> {
    let entity = *world.resource::<Identities>().players.get(&id)?;
    let identity = world.get::<Identity>(entity)?;
    let physical = world.get::<PhysicalBody>(entity)?;
    let life = world.get::<Life>(entity)?;
    let values = world.get::<CharacterValues>(entity)?;
    let equipment = world.get::<Equipment>(entity)?;
    let conditions = world.get::<Conditions>(entity)?;
    let metabolism = world.get::<Metabolism>(entity)?;
    let actions = world.get::<Actions>(entity)?;
    let controller = world.get::<Controller>(entity)?;
    let projection = &world.get::<PlayerProjection>(entity)?.0;
    Some(Read {
        #[cfg(test)]
        entity,
        view: View {
            projection,
            id,
            name: &identity.name,
            health: life.health,
            food: values.food,
            air: life.air,
            level: values.level,
            selected: values.selected,
            flying: values.flying,
            yaw: values.yaw,
            pitch: values.pitch,
            acknowledged: controller.acknowledged,
            lightning_strikes: values.lightning_strikes,
            inventory: &equipment.inventory,
            personal_crafting: &equipment.personal_crafting,
            clothes: &equipment.clothes,
        },
        token: &identity.token,
        body: residents::BodyRead(
            world
                .get::<BodyPending>(entity)
                .is_none()
                .then_some(&physical.body),
        ),
        grounded: physical.grounded,
        weapon: &actions.weapon,
        ranged: &actions.ranged,
        inspecting_stats: actions.inspecting_stats,
        sleep: &conditions.sleep,
        fatigue: &conditions.fatigue,
        sleep_statistics: &conditions.sleep_statistics,
        personal_spawn: conditions.personal_spawn,
        sleep_overlay: &conditions.sleep_overlay,
        inactive_inventory: &equipment.inactive_inventory,
        combat: &actions.combat,
        life: &life.state,
        input: &controller.input,
        last_input: controller.last_input,
        miner: &actions.miner,
        step_distance: actions.step_distance,
        footsteps: &actions.footsteps,
        open_bench: actions.open_bench,
        crossbow_drag: actions.crossbow_drag,
        clothing: &equipment.clothing,
        clothing_motion: equipment.clothing_motion,
        vitals: &conditions.vitals,
        vital_sounds: &conditions.vital_sounds,
        metabolism: &metabolism.0,
        sickness: &conditions.sickness,
        food_statistics: &conditions.food_statistics,
        conditions,
        equipment,
        values,
        metabolism_component: metabolism,
    })
}

pub(super) fn detach(world: &mut World, id: PlayerId) -> Result<Option<Actor>, String> {
    if !world.resource::<Identities>().players.contains_key(&id) {
        return Ok(None);
    }
    if world.resource::<Loans>().0.contains_key(&id) {
        return Err("Player already has a native loan".into());
    }
    let (actor, loan) = lend_player(world, id)?;
    world.resource_mut::<Loans>().0.insert(id, loan);
    Ok(Some(actor))
}
pub(super) fn restore(world: &mut World, actor: Actor, connected: bool) -> Result<(), String> {
    let id = actor.view.id;
    if let Some(loan) = world.resource_mut::<Loans>().0.remove(&id) {
        return loan.restore(world, actor);
    }
    if let Some(&entity) = world.resource::<Identities>().players.get(&id) {
        let pending = actor.body.is_none();
        let mut entity = world.entity_mut(entity);
        entity.insert(PlayerBundle::from(actor));
        if pending {
            entity.insert(BodyPending);
        } else {
            entity.remove::<BodyPending>();
        }
        if connected {
            entity.insert(Simulated);
        } else {
            entity.remove::<Simulated>();
        }
        return Ok(());
    }
    spawn_player(world, actor, connected)?;
    Ok(())
}

pub(super) struct Scope {
    owned: bool,
    cold: BTreeSet<PlayerId>,
    original: Vec<(Entity, bool)>,
    hidden: Vec<(PlayerId, Entity, bool)>,
}
impl AuthorityWorld {
    pub fn player(&self, id: PlayerId) -> Option<Read<'_>> {
        read(&self.world, id)
    }
    pub fn players(&self) -> impl DoubleEndedIterator<Item = Read<'_>> {
        self.world
            .resource::<Identities>()
            .players
            .keys()
            .filter_map(|&id| read(&self.world, id))
    }
    pub fn player_ids(&self) -> impl DoubleEndedIterator<Item = PlayerId> + '_ {
        self.world.resource::<Identities>().players.keys().copied()
    }
    pub fn player_frame(&self, id: PlayerId) -> Option<crate::creature_chase::Body> {
        brains::body_frame(&self.world, BodyId::Player(id))
    }
    pub fn player_actions_mut(&mut self, id: PlayerId) -> Option<Mut<'_, Actions>> {
        let entity = *self.world.resource::<Identities>().players.get(&id)?;
        self.world.get_mut::<Actions>(entity)
    }
    pub fn player_body_mut(
        &mut self,
        id: PlayerId,
    ) -> Option<bevy::ecs::change_detection::Mut<'_, crate::locomotion::Body>> {
        let entity = *self.world.resource::<Identities>().players.get(&id)?;
        self.world.entity_mut(entity).remove::<BodyPending>();
        Some(
            self.world
                .get_mut::<PhysicalBody>(entity)?
                .map_unchanged(|body| &mut body.body),
        )
    }
    pub fn player_count(&self) -> usize {
        self.world.resource::<Identities>().players.len()
    }
    pub fn has_player_loans(&self) -> bool {
        !self.world.resource::<Loans>().0.is_empty()
    }
    pub fn saved_players(&self) -> BTreeMap<PlayerId, Actor> {
        self.players().map(|p| (p.view.id, p.saved())).collect()
    }
    #[cfg(test)]
    pub fn detach_player(&mut self, id: PlayerId) -> Result<Option<Actor>, String> {
        detach(&mut self.world, id)
    }
    pub fn return_player(&mut self, actor: Actor, connected: bool) -> Result<(), String> {
        restore(&mut self.world, actor, connected)
    }
    pub fn configure_player<T>(
        &mut self,
        id: PlayerId,
        edit: impl FnOnce(&mut Actor) -> T,
    ) -> Result<T, String> {
        let mut actor = detach(&mut self.world, id)?.ok_or("Unknown player edit")?;
        let result = edit(&mut actor);
        if actor.view.id != id {
            actor.view.id = id;
            restore(&mut self.world, actor, false)?;
            return Err("A player edit cannot change identity".into());
        }
        restore(&mut self.world, actor, false)?;
        Ok(result)
    }
    pub fn restore_players(&mut self, players: BTreeMap<PlayerId, Actor>) -> Result<(), String> {
        if self.has_player_loans() {
            return Err("Cannot restore players during a native callback".into());
        }
        if players.iter().any(|(id, p)| *id != p.view.id) {
            return Err("Restored player identity mismatch".into());
        }
        let entities: Vec<_> = self
            .world
            .resource::<Identities>()
            .players
            .values()
            .copied()
            .collect();
        for entity in entities {
            self.world.despawn(entity);
        }
        self.world.resource_mut::<Identities>().players.clear();
        self.world.resource_mut::<Loans>().0.clear();
        for actor in players.into_values() {
            spawn_player(&mut self.world, actor, false)?;
        }
        Ok(())
    }
    pub(super) fn enter_creatures_with_players(
        &mut self,
        cohort: Scope,
        creatures: residents::CreatureInput,
        source_order: bool,
    ) -> Result<(Scope, residents::Scope), String> {
        match self.enter_creatures(creatures, source_order) {
            Ok(residents) => Ok((cohort, residents)),
            Err(error) => {
                self.finish_players(cohort, true, false)?;
                Err(error)
            }
        }
    }
    pub(super) fn enter_players(&mut self, input: Input) -> Result<Scope, String> {
        let (owned, rows) = match input {
            Input::Residents(rows) => (false, rows),
            #[cfg(test)]
            Input::Scene(actors) => {
                if !self.world.resource::<Identities>().players.is_empty()
                    || !self.world.resource::<Loans>().0.is_empty()
                {
                    return Err("Isolated player scene requires an empty roster".into());
                }
                let mut rows = Vec::new();
                for (actor, active) in actors {
                    let id = actor.view.id;
                    spawn_player(&mut self.world, actor, active)?;
                    rows.push((id, active));
                }
                (true, rows)
            }
        };
        let selected: BTreeMap<_, _> = rows.into_iter().collect();
        let visible: Vec<_> = self
            .world
            .resource::<Identities>()
            .players
            .iter()
            .map(|(&id, &entity)| (id, entity))
            .collect();
        let mut scope = Scope {
            owned,
            cold: BTreeSet::new(),
            original: Vec::new(),
            hidden: Vec::new(),
        };
        for (id, entity) in visible {
            let active = self.world.get::<Simulated>(entity).is_some();
            if let Some(&phase_active) = selected.get(&id) {
                scope.original.push((entity, active));
                if self.world.get::<BodyPending>(entity).is_some() {
                    scope.cold.insert(id);
                }
                if phase_active {
                    self.world.entity_mut(entity).insert(Simulated);
                } else {
                    self.world.entity_mut(entity).remove::<Simulated>();
                }
            } else {
                scope.hidden.push((id, entity, active));
                self.world.entity_mut(entity).remove::<Simulated>();
                self.world.resource_mut::<Identities>().players.remove(&id);
            }
        }
        Ok(scope)
    }
    pub(super) fn finish_players(
        &mut self,
        scope: Scope,
        preserve_cold: bool,
        connection_changes: bool,
    ) -> Result<BTreeMap<PlayerId, Actor>, String> {
        if preserve_cold {
            for id in &scope.cold {
                if let Some(&entity) = self.world.resource::<Identities>().players.get(id) {
                    self.world.entity_mut(entity).insert(BodyPending);
                }
            }
        }
        if !connection_changes {
            for (entity, active) in scope.original {
                if let Ok(mut entity) = self.world.get_entity_mut(entity) {
                    if active {
                        entity.insert(Simulated);
                    } else {
                        entity.remove::<Simulated>();
                    }
                }
            }
        }
        for (id, entity, active) in scope.hidden {
            if self.world.get_entity(entity).is_ok() {
                self.world
                    .resource_mut::<Identities>()
                    .players
                    .insert(id, entity);
                if active {
                    self.world.entity_mut(entity).insert(Simulated);
                } else {
                    self.world.entity_mut(entity).remove::<Simulated>();
                }
            }
        }
        if !scope.owned {
            return Ok(BTreeMap::new());
        }
        let ids: Vec<_> = self
            .world
            .resource::<Identities>()
            .players
            .keys()
            .copied()
            .collect();
        let mut actors = BTreeMap::new();
        for id in ids {
            let pending = self.player(id).is_some_and(|p| p.body.is_none());
            let (mut actor, _) = take_player(&mut self.world, id)?;
            if pending {
                actor.body = None;
            }
            actors.insert(id, actor);
        }
        Ok(actors)
    }
}

#[cfg(test)]
#[path = "players_tests.rs"]
mod tests;
