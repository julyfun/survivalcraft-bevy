//! Authoritative ECS components and adapters for the legacy actor/save format.
//! Stable identities cross the wire; Bevy Entity values stay inside this world.
use crate::{
    authority::{Actor, Creature},
    locomotion::{Body, BodyId},
    protocol::*,
};
use bevy::prelude::*;
use std::collections::BTreeMap;

#[derive(Component, Clone)]
pub struct Identity {
    pub id: BodyId,
    pub name: String,
    pub token: String,
}
#[derive(Component, Clone)]
pub struct PhysicalBody {
    pub body: Body,
    pub grounded: bool,
}
/// The legacy spawn has no prior Body frame until the preparation phase.
#[derive(Component)]
pub struct BodyPending;
#[derive(Component, Clone)]
pub struct Life {
    pub health: f32,
    pub air: f32,
    pub state: Option<crate::health::State>,
}
#[derive(Component, Clone)]
pub struct CharacterValues {
    pub lightning_strikes: u64,
    pub food: f32,
    pub level: f32,
    pub selected: u8,
    pub flying: bool,
    pub yaw: f32,
    pub pitch: f32,
}
/// Derived protocol read model, refreshed after gameplay systems. It is never
/// queried as the source of physics, health, inventory or controller state.
#[derive(Component, Clone)]
pub struct PlayerProjection(pub(crate) PlayerView);
#[derive(Resource, Default)]
pub struct Identities {
    pub players: BTreeMap<PlayerId, Entity>,
    pub creatures: BTreeMap<u64, Entity>,
}

#[derive(Component, Clone)]
pub struct Equipment {
    pub inactive_inventory: Option<crate::inventory_modes::Inactive>,
    pub clothing: Option<crate::clothing::State>,
    pub clothing_motion: bool,
    pub inventory: crate::inventory::Inventory,
    pub personal_crafting: crate::crafting_table::Table,
    pub clothes: crate::clothing::View,
}

#[derive(Component, Clone)]
pub struct Metabolism(pub Option<crate::metabolism::State>);

#[derive(Component, Clone)]
pub struct Conditions {
    pub sleep: Option<crate::sleep::State>,
    pub fatigue: Option<crate::sleep::Fatigue>,
    pub sleep_statistics: crate::sleep::Statistics,
    pub personal_spawn: Option<[f32; 3]>,
    pub sleep_overlay: crate::sleep::Overlay,
    pub vitals: crate::vitals::State,
    pub vital_sounds: Option<(f64, crate::noise::Random)>,
    pub sickness: Option<crate::sickness::State>,
    pub food_statistics: crate::sickness::Statistics,
}

impl Conditions {
    pub fn sleep_blocked(&self) -> bool {
        self.sleep
            .as_ref()
            .is_some_and(|s| s.sleeping() || s.factor > 0.)
    }

    pub fn level_factors(
        &self,
        values: &CharacterValues,
        equipment: &Equipment,
        metabolism: &Metabolism,
        mode: u8,
    ) -> crate::level::Factors {
        metabolism
            .0
            .as_ref()
            .and_then(|s| s.factors)
            .unwrap_or_else(|| self.calculate_level_factors(values, equipment, metabolism, mode))
    }
    pub fn calculate_level_factors(
        &self,
        values: &CharacterValues,
        equipment: &Equipment,
        metabolism: &Metabolism,
        mode: u8,
    ) -> crate::level::Factors {
        crate::level::calculate(crate::level::Inputs {
            level: values.level,
            stamina: metabolism.0.as_ref().map_or(1., |m| m.stamina),
            clothing: equipment
                .clothing
                .as_ref()
                .map_or(1., crate::clothing::State::movement_factor),
            mode,
            sick: self
                .sickness
                .as_ref()
                .is_some_and(crate::sickness::State::sick),
            puking: self.sickness.as_ref().is_some_and(|s| s.puke.is_some()),
            ..Default::default()
        })
    }

    pub fn sleep_view(&self, age: f64) -> Option<crate::sleep::View> {
        let fatigue = self.fatigue.as_ref()?;
        let state = self.sleep.as_ref();
        Some(crate::sleep::View {
            rest: fatigue.rest,
            sleeping: state.is_some_and(super::super::sleep::State::sleeping),
            factor: state.map_or(0., |s| s.factor),
            blackout: self
                .sleep_overlay
                .blackout
                .max(state.map_or(0., |s| s.factor)),
            floating: self.sleep_overlay.floating,
            floating_factor: self.sleep_overlay.floating_factor,
            message: self.sleep_overlay.message,
            message_factor: self.sleep_overlay.message_factor,
            manual_wake: state
                .is_some_and(|s| s.manual && s.start.is_some_and(|t| (age - t) as f32 > 10.)),
            statistics: self.sleep_statistics.clone(),
        })
    }
}

