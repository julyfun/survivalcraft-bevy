//! Food/stamina, clothing wear and armor operate on player components. Their
//! scalar state machines remain independent of input devices and rendering.
use super::{entities::*, *};

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct MetabolismStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ClothingStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct GearStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SicknessStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct VitalsStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct VitalNoticesStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct FatigueStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SleepStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct RestRequestStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ConditionsStep;

pub struct Transfer {
    pub from: usize,
    pub to: usize,
    pub source: sc_world::inventory::Slot,
    pub target: sc_world::inventory::Slot,
    pub single: bool,
    pub split: bool,
}
pub enum Operation {
    Armor(f32),
    Transfer(Transfer),
}
pub struct Request {
    pub player: PlayerId,
    pub operation: Operation,
}
pub enum Pass {
    Conditions,
    Clothing,
    Sickness,
    Vitals,
    VitalNotices,
    Rest(super::rest::Request),
    Gear(Request),
}

#[derive(Resource, Default)]
pub struct Requests(pub Vec<Request>);
pub struct ClothingEffect {
    pub player: PlayerId,
    pub position: [f32; 3],
    pub effects: Vec<sc_world::clothing::Effect>,
}
#[derive(Resource, Default)]
pub struct Events {
    pub notices: Vec<(PlayerId, sc_world::protocol::ServerMessage)>,
    pub clothing: Vec<ClothingEffect>,
    pub results: Vec<Result<f32, String>>,
    pub disease: Vec<super::disease::Effect>,
    pub blasts: Vec<sc_world::blast::Effect>,
    pub save_requested: bool,
    pub error: Option<String>,
}
pub struct Output {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub events: Vec<Events>,
}
#[derive(Resource, Default)]
struct Stages {
    events: Vec<Events>,
    failed: bool,
}
pub struct Context {
    pub sleep_clock: Option<super::rest::Clock>,
}

pub fn configure(app: &mut App) {
    app.init_resource::<Requests>()
        .init_resource::<Events>()
        .init_resource::<Stages>()
        .init_resource::<super::rest::Clock>()
        .init_resource::<super::rest::Requests>()
        .init_schedule(MetabolismStep)
        .init_schedule(ClothingStep)
        .init_schedule(GearStep)
        .init_schedule(SicknessStep)
        .init_schedule(VitalsStep)
        .init_schedule(VitalNoticesStep)
        .init_schedule(FatigueStep)
        .init_schedule(SleepStep)
        .init_schedule(RestRequestStep)
        .init_schedule(ConditionsStep)
        .add_systems(
            ConditionsStep,
            (
                clear_conditions,
                update_metabolism,
                finish_stage,
                super::rest::fatigue.run_if(conditions_healthy),
                finish_stage,
                super::temperature::update.run_if(conditions_healthy),
                finish_stage,
                super::rest::sleeping.run_if(conditions_healthy),
                finish_stage,
                update_clothing.run_if(conditions_healthy),
                finish_stage,
            )
                .chain(),
        )
        .add_systems(MetabolismStep, (clear_events, update_metabolism).chain())
        .add_systems(ClothingStep, (clear_events, update_clothing).chain())
        .add_systems(GearStep, (clear_events, process_gear).chain())
        .add_systems(
            SicknessStep,
            (clear_events, super::disease::update_sickness).chain(),
        )
        .add_systems(
            VitalsStep,
            (clear_events, super::temperature::update).chain(),
        )
        .add_systems(
            VitalNoticesStep,
            (clear_events, super::temperature::delayed_notices).chain(),
        )
        .add_systems(FatigueStep, (clear_events, super::rest::fatigue).chain())
        .add_systems(SleepStep, (clear_events, super::rest::sleeping).chain())
        .add_systems(
            RestRequestStep,
            (clear_events, super::rest::process_requests).chain(),
        );
    app.add_systems(
        AuthorityStep,
        (
            clear_events,
            super::temperature::delayed_notices,
            process_gear,
            super::rest::process_requests,
        )
            .chain()
            .in_set(FixturePhase::Input)
            .after(super::controls::Admission),
    )
    .add_systems(
        AuthorityStep,
        super::disease::update_sickness.in_set(FixturePhase::Sickness),
    )
    .add_systems(
        AuthorityStep,
        update_metabolism.in_set(FixturePhase::Metabolism),
    )
    .add_systems(
        AuthorityStep,
        super::rest::fatigue.in_set(FixturePhase::Fatigue),
    )
    .add_systems(
        AuthorityStep,
        super::temperature::update.in_set(FixturePhase::Vitals),
    )
    .add_systems(
        AuthorityStep,
        super::rest::sleeping.in_set(FixturePhase::Sleep),
    )
    .add_systems(
        AuthorityStep,
        update_clothing.in_set(FixturePhase::Clothing),
    );
}
fn clear_events(mut events: ResMut<Events>) {
    *events = Events::default();
}
fn clear_conditions(mut events: ResMut<Events>, mut stages: ResMut<Stages>) {
    *events = Events::default();
    *stages = Stages::default();
}
fn conditions_healthy(stages: Res<Stages>) -> bool {
    !stages.failed
}
fn finish_stage(mut events: ResMut<Events>, mut stages: ResMut<Stages>) {
    if stages.failed {
        return;
    }
    let events = std::mem::take(&mut *events);
    stages.failed = events.error.is_some();
    stages.events.push(events);
}

