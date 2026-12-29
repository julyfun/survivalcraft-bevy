//! Canonical player components, borrowed readers, and trusted cold scene edits.
use super::{entities::*, *};
use crate::authority::Actor;
use sc_world::protocol::{PlayerView, ServerMessage};

/// Only human characters can own accounts. Villagers share the same body map.
pub(crate) const HUMAN_IDS: std::ops::RangeTo<PlayerId> = ..villagers::FIRST_ID;

pub enum Input {
    Residents,
    Scene(Vec<(Actor, bool)>),
}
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
impl From<BTreeMap<PlayerId, Actor>> for Input {
    fn from(value: BTreeMap<PlayerId, Actor>) -> Self {
        Self::Scene(value.into_values().map(|actor| (actor, true)).collect())
    }
}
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
    pub female: bool,
    pub skin: &'w str,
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
    pub inventory: &'w sc_world::inventory::Inventory,
    pub personal_crafting: &'w sc_world::crafting_table::Table,
    pub clothes: &'w sc_world::clothing::View,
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
    pub entity: Entity,
    pub view: View<'w>,
    pub token: &'w String,
    pub body: residents::BodyRead<'w>,
    pub grounded: bool,
    pub weapon: &'w sc_world::weapon_aim::Session,
    pub ranged: &'w Option<sc_world::weapon_aim::Statistics>,
    pub inspecting_stats: bool,
    pub sleep: &'w Option<sc_world::sleep::State>,
    pub fatigue: &'w Option<sc_world::sleep::Fatigue>,
    pub sleep_statistics: &'w sc_world::sleep::Statistics,
    pub personal_spawn: Option<[f32; 3]>,
    pub sleep_overlay: &'w sc_world::sleep::Overlay,
    pub inactive_inventory: &'w Option<sc_world::inventory_modes::Inactive>,
    pub combat: &'w Option<sc_world::combat::Miner>,
    slash: Option<sc_world::slash::View>,
    pub life: &'w Option<sc_world::health::State>,
    pub input: &'w sc_world::protocol::Input,
    pub last_input: u64,
    pub simulated_frame: u64,
    pub consumed_input_frame: u64,
    pub miner: &'w sc_world::miner::State,
    pub footsteps: &'w sc_world::footsteps::Phase,
    pub open_bench: Option<[i32; 3]>,
    pub crossbow_drag: Option<usize>,
    pub clothing: &'w Option<sc_world::clothing::State>,
    pub clothing_motion: bool,
    pub vitals: &'w sc_world::vitals::State,
    pub vital_sounds: &'w Option<(f64, sc_core::noise::Random)>,
    pub metabolism: &'w Option<sc_world::metabolism::State>,
    pub sickness: &'w Option<sc_world::sickness::State>,
    pub food_statistics: &'w sc_world::sickness::Statistics,
    conditions: &'w Conditions,
    equipment: &'w Equipment,
    values: &'w CharacterValues,
    metabolism_component: &'w Metabolism,
}
impl Read<'_> {
    pub(crate) fn summary(&self, online: bool) -> sc_world::server_management::CharacterSummary {
        sc_world::server_management::CharacterSummary {
            id: self.view.id,
            name: self.view.name.clone(),
            female: self.view.female,
            skin: sc_world::player_profile::normalize_skin(self.view.skin, self.view.female).into(),
            level: self.view.level,
            respawns: self.values.statistics.respawns,
            online,
        }
    }

    pub(crate) fn pause_statistics(
        &self,
        request: u64,
        offset: usize,
        world: impl FnOnce() -> sc_world::player_statistics::World,
    ) -> ServerMessage {
        use sc_world::player_statistics::{DEATHS_PER_PAGE, Summary};
        let summary = (offset == 0).then(|| {
            let mut lifetime = self.values.statistics.clone();
            lifetime.highest_level = lifetime.highest_level.max(self.view.level);
            Box::new(Summary {
                lifetime,
                melee_attacks: self.combat.as_ref().map_or(0, |combat| combat.attempts),
                melee_hits: self.combat.as_ref().map_or(0, |combat| combat.hits),
                ranged: self.ranged.clone().unwrap_or_default(),
                sleep: self.sleep_statistics.clone(),
                food: self.food_statistics.clone(),
                health_lost: self.life.as_ref().map_or(0., |life| life.total_lost),
                lightning_strikes: self.values.lightning_strikes,
                position: self.body.as_ref().map(|body| body.position),
                world: world(),
            })
        });
        let end = offset
            .saturating_add(DEATHS_PER_PAGE)
            .min(self.values.deaths.len());
        ServerMessage::PauseStatistics {
            request,
            offset,
            summary,
            deaths: self
                .values
                .deaths
                .get(offset..end)
                .unwrap_or_default()
                .to_vec(),
            more: end < self.values.deaths.len(),
        }
    }

    pub fn saved(&self) -> Actor {
        let mut view = self.view.owned();
        view.vitals = self.vitals.into();
        Actor {
            mount: Actor::take_mount(&mut view),
            statistics: self.values.statistics.clone(),
            deaths: self.values.deaths.clone(),
            view,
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
        view.slash = self.slash;
        view.aim = self.weapon.view.clone();
        view.scope = self.weapon.scope;
        view.ranged = self.ranged.clone();
        view.sickness = self.sickness.as_ref().map(sc_world::sickness::State::view);
        view.life = self.life.as_ref().map(|state| {
            let mut life = state.view(tick);
            let (min, max) = self
                .body
                .as_ref()
                .map(sc_world::locomotion::Body::bounds)
                .unwrap_or_else(|| {
                    sc_world::locomotion::Body::from_eye(Vec3::from_array(view.position)).bounds()
                });
            life.center = ((min + max) / 2.).to_array();
            life
        });
        view
    }
    pub fn remote_view(&self, tick: u64) -> sc_world::protocol::RemotePlayerView {
        let mut remote = sc_world::protocol::RemotePlayerView::from(&self.network_view(tick, false));
        remote.held = self
            .view
            .inventory
            .slots
            .get(usize::from(self.view.selected))
            .filter(|s| s.count > 0)
            .map_or(0, |s| s.value);
        remote
    }
    pub fn bounds(&self, inset: f32) -> (Vec3, Vec3) {
        let feet = self.body.as_ref().map_or_else(
            || Vec3::from_array(self.view.position) - Vec3::Y * sc_world::locomotion::EYE,
            |b| Vec3::from_array(b.position),
        );
        let height = self
            .body
            .as_ref()
            .map_or(sc_world::locomotion::HEIGHT, sc_world::locomotion::Body::height);
        let bounds = placement::player_bounds(feet, height, inset);
        (bounds.min, bounds.max)
    }
    pub fn sleep_blocked(&self) -> bool {
        self.conditions.sleep_blocked()
    }
    pub fn level_factors(&self, mode: u8) -> sc_world::level::Factors {
        self.conditions
            .level_factors(self.values, self.equipment, self.metabolism_component, mode)
    }
}
impl serde::Serialize for Read<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.saved().serialize(serializer)
    }
}
pub(crate) fn active(world: &World) -> impl Iterator<Item = (PlayerId, Entity)> + '_ {
    world.resource::<Identities>().players.iter().filter_map(|(&id, &entity)| {
        world.get::<Simulated>(entity).map(|_| (id, entity))
    })
}