#[derive(Component, Clone)]
pub struct Actions {
    pub weapon: crate::weapon_aim::Session,
    pub ranged: Option<crate::weapon_aim::Statistics>,
    pub inspecting_stats: bool,
    pub combat: Option<crate::combat::Miner>,
    pub miner: crate::miner::State,
    pub step_distance: f32,
    pub footsteps: crate::footsteps::Phase,
    pub open_bench: Option<[i32; 3]>,
    pub crossbow_drag: Option<usize>,
}

#[derive(Component, Clone)]
pub struct Controller {
    pub input: Input,
    pub last_input: u64,
    pub acknowledged: u64,
}

#[derive(Bundle)]
pub struct PlayerBundle {
    pub identity: Identity,
    pub body: PhysicalBody,
    pub life: Life,
    pub values: CharacterValues,
    pub equipment: Equipment,
    pub conditions: Conditions,
    pub metabolism: Metabolism,
    pub actions: Actions,
    pub controller: Controller,
    pub projection: PlayerProjection,
    pub control: super::MotorControl,
    pub result: super::IntegrationResult,
}
impl From<Actor> for PlayerBundle {
    fn from(actor: Actor) -> Self {
        let body = actor
            .body
            .unwrap_or_else(|| Body::from_eye(Vec3::from_array(actor.view.position)));
        let mut view = actor.view;
        let identity = Identity {
            id: BodyId::Player(view.id),
            name: std::mem::take(&mut view.name),
            token: actor.token,
        };
        let values = CharacterValues {
            lightning_strikes: view.lightning_strikes,
            food: view.food,
            level: view.level,
            selected: view.selected,
            flying: view.flying,
            yaw: view.yaw,
            pitch: view.pitch,
        };
        let equipment = Equipment {
            inactive_inventory: actor.inactive_inventory,
            clothing: actor.clothing,
            clothing_motion: actor.clothing_motion,
            inventory: std::mem::take(&mut view.inventory),
            personal_crafting: std::mem::take(&mut view.personal_crafting),
            clothes: std::mem::take(&mut view.clothes),
        };
        let conditions = Conditions {
            sleep: actor.sleep,
            fatigue: actor.fatigue,
            sleep_statistics: actor.sleep_statistics,
            personal_spawn: actor.personal_spawn,
            sleep_overlay: actor.sleep_overlay,
            vitals: actor.vitals,
            vital_sounds: actor.vital_sounds,
            sickness: actor.sickness,
            food_statistics: actor.food_statistics,
        };
        let actions = Actions {
            weapon: actor.weapon,
            ranged: actor.ranged,
            inspecting_stats: actor.inspecting_stats,
            combat: actor.combat,
            miner: actor.miner,
            step_distance: actor.step_distance,
            footsteps: actor.footsteps,
            open_bench: actor.open_bench,
            crossbow_drag: actor.crossbow_drag,
        };
        let controller = Controller {
            input: actor.input,
            last_input: actor.last_input,
            acknowledged: view.acknowledged,
        };
        Self {
            identity,
            body: PhysicalBody {
                body,
                grounded: actor.grounded,
            },
            life: Life {
                health: view.health,
                air: view.air,
                state: actor.life,
            },
            metabolism: Metabolism(actor.metabolism),
            values,
            equipment,
            conditions,
            actions,
            controller,
            projection: PlayerProjection(view),
            control: super::MotorControl::default(),
            result: super::IntegrationResult::default(),
        }
    }
}