type MetabolicData = (
    Entity,
    &'static Identity,
    &'static PhysicalBody,
    &'static mut Life,
    &'static mut CharacterValues,
    &'static Conditions,
    &'static Equipment,
    &'static mut Metabolism,
    &'static mut PlayerProjection,
    Option<&'static BodyPending>,
);

fn update_metabolism(
    frame: Res<Frame>,
    rules: Res<Rules>,
    preset: Res<sc_world::balance::Preset>,
    mut players: Query<MetabolicData, With<Simulated>>,
    villagers: Query<(), With<Villager>>,
    mut events: ResMut<Events>,
) {
    let mut ordered: Vec<_> = players.iter().map(|(e, id, ..)| (id.id, e)).collect();
    ordered.sort_by_key(|(id, _)| *id);
    for (_, entity) in ordered {
        let Ok((
            _,
            identity,
            physical,
            mut life,
            mut values,
            conditions,
            equipment,
            mut metabolism,
            mut projection,
            pending,
        )) = players.get_mut(entity)
        else {
            continue;
        };
        let BodyId::Player(id) = identity.id else {
            continue;
        };
        if life.health <= 0. {
            if let Some(state) = &mut metabolism.0 {
                state.breath.playing = false;
                projection.0.metabolism = Some(
                    state.view(
                        state
                            .factors
                            .unwrap_or_else(|| sc_world::level::calculate(Default::default())),
                    ),
                );
            }
            continue;
        }
        let mut factors = conditions.calculate_level_factors(
            &values,
            equipment,
            &metabolism,
            rules.damage_mode(id),
        );
        if villagers.contains(entity) {
            factors.hunger = 0.;
        }
        let Some(clothing) = &equipment.clothing else {
            events.error = Some("Player clothing is missing".into());
            return;
        };
        let body = &physical.body;
        let (eye_height, immersion_depth, immersion_factor, standing) = if pending.is_some() {
            (sc_world::locomotion::EYE, 0., 0., false)
        } else {
            (
                body.eye_with_yaw(values.yaw).y - body.position[1],
                body.immersion_depth,
                body.immersion_factor,
                body.standing.is_some(),
            )
        };
        let context = sc_world::metabolism::Context {
            time: frame.game_time,
            clock: frame.tick as f64 / sc_world::protocol::HZ,
            dt: frame.dt,
            mode: rules.mode,
            mechanics: rules.mechanics,
            exertion_multiplier: match *preset {
                sc_world::balance::Preset::Sc24 => 1.,
                sc_world::balance::Preset::Sc25 => {
                    1. + 2.5 * ((body.position[1] - 128.) / 127.).clamp(0., 1.)
                }
            },
            female: values.female,
            eye_height,
            immersion_depth,
            immersion_factor,
            standing,
            digging: projection.0.mining.is_some(),
            sleeping: conditions
                .sleep
                .as_ref()
                .is_some_and(sc_world::sleep::State::sleeping),
            sick: conditions
                .sickness
                .as_ref()
                .is_some_and(sc_world::sickness::State::sick),
            ..Default::default()
        };
        let state = metabolism.0.get_or_insert_with(|| {
            sc_world::metabolism::State::new(
                values.food,
                rules.seed ^ id as u32 ^ 0x56495441,
                clothing.density,
            )
        });
        state.sync_clothing(clothing.density);
        state.factors = Some(factors);
        let effects = state.update(&mut values.food, &context, factors);
        projection.0.metabolism = Some(state.view(factors));
        for effect in effects {
            match effect {
                sc_world::metabolism::Effect::Notice { text, notify } => events.notices.push((
                    id,
                    sc_world::protocol::ServerMessage::VitalNotice {
                        text: text.into(),
                        blinking: true,
                        notify,
                    },
                )),
                sc_world::metabolism::Effect::Injury { amount, cause } => {
                    let life = &mut *life;
                    life.state.get_or_insert_with(Default::default).injure(
                        &mut life.health,
                        amount,
                        life::invulnerable(identity.id, rules.survival),
                        false,
                        cause,
                    );
                }
                sc_world::metabolism::Effect::FoodFlash => {}
            }
        }
    }
}

