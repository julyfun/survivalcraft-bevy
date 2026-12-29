//! Eating and sickness retain their scalar algorithms. Inventory, health and
//! delayed callbacks are updated together inside the authority ECS world.
use super::{entities::*, physiology, *};
use sc_world::sickness;

pub enum Effect {
    Sound {
        directory: &'static str,
        pitch: f32,
        position: [f32; 3],
        minimum: f32,
    },
    Notice(PlayerId, sickness::Notice),
    Noise {
        player: PlayerId,
        position: [f32; 3],
    },
}

pub(super) struct Patient<'a> {
    pub life: &'a mut Life,
    pub values: &'a mut CharacterValues,
    pub conditions: &'a mut Conditions,
    pub equipment: &'a mut Equipment,
    pub metabolism: &'a mut Metabolism,
}
pub(super) struct Context<'a> {
    pub player: PlayerId,
    pub female: bool,
    pub position: [f32; 3],
    pub frame: &'a Frame,
    pub rules: &'a Rules,
}
impl Context<'_> {
    fn sickness(
        &self,
        life: &Life,
        values: &CharacterValues,
        conditions: &Conditions,
    ) -> sickness::Context {
        sickness::Context {
            time: self.frame.game_time,
            clock: self.frame.tick as f64 / sc_world::protocol::HZ,
            dt: self.frame.dt,
            mode: self.rules.mode,
            mechanics: self.rules.mechanics,
            health: life.health,
            sleeping: conditions
                .sleep
                .as_ref()
                .is_some_and(sc_world::sleep::State::sleeping),
            pitch: values.pitch,
        }
    }
}

pub(super) fn feed(
    patient: &mut Patient,
    context: &Context,
    transfer: &physiology::Transfer,
    events: &mut Vec<Effect>,
) -> Result<(), String> {
    let source = transfer.source;
    let clothing = patient
        .equipment
        .clothing
        .as_ref()
        .ok_or("Player clothing is missing")?;
    if source.count == 0
        || patient.equipment.inventory.slot(transfer.from) != source
        || clothing.slot(transfer.to - sc_world::clothing::FIRST) != transfer.target
    {
        return Err("Food source or clothing slot changed".into());
    }
    let sickness_context = context.sickness(patient.life, patient.values, patient.conditions);
    let metabolism = patient.metabolism.0.get_or_insert_with(|| {
        sc_world::metabolism::State::new(
            patient.values.food,
            context.rules.seed ^ context.player as u32 ^ 0x56495441,
            clothing.density,
        )
    });
    let disease = patient
        .conditions
        .sickness
        .get_or_insert_with(Default::default);
    let offered = if transfer.single {
        source.count.min(1)
    } else {
        source.count
    };
    let removed = patient
        .equipment
        .inventory
        .remove_slot(transfer.from, offered.min(1));
    let (returned, outcome) = sc_world::food::process(
        metabolism,
        &mut patient.values.food,
        source.value,
        offered,
        removed,
        disease.sick(),
    );
    if returned.count > 0 {
        let count = returned.count.min(
            patient
                .equipment
                .inventory
                .capacity(transfer.from, returned.value),
        );
        patient
            .equipment
            .inventory
            .add_slot(transfer.from, returned.value, count);
    }
    if outcome.accepted {
        patient.conditions.food_statistics.eaten =
            patient.conditions.food_statistics.eaten.wrapping_add(1);
    }
    let mut effects = Vec::new();
    if outcome.nausea {
        effects.extend(disease.nausea(&sickness_context, &mut patient.conditions.food_statistics));
    }
    if outcome.start_sickness {
        disease.start(&mut patient.conditions.food_statistics);
    }
    if let Some(pitch) = outcome.pitch {
        events.push(Effect::Sound {
            directory: "Audio/Creatures/HumanEat",
            pitch,
            position: context.position,
            minimum: 2.,
        });
    }
    if let Some(reason) = outcome.notice {
        events.push(Effect::Notice(
            context.player,
            sickness::Notice::Food(reason),
        ));
    }
    apply_effects(patient.life, patient.conditions, context, effects, events);
    Ok(())
}

fn apply_effects(
    life: &mut Life,
    conditions: &mut Conditions,
    context: &Context,
    effects: Vec<sickness::Effect>,
    events: &mut Vec<Effect>,
) {
    let mut sounds = Vec::new();
    let mut noise = false;
    let voice_paths = sc_world::player_profile::voice(context.female);
    for effect in effects {
        match effect {
            sickness::Effect::Moan | sickness::Effect::PukeSound => {
                let voice = conditions.vital_sounds.get_or_insert_with(|| {
                    (-1000., sc_core::noise::Random::new(context.player as u32))
                });
                if let Some(pitch) = conditions
                    .sickness
                    .as_mut()
                    .and_then(|state| state.voice_pitch(effect, context.frame.game_time, voice))
                {
                    sounds.push(Effect::Sound {
                        directory: if effect == sickness::Effect::Moan {
                            voice_paths.moan
                        } else {
                            voice_paths.puke
                        },
                        pitch,
                        position: context.position,
                        minimum: 4.,
                    });
                }
            }
            sickness::Effect::Noise => noise = true,
            sickness::Effect::Injury(amount) => {
                life.state.get_or_insert_with(Default::default).injure(
                    &mut life.health,
                    amount,
                    life::invulnerable(BodyId::Player(context.player), context.rules.survival),
                    false,
                    "Sickness",
                )
            }
            sickness::Effect::Notice => {
                events.push(Effect::Notice(context.player, sickness::Notice::Nausea))
            }
        }
    }
    events.extend(sounds);
    if noise {
        events.push(Effect::Noise {
            player: context.player,
            position: context.position,
        });
    }
}

type PlayerData = (
    Entity,
    &'static Identity,
    &'static PhysicalBody,
    &'static mut Life,
    &'static CharacterValues,
    &'static mut Conditions,
    &'static mut PlayerProjection,
);
pub(super) fn update_sickness(
    frame: Res<Frame>,
    rules: Res<Rules>,
    mut players: Query<PlayerData, With<Simulated>>,
    mut events: ResMut<physiology::Events>,
) {
    let mut ordered: Vec<_> = players
        .iter()
        .map(|(entity, identity, ..)| (identity.id, entity))
        .collect();
    ordered.sort_by_key(|(id, _)| *id);
    for (_, entity) in ordered {
        let Ok((_, identity, body, mut life, values, mut conditions, mut projection)) =
            players.get_mut(entity)
        else {
            continue;
        };
        let BodyId::Player(player) = identity.id else {
            continue;
        };
        let Some(disease) = &mut conditions.sickness else {
            continue;
        };
        let delayed = disease.delayed(frame.game_time);
        let context = Context {
            player,
            female: values.female,
            position: body.body.position,
            frame: &frame,
            rules: &rules,
        };
        // Delayed injuries precede the health-dependent nausea decision.
        apply_effects(
            &mut life,
            &mut conditions,
            &context,
            delayed,
            &mut events.disease,
        );
        let sickness_context = context.sickness(&life, values, &conditions);
        let conditions = &mut *conditions;
        if let Some(disease) = &mut conditions.sickness {
            let effects = disease.update(&sickness_context, &mut conditions.food_statistics);
            disease.simulate_puke(frame.dt);
            projection.0.sickness = Some(disease.view());
            apply_effects(
                &mut life,
                conditions,
                &context,
                effects,
                &mut events.disease,
            );
        }
    }
}