impl PlayerBundle {
    /// Move components back across a not-yet-migrated domain boundary. The pose
    /// projection is published by Project, after Body, rather than during Drive.
    pub fn into_legacy(self) -> Result<(Actor, super::MotorControl), String> {
        let mut view = self.projection.0;
        view.id = match self.identity.id {
            BodyId::Player(id) => id,
            BodyId::Creature(_) => return Err("Creature used as player".into()),
        };
        view.name = self.identity.name;
        view.health = self.life.health;
        view.food = self.values.food;
        view.air = self.life.air;
        view.level = self.values.level;
        view.lightning_strikes = self.values.lightning_strikes;
        view.selected = self.values.selected;
        view.flying = self.values.flying;
        view.yaw = self.values.yaw;
        view.pitch = self.values.pitch;
        view.acknowledged = self.controller.acknowledged;
        view.inventory = self.equipment.inventory;
        view.personal_crafting = self.equipment.personal_crafting;
        view.clothes = self.equipment.clothes;
        let actor = Actor {
            view,
            token: self.identity.token,
            body: Some(self.body.body),
            grounded: self.body.grounded,
            inactive_inventory: self.equipment.inactive_inventory,
            clothing: self.equipment.clothing,
            clothing_motion: self.equipment.clothing_motion,
            sleep: self.conditions.sleep,
            fatigue: self.conditions.fatigue,
            sleep_statistics: self.conditions.sleep_statistics,
            personal_spawn: self.conditions.personal_spawn,
            sleep_overlay: self.conditions.sleep_overlay,
            life: self.life.state,
            vitals: self.conditions.vitals,
            vital_sounds: self.conditions.vital_sounds,
            metabolism: self.metabolism.0,
            sickness: self.conditions.sickness,
            food_statistics: self.conditions.food_statistics,
            weapon: self.actions.weapon,
            ranged: self.actions.ranged,
            inspecting_stats: self.actions.inspecting_stats,
            combat: self.actions.combat,
            miner: self.actions.miner,
            step_distance: self.actions.step_distance,
            footsteps: self.actions.footsteps,
            open_bench: self.actions.open_bench,
            crossbow_drag: self.actions.crossbow_drag,
            input: self.controller.input,
            last_input: self.controller.last_input,
        };
        Ok((actor, self.control))
    }
}

pub fn take_player(
    world: &mut World,
    id: PlayerId,
) -> Result<(Actor, super::MotorControl), String> {
    let entity = *world
        .resource::<Identities>()
        .players
        .get(&id)
        .ok_or("Unknown player")?;
    let bundle = world
        .get_entity_mut(entity)
        .map_err(|_| "Player entity is missing")?
        .take::<PlayerBundle>()
        .ok_or("Player components are incomplete")?;
    world.despawn(entity);
    world.resource_mut::<Identities>().players.remove(&id);
    bundle.into_legacy()
}