fn update_clothing(
    frame: Res<Frame>,
    rules: Res<Rules>,
    mut players: Query<
        (
            &Identity,
            &PhysicalBody,
            &CharacterValues,
            &Conditions,
            &mut Equipment,
        ),
        With<Simulated>,
    >,
    mut events: ResMut<Events>,
) {
    let mut effects = Vec::new();
    for (identity, body, values, conditions, mut equipment) in &mut players {
        let BodyId::Player(id) = identity.id else {
            continue;
        };
        let equipment = &mut *equipment;
        let Some(state) = &mut equipment.clothing else {
            events.error = Some("Player clothing is missing".into());
            return;
        };
        let changes = state.update(
            frame.age,
            frame.dt,
            values.level,
            !rules.survival,
            rules.mechanics,
            equipment.clothing_motion,
            conditions.vitals.wetness,
        );
        equipment.clothes = (&*state).into();
        effects.push(ClothingEffect {
            player: id,
            position: body.body.position,
            effects: changes,
        });
    }
    effects.sort_by_key(|effect| effect.player);
    events.clothing.extend(effects);
}

type GearData = (
    &'static PhysicalBody,
    &'static Actions,
    &'static mut Equipment,
    &'static mut Life,
    &'static mut CharacterValues,
    &'static mut Conditions,
    &'static mut Metabolism,
);
fn process_gear(
    mut requests: ResMut<Requests>,
    identities: Res<Identities>,
    rules: Res<Rules>,
    frame: Res<Frame>,
    mut players: Query<GearData>,
    mut events: ResMut<Events>,
) {
    for request in requests.0.drain(..) {
        let result = (|| -> Result<f32, String> {
            let entity = *identities
                .players
                .get(&request.player)
                .ok_or("Unknown player")?;
            let (
                body,
                actions,
                mut equipment,
                mut life,
                mut values,
                mut conditions,
                mut metabolism,
            ) = players
                .get_mut(entity)
                .map_err(|_| "Player equipment is missing")?;
            let equipment = &mut *equipment;
            let power = match request.operation {
                Operation::Armor(power) => {
                    let state = equipment
                        .clothing
                        .as_mut()
                        .ok_or("Player clothing is missing")?;
                    let (power, changes) = state.armor(power, !rules.survival);
                    events.clothing.push(ClothingEffect {
                        player: request.player,
                        position: body.body.position,
                        effects: changes,
                    });
                    power
                }
                Operation::Transfer(transfer) => {
                    if actions.open_bench.is_some() {
                        return Err("Close the container before changing clothes".into());
                    }
                    if [transfer.from, transfer.to]
                        .iter()
                        .any(|&i| i < 10 && i >= usize::from(equipment.inventory.visible))
                    {
                        return Err("Inventory slot hidden".into());
                    }
                    let feeding = !transfer.split
                        && transfer.from < 26
                        && (sc_world::clothing::FIRST..sc_world::clothing::FIRST + 4)
                            .contains(&transfer.to)
                        && sc_world::food::properties(transfer.source.value)
                            .is_some_and(|properties| properties.nutrition > 0.);
                    if feeding {
                        let female = values.female;
                        super::disease::feed(
                            &mut super::disease::Patient {
                                life: &mut life,
                                values: &mut values,
                                conditions: &mut conditions,
                                equipment,
                                metabolism: &mut metabolism,
                            },
                            &super::disease::Context {
                                player: request.player,
                                female,
                                position: body.body.position,
                                frame: &frame,
                                rules: &rules,
                            },
                            &transfer,
                            &mut events.disease,
                        )?;
                    } else if !crate::clothing_server::transfer(
                        equipment
                            .clothing
                            .as_mut()
                            .ok_or("Player clothing is missing")?,
                        &mut equipment.inventory,
                        transfer.from,
                        transfer.to,
                        transfer.source,
                        transfer.target,
                        transfer.single,
                        transfer.split,
                    ) {
                        return Err("Clothing slots changed or layering is invalid".into());
                    }
                    0.
                }
            };
            if let Some(state) = &equipment.clothing {
                equipment.clothes = state.into();
            }
            Ok(power)
        })();
        events.results.push(result);
    }
}