pub(super) fn read(world: &World, id: PlayerId) -> Option<Read<'_>> {
    let entity = *world.resource::<Identities>().players.get(&id)?;
    let mut player = read_entity(world, entity)?;
    if world.get::<BodyPending>(entity).is_some() {
        player.body.0 = None;
    }
    Some(player)
}

pub(super) fn read_entity(world: &World, entity: Entity) -> Option<Read<'_>> {
    let identity = world.get::<Identity>(entity)?;
    let BodyId::Player(id) = identity.id else {
        return None;
    };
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
        entity,
        view: View {
            projection,
            life,
            values,
            id,
            name: &identity.name,
            female: values.female,
            skin: &values.skin,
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
        body: residents::BodyRead(Some(&physical.body)),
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
        slash: actions.slash.as_ref().map(|s| s.view),
        life: &life.state,
        input: &controller.input,
        last_input: controller.last_input,
        simulated_frame: controller.simulated_frame,
        consumed_input_frame: controller.consumed_input_frame,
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

pub(super) fn statistics_mut(
    world: &mut World,
    id: PlayerId,
) -> Result<Mut<'_, sc_world::player_statistics::Lifetime>, String> {
    let entity = *world
        .resource::<Identities>()
        .players
        .get(&id)
        .ok_or("Unknown player")?;
    world
        .get_mut::<CharacterValues>(entity)
        .map(|values| values.map_unchanged(|values| &mut values.statistics))
        .ok_or_else(|| "Player character values are missing".into())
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

pub(super) struct Scope {
    owned: bool,
    cold: BTreeSet<PlayerId>,
}
impl AuthorityWorld {
    pub fn player(&self, id: PlayerId) -> Option<Read<'_>> {
        read(&self.world, id)
    }
    pub fn players(&self) -> impl DoubleEndedIterator<Item = Read<'_>> {
        self.player_ids().filter_map(|id| self.player(id))
    }
    pub(super) fn all_characters(&self) -> impl DoubleEndedIterator<Item = Read<'_>> {
        self.world
            .resource::<Identities>()
            .players
            .keys()
            .filter_map(|&id| read(&self.world, id))
    }
    pub fn player_ids(&self) -> impl DoubleEndedIterator<Item = PlayerId> + '_ {
        self.world.resource::<Identities>().players.range(HUMAN_IDS).map(|(&id, _)| id)
    }
    pub fn player_frame(&self, id: PlayerId) -> Option<sc_world::creatures::chase::Body> {
        brains::body_frame(&self.world, BodyId::Player(id))
    }
    pub fn player_count(&self) -> usize {
        self.player_ids().count()
    }
    pub fn saved_players(&self) -> BTreeMap<PlayerId, Actor> {
        self.all_characters().map(|p| (p.view.id, p.saved())).collect()
    }
    pub fn return_player(&mut self, actor: Actor, connected: bool) -> Result<(), String> {
        restore(&mut self.world, actor, connected)
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn restore_removed_player(&mut self, actor: Actor) -> Result<(), String> {
        spawn_player(&mut self.world, actor, false).map(|_| ())
    }
    pub fn spawn_new_player(&mut self, spawn: PlayerSpawn, seed: u32) -> Result<(), String> {
        let mut bundle = PlayerBundle::born(spawn, self.tick(), seed);
        bundle.values.statistics.spawn(self.time().elapsed, false);
        spawn_player_bundle(&mut self.world, bundle, true, false)?;
        Ok(())
    }

    pub fn respawn_player(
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
            female: previous.view.female,
            skin: previous.view.skin.to_string(),
            token: previous.token.clone(),
            position,
            inventory: if survival {
                Default::default()
            } else {
                sc_world::inventory::Inventory::creative()
            },
            clothing: sc_world::clothing::State::new(id as u32),
        };
        let mut fresh = PlayerBundle::born(spawn, self.tick(), seed);
        fresh.values.statistics = previous.values.statistics.clone();
        fresh.values.statistics.spawn(self.time().elapsed, true);
        fresh.values.deaths = previous.values.deaths.clone();
        if let Some(combat) = previous.combat {
            let mut miner = melee::player_miner(seed, id);
            miner.attempts = combat.attempts;
            miner.hits = combat.hits;
            miner.kills = combat.kills;
            fresh.actions.combat = Some(miner);
        }
        fresh.actions.ranged = previous.ranged.clone();
        if let Some(life) = previous.life {
            fresh.life.state = Some(sc_world::health::State {
                total_lost: life.total_lost,
                ..Default::default()
            });
        }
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

    pub fn restore_transport_identity(
        &mut self,
        id: PlayerId,
        name: &str,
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
        name.clone_into(&mut identity.name);
        token.clone_into(&mut identity.token);
        controller.acknowledged = acknowledged;
        controller.input = sc_world::protocol::Input::default();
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
    pub fn update_player_profile(
        &mut self,
        id: PlayerId,
        name: String,
        female: bool,
        skin: String,
    ) -> Result<(String, bool, String), String> {
        let entity = *self
            .world
            .resource::<Identities>()
            .players
            .get(&id)
            .ok_or("Unknown player")?;
        let previous_name = {
            let mut identity = self
                .world
                .get_mut::<Identity>(entity)
                .ok_or("Missing player identity")?;
            std::mem::replace(&mut identity.name, name)
        };
        let mut values = self
            .world
            .get_mut::<CharacterValues>(entity)
            .ok_or("Missing player values")?;
        let previous_female = std::mem::replace(&mut values.female, female);
        let previous_skin = std::mem::replace(
            &mut values.skin,
            sc_world::player_profile::normalize_skin(&skin, female).into(),
        );
        Ok((previous_name, previous_female, previous_skin))
    }

    pub fn rename_player(&mut self, id: PlayerId, name: String) -> Result<String, String> {
        let entity = *self
            .world
            .resource::<Identities>()
            .players
            .get(&id)
            .ok_or("Unknown player")?;
        let mut identity = self
            .world
            .get_mut::<Identity>(entity)
            .ok_or("Missing player identity")?;
        Ok(std::mem::replace(&mut identity.name, name))
    }

    pub fn set_player_connected(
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
        if !HUMAN_IDS.contains(&id) || (connected && entity.is_none()) {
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

    pub fn restore_connections(
        &mut self,
        connected: &BTreeSet<PlayerId>,
    ) -> Result<(), String> {
        if connected
            .iter()
            .any(|id| !HUMAN_IDS.contains(id) || !self.world.resource::<Identities>().players.contains_key(id))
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
        let mut riders = Vec::new();
        for (id, actor) in players {
            let connected = self.connected().contains(&id);
            let mount = actor.mount;
            let player = spawn_player(&mut self.world, actor, connected)?;
            if let Some(mount) = mount {
                riders.push((player, mount));
            }
        }
        self.world
            .run_system_cached_with(riding::restore, riders)
            .map_err(|error| format!("Cannot restore riders: {error}"))
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn remove_player(&mut self, id: PlayerId) {
        let entity = self.world.resource_mut::<Identities>().players.remove(&id);
        if let Some(entity) = entity {
            self.world.despawn(entity);
        }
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
                self.finish_players(cohort, true)?;
                Err(error)
            }
        }
    }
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