/// Synchronous native callbacks may run other authority schedules. Remove the
/// borrowed player's components and lookup while retaining its real entity, so
/// those schedules observe the same detached audience as the native boundary.
pub(super) struct PlayerLoan {
    entity: Entity,
    id: PlayerId,
    control: super::MotorControl,
    result: super::IntegrationResult,
}
pub(super) fn lend_player(world: &mut World, id: PlayerId) -> Result<(Actor, PlayerLoan), String> {
    let entity = *world
        .resource::<Identities>()
        .players
        .get(&id)
        .ok_or("Unknown loaned player")?;
    let pending = world.get::<BodyPending>(entity).is_some();
    let mut bundle = world
        .get_entity_mut(entity)
        .map_err(|_| "Loaned player entity is missing")?
        .take::<PlayerBundle>()
        .ok_or("Loaned player components are incomplete")?;
    let result = std::mem::take(&mut bundle.result);
    let (mut actor, control) = bundle.into_legacy()?;
    if pending {
        actor.body = None;
    }
    world.resource_mut::<Identities>().players.remove(&id);
    Ok((
        actor,
        PlayerLoan {
            entity,
            id,
            control,
            result,
        },
    ))
}
impl PlayerLoan {
    pub(super) fn restore(self, world: &mut World, actor: Actor) -> Result<(), String> {
        if actor.view.id != self.id
            || world
                .resource::<Identities>()
                .players
                .contains_key(&self.id)
        {
            return Err("Loaned player identity does not match its entity".into());
        }
        let pending = actor.body.is_none();
        let mut bundle = PlayerBundle::from(actor);
        bundle.control = self.control;
        bundle.result = self.result;
        let mut entity = world
            .get_entity_mut(self.entity)
            .map_err(|_| "Loaned player entity was removed")?;
        entity.insert(bundle);
        if pending {
            entity.insert(BodyPending);
        } else {
            entity.remove::<BodyPending>();
        }
        world
            .resource_mut::<Identities>()
            .players
            .insert(self.id, self.entity);
        Ok(())
    }
}
#[cfg(test)]
pub fn actor_snapshot(world: &World, entity: Entity) -> Result<Actor, String> {
    let identity = world
        .get::<Identity>(entity)
        .ok_or("Player identity is missing")?;
    let body = world
        .get::<PhysicalBody>(entity)
        .ok_or("Player body is missing")?;
    let life = world.get::<Life>(entity).ok_or("Player life is missing")?;
    let values = world
        .get::<CharacterValues>(entity)
        .ok_or("Player vitals are missing")?;
    let equipment = world
        .get::<Equipment>(entity)
        .ok_or("Player equipment is missing")?;
    let conditions = world
        .get::<Conditions>(entity)
        .ok_or("Player conditions are missing")?;
    let metabolism = world
        .get::<Metabolism>(entity)
        .ok_or("Player metabolism is missing")?;
    let actions = world
        .get::<Actions>(entity)
        .ok_or("Player actions are missing")?;
    let controller = world
        .get::<Controller>(entity)
        .ok_or("Player controller is missing")?;
    let mut view = world
        .get::<PlayerProjection>(entity)
        .ok_or("Player projection is missing")?
        .0
        .clone();
    view.id = match identity.id {
        BodyId::Player(id) => id,
        BodyId::Creature(_) => return Err("Creature used as player".into()),
    };
    view.name = identity.name.clone();
    view.position = body.body.eye_with_yaw(values.yaw).to_array();
    view.health = life.health;
    view.food = values.food;
    view.air = life.air;
    view.level = values.level;
    view.lightning_strikes = values.lightning_strikes;
    view.selected = values.selected;
    view.flying = values.flying;
    view.yaw = values.yaw;
    view.pitch = values.pitch;
    view.crouch = body.body.crouch;
    view.acknowledged = controller.acknowledged;
    view.inventory = equipment.inventory.clone();
    view.personal_crafting = equipment.personal_crafting.clone();
    view.clothes = equipment.clothes.clone();
    Ok(Actor {
        view,
        token: identity.token.clone(),
        body: Some(body.body.clone()),
        grounded: body.grounded,
        inactive_inventory: equipment.inactive_inventory.clone(),
        clothing: equipment.clothing.clone(),
        clothing_motion: equipment.clothing_motion,
        sleep: conditions.sleep.clone(),
        fatigue: conditions.fatigue.clone(),
        sleep_statistics: conditions.sleep_statistics.clone(),
        personal_spawn: conditions.personal_spawn,
        sleep_overlay: conditions.sleep_overlay.clone(),
        life: life.state.clone(),
        vitals: conditions.vitals.clone(),
        vital_sounds: conditions.vital_sounds.clone(),
        metabolism: metabolism.0.clone(),
        sickness: conditions.sickness.clone(),
        food_statistics: conditions.food_statistics.clone(),
        weapon: actions.weapon.clone(),
        ranged: actions.ranged.clone(),
        inspecting_stats: actions.inspecting_stats,
        combat: actions.combat.clone(),
        miner: actions.miner.clone(),
        step_distance: actions.step_distance,
        footsteps: actions.footsteps.clone(),
        open_bench: actions.open_bench,
        crossbow_drag: actions.crossbow_drag,
        input: controller.input.clone(),
        last_input: controller.last_input,
    })
}
#[derive(Component, Clone)]
pub struct CreatureIdentity {
    pub model: String,
    pub home: [f32; 2],
    pub constant_spawn: bool,
}
#[derive(Component, Clone)]
pub struct CreatureBehavior {
    pub udder: Option<crate::milking::State>,
    pub navigation: Option<crate::creature_navigation::State>,
    pub loot: Option<crate::loot::State>,
}
#[derive(Component, Clone)]
pub struct CreatureModel(pub Option<crate::creature_model::State>);
#[derive(Component, Clone)]
pub struct CreatureFacing(pub f32);
#[derive(Component, Clone)]
pub struct CreatureProjection(pub(crate) CreatureView);
/// Preserve saved resident/sound order without relying on archetype iteration.
#[derive(Component, Clone)]
pub struct CreatureOrder(pub u64);
pub(super) type PreparingBody = (
    Entity,
    &'static Identity,
    &'static mut PhysicalBody,
    Option<&'static CreatureOrder>,
);
pub(super) fn body_order(id: BodyId, order: Option<&CreatureOrder>) -> (u8, u64) {
    match id {
        BodyId::Player(id) => (0, id),
        BodyId::Creature(id) => (1, order.map_or(id, |o| o.0)),
    }
}
pub(super) fn prepare_bodies(
    catalog: &crate::catalog::Catalog,
    space: &mut crate::body_space::BodySpace,
    bodies: &mut Query<PreparingBody, With<super::Simulated>>,
    commands: &mut Commands,
) {
    let mut ordered: Vec<_> = bodies
        .iter()
        .map(|(entity, identity, _, order)| (body_order(identity.id, order), entity))
        .collect();
    ordered.sort_by_key(|(key, _)| *key);
    for (_, entity) in ordered {
        let Ok((_, identity, mut body, _)) = bodies.get_mut(entity) else {
            continue;
        };
        let template = match identity.id {
            BodyId::Player(_) => "Player",
            BodyId::Creature(_) => &identity.name,
        };
        body.body.profile = catalog.bodies.get(template).copied().unwrap_or_default();
        space.update(identity.id, Vec3::from_array(body.body.position));
        commands.entity(entity).remove::<BodyPending>();
    }
}
#[derive(Bundle)]
pub struct CreatureBundle {
    pub identity: Identity,
    pub creature: CreatureIdentity,
    pub behavior: CreatureBehavior,
    pub model: CreatureModel,
    pub facing: CreatureFacing,
    pub projection: CreatureProjection,
    pub order: CreatureOrder,
    pub body: PhysicalBody,
    pub life: Life,
    pub control: super::MotorControl,
    pub result: super::IntegrationResult,
}
pub struct CreatureBirth<'a> {
    pub id: u64,
    pub template: &'a str,
    pub position: Vec3,
    pub yaw: f32,
    pub duration: f32,
    pub seed: u32,
    pub age: f64,
    pub profile: crate::body_profile::BodyProfile,
}
impl CreatureBundle {
    pub fn born(birth: CreatureBirth<'_>) -> Self {
        let CreatureBirth {
            id,
            template,
            position,
            yaw,
            duration,
            seed,
            age,
            profile,
        } = birth;
        let seed = seed ^ id as u32;
        let navigation =
            crate::creature_navigation::State::new(seed ^ 0x50494c54, seed ^ 0x4c4f434f, yaw);
        let mut model = crate::quadruped::State::new(seed ^ 0x51475044, age);
        model.spawn_duration = duration;
        Self {
            identity: Identity {
                id: BodyId::Creature(id),
                name: template.into(),
                token: String::new(),
            },
            creature: CreatureIdentity {
                model: template.into(),
                home: [position.x, position.z],
                constant_spawn: crate::natural_spawn::data()
                    .defaults
                    .get(template)
                    .is_some_and(|p| p.constant),
            },
            behavior: CreatureBehavior {
                udder: None,
                navigation: Some(navigation),
                loot: None,
            },
            projection: CreatureProjection(CreatureView {
                id,
                model: template.into(),
                position: position.to_array(),
                yaw,
                phase: 0.,
                speed: 0.,
                health: 1.,
                pose: Some(model.view.clone()),
            }),
            model: CreatureModel(Some(model)),
            facing: CreatureFacing(yaw),
            order: CreatureOrder(id),
            body: PhysicalBody {
                body: Body {
                    profile,
                    position: position.to_array(),
                    ..Default::default()
                },
                grounded: false,
            },
            life: Life {
                health: 1.,
                air: 1.,
                state: None,
            },
            control: super::MotorControl::default(),
            result: super::IntegrationResult::default(),
        }
    }
}
impl From<Creature> for CreatureBundle {
    fn from(c: Creature) -> Self {
        let body = c.body.unwrap_or_else(|| Body {
            position: c.view.position,
            ..Default::default()
        });
        let life = Life {
            health: c.view.health,
            air: c.life.as_ref().map_or(1., |s| s.air),
            state: c.life,
        };
        Self {
            identity: Identity {
                id: BodyId::Creature(c.view.id),
                name: c.view.model.clone(),
                token: String::new(),
            },
            creature: CreatureIdentity {
                model: c.view.model.clone(),
                home: c.home,
                constant_spawn: c.constant_spawn,
            },
            behavior: CreatureBehavior {
                udder: c.udder,
                navigation: c.navigation,
                loot: c.loot,
            },
            model: CreatureModel(c.model_state),
            facing: CreatureFacing(c.view.yaw),
            order: CreatureOrder(c.view.id),
            projection: CreatureProjection(c.view),
            life,
            body: PhysicalBody {
                body,
                grounded: false,
            },
            control: super::MotorControl::default(),
            result: super::IntegrationResult::default(),
        }
    }
}