fn run_schedule(world: &mut World, pass: Pass) -> Vec<Events> {
    let conditions = matches!(&pass, Pass::Conditions);
    match pass {
        Pass::Conditions => world.run_schedule(ConditionsStep),
        Pass::Clothing => world.run_schedule(ClothingStep),
        Pass::Sickness => world.run_schedule(SicknessStep),
        Pass::Vitals => world.run_schedule(VitalsStep),
        Pass::VitalNotices => world.run_schedule(VitalNoticesStep),
        Pass::Rest(request) => {
            world.resource_mut::<rest::Requests>().0.push(request);
            world.run_schedule(RestRequestStep);
        }
        Pass::Gear(request) => {
            world.resource_mut::<Requests>().0.push(request);
            world.run_schedule(GearStep);
        }
    }
    if conditions {
        std::mem::take(&mut world.resource_mut::<Stages>().events)
    } else {
        vec![std::mem::take(&mut *world.resource_mut::<Events>())]
    }
}

pub(super) fn update(world: &mut World, pass: Pass) -> Result<Vec<Result<f32, String>>, String> {
    if matches!(pass, Pass::Conditions) {
        let time = world.resource::<timeflow::WorldTime>();
        let day = time.calendar.view(time.elapsed);
        let clock = rest::Clock {
            fade_dt: if time.policy.updates > 1 {
                (1. / rest::REFERENCE_HZ) as f32
            } else {
                DT
            },
            day: day.time_of_day,
            day_start: day.starts[1],
            dusk_start: day.starts[2],
        };
        world.insert_resource(clock);
    }
    let mut results = Vec::new();
    for events in run_schedule(world, pass) {
        if let Some(error) = events.error {
            return Err(error);
        }
        world
            .resource_mut::<effects::Outbox>()
            .0
            .extend(events.notices);
        for change in events.clothing {
            effects::publish_clothing(world, change)?;
        }
        world
            .resource_mut::<SaveRequest>()
            .record(events.save_requested);
        for effect in events.blasts {
            effects::publish_blast(world, effect)?;
        }
        for effect in events.disease {
            publish_disease_effect(world, effect)?;
        }
        results.extend(events.results);
    }
    Ok(results)
}

fn publish_disease_effect(world: &mut World, effect: disease::Effect) -> Result<(), String> {
    match effect {
        disease::Effect::Sound {
            directory,
            pitch,
            position,
            minimum,
        } => {
            let paths = sc_world::feeding_audio::paths(directory)?
                .ok_or_else(|| format!("Unknown physiology sound directory: {directory}"))?;
            let clock = world.resource::<timeflow::WorldTime>().calendar.game_time;
            let seed = world.resource::<Rules>().seed;
            let sound = effects::material_state(world, seed).select_paths(
                paths,
                1.,
                pitch,
                Vec3::from_array(position),
                minimum,
                clock,
            );
            if let Some(sound) = sound {
                effects::publish_material(world, sound, false)?;
            }
        }
        disease::Effect::Notice(player, notice) => {
            world.resource_mut::<effects::Outbox>().0.push((
                player,
                sc_world::protocol::ServerMessage::PhysiologyNotice(notice),
            ))
        }
        disease::Effect::Noise { player, position } => reactions::publish_resident(
            world,
            reactions::Operation::Noise {
                source: Some(BodyId::Player(player)),
                position: Vec3::from_array(position),
                loudness: 0.25,
                range: 10.,
            },
        )?,
    }
    Ok(())
}

impl AuthorityWorld {
    pub fn update_player_physiology(
        &mut self,
        rules: Rules,
        pass: Pass,
    ) -> Result<Vec<Result<f32, String>>, String> {
        self.world.insert_resource(self.phase_frame());
        self.world.insert_resource(rules);
        update(&mut self.world, pass)
    }

    pub fn player_update(
        &mut self,
        rules: Rules,
        frame: Frame,
        pass: Pass,
        players: players::Input,
        context: Context,
    ) -> Result<Output, String> {
        let cohort = self.enter_players(players)?;
        self.world.insert_resource(rules);
        self.world.insert_resource(frame);
        if let Some(clock) = context.sleep_clock {
            self.world.insert_resource(clock);
        }
        let events = run_schedule(&mut self.world, pass);
        let players = self.finish_players(cohort, true)?;
        Ok(Output { players, events })
    }
}
