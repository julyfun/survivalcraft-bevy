//! Character footstep cycles and shared material audio on resident components.
use super::{entities::*, *};
use sc_world::{
    material_audio,
    protocol::ServerMessage,
};

#[derive(Resource, Default)]
pub struct Events {
    pub messages: Vec<(PlayerId, ServerMessage)>,
}
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct FootfallStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ModelSoundStep;
pub fn configure(app: &mut App) {
    app.init_resource::<Events>()
        .init_schedule(FootfallStep)
        .init_schedule(ModelSoundStep)
        .add_systems(FootfallStep, (clear, drive, players).chain())
        .add_systems(ModelSoundStep, model_sounds)
        .add_systems(
            actors::ActorsStep,
            (drive, players).chain().in_set(Phase::Footsteps),
        )
        .add_systems(
            actors::ActorsStep,
            model_sounds
                .in_set(Phase::Models)
                .after(Phase::Footsteps)
                .after(models::Controllers),
        );
    app.add_systems(AuthorityStep, clear.in_set(FixturePhase::Input))
        .add_systems(
            AuthorityStep,
            (drive, players).chain().in_set(FixturePhase::Footsteps),
        )
        .add_systems(
            AuthorityStep,
            model_sounds
                .in_set(FixturePhase::Models)
                .after(models::Controllers),
        );
}
fn clear(mut events: ResMut<Events>) {
    *events = Events::default();
}
fn audio(state: &mut reactions::Audio, seed: u32) -> &mut material_audio::State {
    state
        .0
        .get_or_insert_with(|| material_audio::State::new(seed ^ 0x534d5049, seed ^ 0x534d434c))
}
fn deliver(
    events: &mut Events,
    sounds: Vec<material_audio::Sound>,
    listeners: &[(PlayerId, Vec3)],
) {
    for sound in sounds {
        for &(id, position) in listeners {
            events.messages.push((
                id,
                ServerMessage::MaterialSound(sound.for_listeners(std::iter::once(position))),
            ));
        }
    }
}
fn drive(
    motion: Res<motion::Events>,
    frame: Res<Frame>,
    rules: Res<Rules>,
    mut state: ResMut<reactions::Audio>,
    mut events: ResMut<Events>,
) {
    // Locomotion captures these listeners before Body integration. Keep that
    // source timing even though clip selection follows the completed Body phase.
    for footstep in &motion.footsteps {
        let (_, sounds) = audio(&mut state, rules.seed).footstep(material_audio::Footstep {
            material: footstep.material,
            custom: footstep.custom.as_deref(),
            wetness: footstep.wetness,
            position: footstep.position,
            loudness: footstep.loudness,
            clock: frame.game_time,
        });
        deliver(&mut events, sounds, &motion.listeners);
    }
    for &id in &motion.crushed {
        events
            .messages
            .push((id, ServerMessage::Effect("crushed".into())));
    }
}

type Listeners<'w, 's> = Query<
    'w,
    's,
    (
        &'static Identity,
        &'static PhysicalBody,
        &'static CharacterValues,
    ),
    With<Simulated>,
>;
fn listeners(query: &Listeners<'_, '_>) -> Vec<(PlayerId, Vec3)> {
    let mut listeners: Vec<_> = query
        .iter()
        .filter_map(|(id, body, values)| match id.id {
            BodyId::Player(id) => Some((id, body.body.eye_with_yaw(values.yaw))),
            BodyId::Creature(_) => None,
        })
        .collect();
    listeners.sort_by_key(|(id, _)| *id);
    listeners
}
type PlayerData = (
    Entity,
    &'static Identity,
    &'static PhysicalBody,
    &'static CharacterValues,
    &'static Conditions,
    &'static MotorControl,
    &'static mut Actions,
);
fn players(
    terrain: Res<Terrain>,
    frame: Res<Frame>,
    rules: Res<Rules>,
    mut state: ResMut<reactions::Audio>,
    mut events: ResMut<Events>,
    audience: Listeners,
    mut players: Query<PlayerData, (With<Simulated>, Without<BodyPending>)>,
) {
    let listeners = listeners(&audience);
    let mut ordered: Vec<_> = players
        .iter()
        .filter_map(|(entity, id, ..)| match id.id {
            BodyId::Player(id) => Some((id, entity)),
            BodyId::Creature(_) => None,
        })
        .collect();
    ordered.sort_by_key(|(id, _)| *id);
    for (_, entity) in ordered {
        let Ok((_, _, physical, values, conditions, motor, mut actions)) = players.get_mut(entity)
        else {
            continue;
        };
        let body = &physical.body;
        if motor.0.parent_target.is_some() {
            continue;
        }
        if !actions.footsteps.advance(sc_world::footsteps::Motion {
            velocity: Vec3::from_array(body.velocity),
            standing_velocity: Vec3::from_array(body.standing_velocity),
            ladder: body.motion.ladder.is_some(),
            flying: values.flying,
            slip: body.motion.slip,
            speed: 0.48,
            dt: frame.dt,
        }) {
            continue;
        }
        let position = Vec3::from_array(body.position);
        let material = sc_world::footsteps::material(
            terrain.value((position + Vec3::Y * 0.1).floor().as_ivec3()),
            body.standing,
            body.immersion_depth,
            body.immersion_fluid == Some(18),
            body.motion.ladder,
        );
        let accepted = if material.is_empty() {
            false
        } else {
            let (accepted, sounds) =
                audio(&mut state, rules.seed).footstep(material_audio::Footstep {
                    material,
                    custom: None,
                    wetness: Some(conditions.vitals.wetness),
                    position,
                    loudness: 1.,
                    clock: frame.game_time,
                });
            deliver(&mut events, sounds, &listeners);
            accepted
        };
        actions.footsteps.completed(accepted);
    }
}

pub fn select_model(
    audio: &mut material_audio::State,
    profiles: &models::Profiles,
    step: &models::Footstep,
    clock: f64,
) -> Vec<material_audio::Sound> {
    match step {
        models::Footstep::Step {
            material,
            custom,
            position,
        } => {
            audio
                .footstep(material_audio::Footstep {
                    material,
                    custom: custom.as_deref(),
                    wetness: None,
                    position: Vec3::from_array(*position),
                    loudness: 1.,
                    clock,
                })
                .1
        }
        models::Footstep::Canter { pitch, position } => audio
            .select_paths(
                &profiles.quadrupeds.canter,
                0.75,
                *pitch,
                Vec3::from_array(*position),
                3.,
                clock,
            )
            .into_iter()
            .collect(),
    }
}
fn model_sounds(
    models: Res<models::Events>,
    profiles: Res<models::Profiles>,
    frame: Res<Frame>,
    rules: Res<Rules>,
    mut state: ResMut<reactions::Audio>,
    mut events: ResMut<Events>,
    audience: Listeners,
) {
    // The old boundary stopped before delivering any rig sounds on failure.
    if models.error.is_some() || models.footsteps.is_empty() {
        return;
    }
    let listeners = listeners(&audience);
    for step in &models.footsteps {
        let sounds = select_model(
            audio(&mut state, rules.seed),
            &profiles,
            step,
            frame.game_time,
        );
        deliver(&mut events, sounds, &listeners);
    }
}

#[cfg(test)]
#[path = "footfalls_tests.rs"]
pub(super) mod tests;