impl CreatureBundle {
    pub fn into_legacy(self) -> Result<(Creature, super::MotorControl), String> {
        let mut view = self.projection.0;
        view.id = match self.identity.id {
            BodyId::Creature(id) => id,
            BodyId::Player(_) => return Err("Player used as creature".into()),
        };
        view.model = self.creature.model;
        view.health = self.life.health;
        view.yaw = self.facing.0;
        Ok((
            Creature {
                constant_spawn: self.creature.constant_spawn,
                home: self.creature.home,
                udder: self.behavior.udder,
                navigation: self.behavior.navigation,
                model_state: self.model.0,
                loot: self.behavior.loot,
                life: self.life.state,
                view,
                body: Some(self.body.body),
            },
            self.control,
        ))
    }
}

pub fn take_creature(
    world: &mut World,
    id: u64,
) -> Result<(Creature, super::MotorControl), String> {
    let entity = *world
        .resource::<Identities>()
        .creatures
        .get(&id)
        .ok_or("Unknown creature")?;
    let bundle = world
        .get_entity_mut(entity)
        .map_err(|_| "Creature entity is missing")?
        .take::<CreatureBundle>()
        .ok_or("Creature components are incomplete")?;
    world.despawn(entity);
    world.resource_mut::<Identities>().creatures.remove(&id);
    world
        .resource_mut::<super::residents::Registry>()
        .0
        .retain(|other| *other != id);
    bundle.into_legacy()
}

