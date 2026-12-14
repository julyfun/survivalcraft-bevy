//! Authoritative ECS components and persistence records.
//! Stable identities cross the wire; Bevy Entity values stay inside this world.
use crate::authority::{Actor, Creature};
use sc_world::{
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
#[require(SpikeContact)]
pub struct PhysicalBody {
    pub body: Body,
    pub grounded: bool,
}
#[derive(Component, Default)]
pub struct SpikeContact(pub f64);

/// A new spawn has no Body frame until the preparation phase.
#[derive(Component)]
pub struct BodyPending;
#[derive(Component, Clone, Debug)]
pub struct Life {
    pub health: f32,
    pub air: f32,
    pub state: Option<sc_world::health::State>,
}
#[derive(Component, Clone, Debug)]
pub struct CharacterValues {
    pub statistics: sc_world::player_statistics::Lifetime,
    pub deaths: Vec<sc_world::player_statistics::Death>,
    pub lightning_strikes: u64,
    pub food: f32,
    pub level: f32,
    pub selected: u8,
    pub flying: bool,
    pub yaw: f32,
    pub pitch: f32,
    pub female: bool,
    pub skin: String,
}
/// Published pose and feedback. Wire and save records combine these fields
/// with the canonical player components at their respective boundaries.
#[derive(Component, Clone)]
pub struct PlayerProjection(pub PlayerPresentation);

#[derive(Clone, Debug)]
pub struct PlayerPresentation {
    pub can_mount: bool,
    pub riding: Option<sc_world::riding::RidingView>,
    pub position: [f32; 3],
    pub crouch: f32,
    pub aim: Option<sc_world::weapon_aim::View>,
    pub ranged: Option<sc_world::weapon_aim::Statistics>,
    pub life: Option<sc_world::health::View>,
    pub vitals: sc_world::vitals::View,
    pub metabolism: Option<sc_world::metabolism::View>,
    pub sickness: Option<sc_world::sickness::View>,
    pub sleep: Option<sc_world::sleep::View>,
    pub mining: Option<([i32; 3], f32)>,
    pub poking: f32,
    pub dig_time: f32,
}

impl From<PlayerView> for PlayerPresentation {
    fn from(view: PlayerView) -> Self {
        Self {
            can_mount: false,
            riding: None,
            position: view.position,
            crouch: view.crouch,
            aim: view.aim,
            ranged: view.ranged,
            life: view.life,
            vitals: view.vitals,
            metabolism: view.metabolism,
            sickness: view.sickness,
            sleep: view.sleep,
            mining: view.mining,
            poking: view.poking,
            dig_time: view.dig_time,
        }
    }
}

pub(super) struct ViewEquipment {
    pub inventory: sc_world::inventory::Inventory,
    pub personal_crafting: sc_world::crafting_table::Table,
    pub clothes: sc_world::clothing::View,
}

impl PlayerPresentation {
    pub(super) fn into_view(
        self,
        id: PlayerId,
        name: String,
        life: &Life,
        values: &CharacterValues,
        acknowledged: u64,
        gear: ViewEquipment,
    ) -> PlayerView {
        PlayerView {
            can_mount: self.can_mount,
            riding: self.riding,
            aim: self.aim,
            ranged: self.ranged,
            id,
            name,
            female: values.female,
            skin: values.skin.clone(),
            position: self.position,
            yaw: values.yaw,
            pitch: values.pitch,
            flying: values.flying,
            crouch: self.crouch,
            health: life.health,
            life: self.life,
            food: values.food,
            level: values.level,
            air: life.air,
            selected: values.selected,
            inventory: gear.inventory,
            personal_crafting: gear.personal_crafting,
            clothes: gear.clothes,
            vitals: self.vitals,
            metabolism: self.metabolism,
            sickness: self.sickness,
            sleep: self.sleep,
            mining: self.mining,
            poking: self.poking,
            dig_time: self.dig_time,
            acknowledged,
            lightning_strikes: values.lightning_strikes,
        }
    }
}
#[derive(Resource, Default)]
pub struct Identities {
    pub players: BTreeMap<PlayerId, Entity>,
    pub creatures: BTreeMap<u64, Entity>,
}

#[derive(Component, Clone)]
pub struct Equipment {
    pub inactive_inventory: Option<sc_world::inventory_modes::Inactive>,
    pub clothing: Option<sc_world::clothing::State>,
    pub clothing_motion: bool,
    pub inventory: sc_world::inventory::Inventory,
    pub personal_crafting: sc_world::crafting_table::Table,
    pub clothes: sc_world::clothing::View,
}

#[derive(Component, Clone)]
pub struct Metabolism(pub Option<sc_world::metabolism::State>);

#[derive(Component, Clone)]
pub struct Conditions {
    pub sleep: Option<sc_world::sleep::State>,
    pub fatigue: Option<sc_world::sleep::Fatigue>,
    pub sleep_statistics: sc_world::sleep::Statistics,
    pub personal_spawn: Option<[f32; 3]>,
    pub sleep_overlay: sc_world::sleep::Overlay,
    pub vitals: sc_world::vitals::State,
    pub vital_sounds: Option<(f64, sc_core::noise::Random)>,
    pub sickness: Option<sc_world::sickness::State>,
    pub food_statistics: sc_world::sickness::Statistics,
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
    ) -> sc_core::level::Factors {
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
    ) -> sc_core::level::Factors {
        sc_core::level::calculate(sc_core::level::Inputs {
            female: values.female,
            level: values.level,
            stamina: metabolism.0.as_ref().map_or(1., |m| m.stamina),
            clothing: equipment
                .clothing
                .as_ref()
                .map_or(1., sc_world::clothing::State::movement_factor),
            mode,
            sick: self
                .sickness
                .as_ref()
                .is_some_and(sc_world::sickness::State::sick),
            puking: self.sickness.as_ref().is_some_and(|s| s.puke.is_some()),
            ..Default::default()
        })
    }

    pub fn sleep_view(&self, age: f64) -> Option<sc_world::sleep::View> {
        let fatigue = self.fatigue.as_ref()?;
        let state = self.sleep.as_ref();
        Some(sc_world::sleep::View {
            rest: fatigue.rest,
            sleeping: state.is_some_and(sc_world::sleep::State::sleeping),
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

#[derive(Clone)]
pub(super) struct DigAnchor {
    pub target: sc_world::protocol::Target,
    pub broken: bool,
}

#[derive(Component, Clone)]
pub struct Actions {
    pub weapon: sc_world::weapon_aim::Session,
    pub ranged: Option<sc_world::weapon_aim::Statistics>,
    pub inspecting_stats: bool,
    pub combat: Option<sc_world::combat::Miner>,
    pub miner: sc_world::miner::State,
    pub(super) dig_target: Option<DigAnchor>,
    pub footsteps: sc_world::footsteps::Phase,
    pub open_bench: Option<[i32; 3]>,
    pub crossbow_drag: Option<usize>,
}

#[derive(Component, Clone)]
pub struct Controller {
    pub input: Input,
    pub last_input: u64,
    pub acknowledged: u64,
    pub simulated_frame: u64,
    pub consumed_input_frame: u64,
}

impl Controller {
    pub(super) fn active(&self, tick: u64) -> bool {
        self.input.active && tick.saturating_sub(self.last_input) <= INPUT_HOLD_TICKS
    }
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

pub struct PlayerSpawn {
    pub id: PlayerId,
    pub name: String,
    pub female: bool,
    pub skin: String,
    pub token: String,
    pub position: [f32; 3],
    pub inventory: sc_world::inventory::Inventory,
    pub clothing: sc_world::clothing::State,
}

impl PlayerBundle {
    pub fn born(spawn: PlayerSpawn, tick: u64, seed: u32) -> Self {
        let clothes = (&spawn.clothing).into();
        Self {
            identity: Identity {
                id: BodyId::Player(spawn.id),
                name: spawn.name,
                token: spawn.token,
            },
            body: PhysicalBody {
                body: Body::from_eye(Vec3::from_array(spawn.position)),
                grounded: false,
            },
            life: Life {
                health: 1.,
                air: 1.,
                state: None,
            },
            values: CharacterValues {
                statistics: sc_world::player_statistics::Lifetime::default(),
                deaths: Vec::new(),
                lightning_strikes: 0,
                food: 0.9,
                level: 1.,
                selected: 0,
                flying: false,
                yaw: -1.8,
                pitch: -0.12,
                female: spawn.female,
                skin: spawn.skin,
            },
            equipment: Equipment {
                inactive_inventory: None,
                clothing: Some(spawn.clothing),
                clothing_motion: false,
                inventory: spawn.inventory,
                personal_crafting: sc_world::crafting_table::Table::new(
                    2,
                    spawn.id,
                    seed ^ spawn.id as u32,
                ),
                clothes,
            },
            conditions: Conditions {
                sleep: None,
                fatigue: None,
                sleep_statistics: Default::default(),
                personal_spawn: None,
                sleep_overlay: Default::default(),
                vitals: Default::default(),
                vital_sounds: None,
                sickness: None,
                food_statistics: Default::default(),
            },
            metabolism: Metabolism(None),
            actions: Actions {
                weapon: Default::default(),
                ranged: None,
                inspecting_stats: false,
                combat: None,
                miner: Default::default(),
                dig_target: None,
                footsteps: Default::default(),
                open_bench: None,
                crossbow_drag: None,
            },
            controller: Controller {
                input: Input::default(),
                last_input: tick,
                acknowledged: 0,
                simulated_frame: 0,
                consumed_input_frame: 0,
            },
            projection: PlayerProjection(PlayerPresentation {
                can_mount: false,
                riding: None,
                position: spawn.position,
                crouch: 0.,
                aim: None,
                ranged: None,
                life: None,
                vitals: Default::default(),
                metabolism: None,
                sickness: None,
                sleep: None,
                mining: None,
                poking: 0.,
                dig_time: 0.,
            }),
            control: Default::default(),
            result: Default::default(),
        }
    }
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
            statistics: actor.statistics,
            deaths: actor.deaths,
            lightning_strikes: view.lightning_strikes,
            food: view.food,
            level: view.level,
            selected: view.selected,
            flying: view.flying,
            yaw: view.yaw,
            pitch: view.pitch,
            female: view.female,
            skin: sc_core::player_profile::normalize_skin(&view.skin, view.female).into(),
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
            dig_target: None,
            footsteps: actor.footsteps,
            open_bench: actor.open_bench,
            crossbow_drag: actor.crossbow_drag,
        };
        let controller = Controller {
            input: actor.input,
            last_input: actor.last_input,
            acknowledged: view.acknowledged,
            simulated_frame: 0,
            consumed_input_frame: 0,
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
            projection: PlayerProjection(view.into()),
            control: super::MotorControl::default(),
            result: super::IntegrationResult::default(),
        }
    }
}

impl PlayerBundle {
    /// Export real component values into the cold save/edit DTO. The pose
    /// projection is published by Project, after Body, rather than during Drive.
    pub fn into_record(self) -> Result<(Actor, super::MotorControl), String> {
        let id = match self.identity.id {
            BodyId::Player(id) => id,
            BodyId::Creature(_) => return Err("Creature used as player".into()),
        };
        let view = self.projection.0.into_view(
            id,
            self.identity.name,
            &self.life,
            &self.values,
            self.controller.acknowledged,
            ViewEquipment {
                inventory: self.equipment.inventory,
                personal_crafting: self.equipment.personal_crafting,
                clothes: self.equipment.clothes,
            },
        );
        let actor = Actor {
            statistics: self.values.statistics,
            deaths: self.values.deaths,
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
    bundle.into_record()
}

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
    let projection = world
        .get::<PlayerProjection>(entity)
        .ok_or("Player projection is missing")?
        .0
        .clone();
    let id = match identity.id {
        BodyId::Player(id) => id,
        BodyId::Creature(_) => return Err("Creature used as player".into()),
    };
    let mut view = projection.into_view(
        id,
        identity.name.clone(),
        life,
        values,
        controller.acknowledged,
        ViewEquipment {
            inventory: equipment.inventory.clone(),
            personal_crafting: equipment.personal_crafting.clone(),
            clothes: equipment.clothes.clone(),
        },
    );
    view.position = body.body.eye_with_yaw(values.yaw).to_array();
    view.crouch = body.body.crouch;
    Ok(Actor {
        statistics: values.statistics.clone(),
        deaths: values.deaths.clone(),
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
    pub udder: Option<sc_world::milking::State>,
    pub navigation: Option<sc_world::creature_navigation::State>,
    pub loot: Option<sc_world::loot::State>,
}
#[derive(Component, Clone)]
pub struct CreatureModel(pub Option<sc_world::creature_model::State>);
#[derive(Component, Clone)]
pub struct CreatureFacing(pub f32);
#[derive(Component, Clone)]
pub struct CreatureProjection(pub CreaturePresentation);

#[derive(Clone)]
pub struct CreaturePresentation {
    pub position: [f32; 3],
    pub phase: f32,
    pub speed: f32,
    pub pose: Option<sc_world::creature_model::View>,
}

impl CreaturePresentation {
    fn into_view(self, id: u64, model: String, yaw: f32, health: f32) -> CreatureView {
        CreatureView {
            id,
            model,
            position: self.position,
            yaw,
            phase: self.phase,
            speed: self.speed,
            health,
            pose: self.pose,
        }
    }
}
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
    catalog: &sc_world::catalog::Catalog,
    space: &mut sc_world::body_space::BodySpace,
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
    pub profile: sc_world::body_profile::BodyProfile,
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
            sc_world::creature_navigation::State::new(seed ^ 0x50494c54, seed ^ 0x4c4f434f, yaw);
        let mut model = sc_world::quadruped::State::new(seed ^ 0x51475044, age);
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
                constant_spawn: sc_world::natural_spawn::data()
                    .defaults
                    .get(template)
                    .is_some_and(|p| p.constant),
            },
            behavior: CreatureBehavior {
                udder: None,
                navigation: Some(navigation),
                loot: None,
            },
            projection: CreatureProjection(CreaturePresentation {
                position: position.to_array(),
                phase: 0.,
                speed: 0.,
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
            projection: CreatureProjection(CreaturePresentation {
                position: c.view.position,
                phase: c.view.phase,
                speed: c.view.speed,
                pose: c.view.pose,
            }),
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
    pub fn into_record(self) -> Result<(Creature, super::MotorControl), String> {
        let id = match self.identity.id {
            BodyId::Creature(id) => id,
            BodyId::Player(_) => return Err("Player used as creature".into()),
        };
        let view =
            self.projection
                .0
                .into_view(id, self.creature.model, self.facing.0, self.life.health);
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
    bundle.into_record()
}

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
    let projection = world
        .get::<CreatureProjection>(entity)
        .ok_or("Creature projection is missing")?
        .0
        .clone();
    let id = match stable.id {
        BodyId::Creature(id) => id,
        BodyId::Player(_) => return Err("Player used as creature".into()),
    };
    let mut view = projection.into_view(id, identity.model.clone(), facing.0, life.health);
    view.position = body.body.position;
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
    let pending = actor.body.is_none();
    spawn_player_bundle(world, PlayerBundle::from(actor), pending, simulated)
}

pub(super) fn spawn_player_bundle(
    world: &mut World,
    bundle: PlayerBundle,
    pending: bool,
    simulated: bool,
) -> Result<Entity, String> {
    let BodyId::Player(id) = bundle.identity.id else {
        return Err("Creature used as player".into());
    };
    if world.resource::<Identities>().players.contains_key(&id) {
        return Err(format!("Duplicate player identity {id}"));
    }
    let mut entity = world.spawn(bundle);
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
    let pending = creature.body.is_none();
    spawn_creature_bundle(world, CreatureBundle::from(creature), pending)
}

pub(super) fn spawn_creature_bundle(
    world: &mut World,
    bundle: CreatureBundle,
    pending: bool,
) -> Result<Entity, String> {
    let BodyId::Creature(id) = bundle.identity.id else {
        return Err("Player used as creature".into());
    };
    if world.resource::<Identities>().creatures.contains_key(&id) {
        return Err(format!("Duplicate creature identity {id}"));
    }
    let mut entity = world.spawn((bundle, super::Simulated));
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
