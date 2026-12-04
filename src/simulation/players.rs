//! Canonical player components, borrowed readers, and trusted cold scene edits.
use super::{entities::*, *};
use crate::{authority::Actor, protocol::PlayerView};

#[cfg(test)]
pub enum Input {
    Residents,
    Scene(Vec<(Actor, bool)>),
}
#[cfg(test)]
impl Input {
    pub fn roster(mut self, connected: &BTreeSet<PlayerId>) -> Self {
        if let Self::Scene(rows) = &mut self {
            for (actor, active) in rows {
                *active = connected.contains(&actor.view.id);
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
    projection: &'w PlayerPresentation,
    life: &'w Life,
    values: &'w CharacterValues,
    pub id: PlayerId,
    pub name: &'w String,
    pub health: f32,
    pub food: f32,
    #[cfg(test)]
    pub air: f32,
    pub level: f32,
    #[cfg(test)]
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
    type Target = PlayerPresentation;
    fn deref(&self) -> &PlayerPresentation {
        self.projection
    }
}
impl View<'_> {
    pub fn owned(&self) -> PlayerView {
        self.assemble(true)
    }

    fn assemble(&self, include_inventory: bool) -> PlayerView {
        let (inventory, personal_crafting) = if include_inventory {
            (self.inventory.clone(), self.personal_crafting.clone())
        } else {
            (Default::default(), Default::default())
        };
        self.projection.clone().into_view(
            self.id,
            self.name.clone(),
            self.life,
            self.values,
            self.acknowledged,
            ViewEquipment {
                inventory,
                personal_crafting,
                clothes: self.clothes.clone(),
            },
        )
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
    pub fn network_view(&self, tick: u64, include_inventory: bool) -> PlayerView {
        let mut view = self.view.assemble(include_inventory);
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
pub(super) fn read(world: &World, id: PlayerId) -> Option<Read<'_>> {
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
            life,
            values,
            id,
            name: &identity.name,
            health: life.health,
            food: values.food,
            #[cfg(test)]
            air: life.air,
            level: values.level,
            #[cfg(test)]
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

fn write_record(world: &mut World, entity: Entity, actor: Actor) -> Result<(), String> {
    let pending = actor.body.is_none();
    let PlayerBundle {
        identity,
        body,
        life,
        values,
        equipment,
        conditions,
        metabolism,
        actions,
        controller,
        projection,
        ..
    } = PlayerBundle::from(actor);
    let mut entity = world
        .get_entity_mut(entity)
        .map_err(|_| "Edited player entity is missing")?;
    entity.insert((
        identity, body, life, values, equipment, conditions, metabolism, actions, controller,
        projection,
    ));
    if pending {
        entity.insert(BodyPending);
    } else {
        entity.remove::<BodyPending>();
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn restore(world: &mut World, actor: Actor, connected: bool) -> Result<(), String> {
    let id = actor.view.id;
    if let Some(&entity) = world.resource::<Identities>().players.get(&id) {
        write_record(world, entity, actor)?;
        let mut entity = world.entity_mut(entity);
        if connected {
            entity.insert(Simulated);
        } else {
            entity.remove::<Simulated>();
        }
    } else {
        spawn_player(world, actor, connected)?;
    }
    Ok(())
}

fn adjust_level(
    In((player, delta)): In<(PlayerId, f32)>,
    identities: Res<Identities>,
    catalog: Res<Catalog>,
    mut players: Query<(&mut CharacterValues, &mut Equipment)>,
) -> Result<(), String> {
    let entity = *identities.players.get(&player).ok_or("Unknown player")?;
    let (mut values, mut equipment) = players
        .get_mut(entity)
        .map_err(|_| "Player level components are missing")?;
    values.level = (values.level.floor() + delta).clamp(1., 100.);
    equipment.personal_crafting.refresh(&catalog, values.level);
    Ok(())
}

#[cfg(test)]
pub(super) struct Scope {
    owned: bool,
    cold: BTreeSet<PlayerId>,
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
    #[cfg(test)]
    pub fn player_frame(&self, id: PlayerId) -> Option<crate::creature_chase::Body> {
        brains::body_frame(&self.world, BodyId::Player(id))
    }
    pub fn player_count(&self) -> usize {
        self.world.resource::<Identities>().players.len()
    }
    pub fn saved_players(&self) -> BTreeMap<PlayerId, Actor> {
        self.players().map(|p| (p.view.id, p.saved())).collect()
    }
    #[cfg(test)]
    pub fn return_player(&mut self, actor: Actor, connected: bool) -> Result<(), String> {
        restore(&mut self.world, actor, connected)
    }
    pub(crate) fn spawn_new_player(&mut self, spawn: PlayerSpawn, seed: u32) -> Result<(), String> {
        let bundle = PlayerBundle::born(spawn, self.tick(), seed);
        spawn_player_bundle(&mut self.world, bundle, true, false)?;
        Ok(())
    }

    pub(crate) fn respawn_player(
        &mut self,
        id: PlayerId,
        position: [f32; 3],
        seed: u32,
        survival: bool,
    ) -> Result<(), String> {
        let entity = *self
            .world
            .resource::<Identities>()
            .players
            .get(&id)
            .ok_or("Unknown player")?;
        let previous = read(&self.world, id).ok_or("Player components are missing")?;
        let spawn = PlayerSpawn {
            id,
            name: previous.view.name.clone(),
            token: previous.token.clone(),
            position,
            inventory: if survival {
                Default::default()
            } else {
                crate::inventory::Inventory::creative()
            },
            clothing: crate::clothing::State::new(id as u32),
        };
        let mut fresh = PlayerBundle::born(spawn, self.tick(), seed);
        fresh.values.level = previous.view.level;
        fresh.values.lightning_strikes = previous.view.lightning_strikes;
        fresh.controller.acknowledged = previous.view.acknowledged;
        fresh.conditions.food_statistics = previous.food_statistics.clone();
        fresh.conditions.sleep_statistics = previous.sleep_statistics.clone();
        fresh.conditions.personal_spawn = previous.personal_spawn;
        let connected = self.connected().contains(&id);
        self.world
            .get_entity_mut(entity)
            .map_err(|_| "Player entity is missing")?
            .insert((fresh, BodyPending));
        self.set_player_connected(id, connected)?;
        Ok(())
    }

    pub(crate) fn adjust_player_level(
        &mut self,
        player: PlayerId,
        delta: f32,
    ) -> Result<(), String> {
        self.world
            .run_system_cached_with(adjust_level, (player, delta))
            .map_err(|error| format!("Player level update failed: {error}"))?
    }
    pub(crate) fn restore_transport_identity(
        &mut self,
        id: PlayerId,
        token: &str,
        acknowledged: u64,
    ) -> Result<(), String> {
        let entity = *self
            .world
            .resource::<Identities>()
            .players
            .get(&id)
            .ok_or("Unknown player")?;
        let tick = self.tick();
        let (mut identity, mut controller, mut actions) = self
            .world
            .query::<(&mut Identity, &mut Controller, &mut Actions)>()
            .get_mut(&mut self.world, entity)
            .map_err(|_| "Player transport components are missing")?;
        token.clone_into(&mut identity.token);
        controller.acknowledged = acknowledged;
        controller.input = crate::protocol::Input::default();
        controller.last_input = tick;
        actions.open_bench = None;
        actions.crossbow_drag = None;
        Ok(())
    }
    pub fn configure_player<T>(
        &mut self,
        id: PlayerId,
        edit: impl FnOnce(&mut Actor) -> T,
    ) -> Result<T, String> {
        self.configure_player_with_catalog(id, |actor, _| edit(actor))
    }
    pub fn configure_player_with_catalog<T>(
        &mut self,
        id: PlayerId,
        edit: impl FnOnce(&mut Actor, &Catalog) -> T,
    ) -> Result<T, String> {
        let entity = *self
            .world
            .resource::<Identities>()
            .players
            .get(&id)
            .ok_or("Unknown player edit")?;
        if self
            .world
            .get::<Identity>(entity)
            .map(|identity| identity.id)
            != Some(BodyId::Player(id))
        {
            return Err("Player edit identity is invalid".into());
        }
        // Cold course setup edits a copy. Keep the ECS entity and its live
        // components present until the edit has succeeded.
        let mut actor = read(&self.world, id)
            .ok_or("Player edit components are incomplete")?
            .saved();
        let result = edit(&mut actor, self.catalog());
        if actor.view.id != id {
            return Err("A player edit cannot change identity".into());
        }
        write_record(&mut self.world, entity, actor)?;
        Ok(result)
    }
    pub(crate) fn set_player_connected(
        &mut self,
        id: PlayerId,
        connected: bool,
    ) -> Result<bool, String> {
        let entity = self
            .world
            .resource::<Identities>()
            .players
            .get(&id)
            .copied();
        if connected && entity.is_none() {
            return Err("Unknown player".into());
        }
        let changed = {
            let mut roster = self.world.resource_mut::<ConnectedPlayers>();
            if connected {
                roster.0.insert(id)
            } else {
                roster.0.remove(&id)
            }
        };
        if let Some(entity) = entity {
            if connected {
                self.world.entity_mut(entity).insert(Simulated);
            } else {
                self.world.entity_mut(entity).remove::<Simulated>();
            }
        }
        Ok(changed)
    }

    #[cfg(test)]
    pub(crate) fn restore_connections(
        &mut self,
        connected: &BTreeSet<PlayerId>,
    ) -> Result<(), String> {
        if connected
            .iter()
            .any(|id| !self.world.resource::<Identities>().players.contains_key(id))
        {
            return Err("Unknown connected player".into());
        }
        let disconnected: Vec<_> = self.connected().difference(connected).copied().collect();
        for id in disconnected {
            self.set_player_connected(id, false)?;
        }
        for &id in connected {
            self.set_player_connected(id, true)?;
        }
        Ok(())
    }

    pub fn restore_players(&mut self, players: BTreeMap<PlayerId, Actor>) -> Result<(), String> {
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
        self.world
            .resource_mut::<ConnectedPlayers>()
            .0
            .retain(|id| players.contains_key(id));
        for (id, actor) in players {
            let connected = self.connected().contains(&id);
            spawn_player(&mut self.world, actor, connected)?;
        }
        Ok(())
    }
    #[cfg(test)]
    pub(super) fn enter_creatures_with_players(
        &mut self,
        cohort: Scope,
        creatures: residents::CreatureInput,
        source_order: bool,
    ) -> Result<(Scope, residents::Scope), String> {
        match self.enter_creatures(creatures, source_order) {
            Ok(residents) => Ok((cohort, residents)),
            Err(error) => {
                self.finish_players(cohort, true)?;
                Err(error)
            }
        }
    }
    #[cfg(test)]
    pub(super) fn enter_players(&mut self, input: Input) -> Result<Scope, String> {
        let Input::Scene(actors) = input else {
            return Ok(Scope {
                owned: false,
                cold: BTreeSet::new(),
            });
        };
        if !self.world.resource::<Identities>().players.is_empty() {
            return Err("Isolated player scene requires an empty roster".into());
        }
        let mut ids = BTreeSet::new();
        if actors.iter().any(|(actor, _)| !ids.insert(actor.view.id)) {
            return Err("Isolated player scene contains a duplicate identity".into());
        }
        let mut cold = BTreeSet::new();
        for (actor, active) in actors {
            if actor.body.is_none() {
                cold.insert(actor.view.id);
            }
            spawn_player(&mut self.world, actor, active)?;
        }
        Ok(Scope { owned: true, cold })
    }
    #[cfg(test)]
    pub(super) fn finish_players(
        &mut self,
        scope: Scope,
        preserve_cold: bool,
    ) -> Result<BTreeMap<PlayerId, Actor>, String> {
        if !scope.owned {
            return Ok(BTreeMap::new());
        }
        if preserve_cold {
            for id in &scope.cold {
                if let Some(&entity) = self.world.resource::<Identities>().players.get(id) {
                    self.world.entity_mut(entity).insert(BodyPending);
                }
            }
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