#[cfg(test)]
pub fn creature_snapshot(world: &World, entity: Entity) -> Result<Creature, String> {
    let stable = world
        .get::<Identity>(entity)
        .ok_or("Creature stable identity is missing")?;
    let identity = world
        .get::<CreatureIdentity>(entity)
        .ok_or("Creature identity is missing")?;
    let body = world
        .get::<PhysicalBody>(entity)
        .ok_or("Creature body is missing")?;
    let behavior = world
        .get::<CreatureBehavior>(entity)
        .ok_or("Creature behavior is missing")?;
    let life = world
        .get::<Life>(entity)
        .ok_or("Creature life is missing")?;
    let model = world
        .get::<CreatureModel>(entity)
        .ok_or("Creature model is missing")?;
    let facing = world
        .get::<CreatureFacing>(entity)
        .ok_or("Creature facing is missing")?;
    let mut view = world
        .get::<CreatureProjection>(entity)
        .ok_or("Creature projection is missing")?
        .0
        .clone();
    view.id = match stable.id {
        BodyId::Creature(id) => id,
        BodyId::Player(_) => return Err("Player used as creature".into()),
    };
    view.position = body.body.position;
    view.health = life.health;
    view.model.clone_from(&identity.model);
    view.yaw = facing.0;
    Ok(Creature {
        constant_spawn: identity.constant_spawn,
        home: identity.home,
        udder: behavior.udder.clone(),
        navigation: behavior.navigation.clone(),
        model_state: model.0.clone(),
        loot: behavior.loot.clone(),
        life: life.state.clone(),
        view,
        body: Some(body.body.clone()),
    })
}

pub fn spawn_player(world: &mut World, actor: Actor, simulated: bool) -> Result<Entity, String> {
    let id = actor.view.id;
    let pending = actor.body.is_none();
    if world.resource::<Identities>().players.contains_key(&id) {
        return Err(format!("Duplicate player identity {id}"));
    }
    let mut entity = world.spawn(PlayerBundle::from(actor));
    if pending {
        entity.insert(BodyPending);
    }
    if simulated {
        entity.insert(super::Simulated);
    }
    let entity = entity.id();
    world
        .resource_mut::<Identities>()
        .players
        .insert(id, entity);
    Ok(entity)
}

pub fn spawn_creature(world: &mut World, creature: Creature) -> Result<Entity, String> {
    let id = creature.view.id;
    let pending = creature.body.is_none();
    if world.resource::<Identities>().creatures.contains_key(&id) {
        return Err(format!("Duplicate creature identity {id}"));
    }
    let mut entity = world.spawn((CreatureBundle::from(creature), super::Simulated));
    if pending {
        entity.insert(BodyPending);
    }
    let entity = entity.id();
    world
        .resource_mut::<Identities>()
        .creatures
        .insert(id, entity);
    world
        .resource_mut::<super::residents::Registry>()
        .0
        .push(id);
    Ok(entity)
}

#[cfg(test)]
pub fn remove_player(world: &mut World, id: PlayerId) -> Result<Actor, String> {
    let entity = *world
        .resource::<Identities>()
        .players
        .get(&id)
        .ok_or("Unknown player")?;
    let actor = actor_snapshot(world, entity)?;
    world.despawn(entity);
    world.resource_mut::<Identities>().players.remove(&id);
    Ok(actor)
}
