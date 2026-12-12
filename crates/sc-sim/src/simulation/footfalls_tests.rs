use super::*;

fn legacy_audio(
    state: &mut Option<material_audio::State>,
    seed: u32,
) -> &mut material_audio::State {
    state.get_or_insert_with(|| material_audio::State::new(seed ^ 0x534d5049, seed ^ 0x534d434c))
}
fn legacy_deliver(
    events: &mut Events,
    sounds: Vec<material_audio::Sound>,
    audience: &[(PlayerId, Vec3)],
) {
    for sound in sounds {
        for &(id, at) in audience {
            events.messages.push((
                id,
                ServerMessage::MaterialSound(sound.for_listeners(std::iter::once(at))),
            ));
        }
    }
}
fn old_listeners(world: &mut World) -> Vec<(PlayerId, Vec3)> {
    let mut rows: Vec<_> = world
        .query_filtered::<(&Identity, &PlayerProjection), With<Simulated>>()
        .iter(world)
        .filter_map(|(id, p)| match id.id {
            BodyId::Player(id) => Some((id, Vec3::from_array(p.0.position))),
            _ => None,
        })
        .collect();
    rows.sort_by_key(|(id, _)| *id);
    rows
}

// Independent copies of the removed native audio boundary, for differential
// tests. Gameplay and audio kernels remain the real production algorithms.
pub(in crate::simulation) fn legacy_before_models(world: &mut World) {
    let seed = world.resource::<Rules>().seed;
    let clock = world.resource::<Frame>().game_time;
    let dt = world.resource::<Frame>().dt;
    let mut audio = world.resource_mut::<reactions::Audio>().0.take();
    let mut events = Events::default();
    let motion = world.resource::<motion::Events>();
    for step in &motion.footsteps {
        let (_, sounds) = legacy_audio(&mut audio, seed).footstep(material_audio::Footstep {
            material: step.material,
            custom: step.custom.as_deref(),
            wetness: step.wetness,
            position: step.position,
            loudness: step.loudness,
            clock,
        });
        events.save = true;
        legacy_deliver(&mut events, sounds, &motion.listeners);
    }
    events.messages.extend(
        motion
            .crushed
            .iter()
            .map(|&id| (id, ServerMessage::Effect("crushed".into()))),
    );
    let audience = old_listeners(world);
    for &(id, _) in &audience {
        let (mut actor, _) = take_player(world, id).unwrap();
        let body = actor.body.as_ref().unwrap();
        if actor.footsteps.advance(sc_world::footsteps::Motion {
            velocity: Vec3::from_array(body.velocity),
            standing_velocity: Vec3::from_array(body.standing_velocity),
            ladder: body.motion.ladder.is_some(),
            flying: actor.view.flying,
            slip: body.motion.slip,
            speed: 0.48,
            dt,
        }) {
            let position = Vec3::from_array(body.position);
            let material = sc_world::footsteps::material(
                world
                    .resource::<Terrain>()
                    .value((position + Vec3::Y * 0.1).floor().as_ivec3()),
                body.standing,
                body.immersion_depth,
                body.immersion_fluid == Some(18),
                body.motion.ladder,
            );
            let accepted = if material.is_empty() {
                false
            } else {
                let (accepted, sounds) =
                    legacy_audio(&mut audio, seed).footstep(material_audio::Footstep {
                        material,
                        custom: None,
                        wetness: Some(actor.vitals.wetness),
                        position,
                        loudness: 1.,
                        clock,
                    });
                events.save = true;
                legacy_deliver(&mut events, sounds, &audience);
                accepted
            };
            actor.footsteps.completed(accepted);
        }
        spawn_player(world, actor, true).unwrap();
    }
    world.resource_mut::<reactions::Audio>().0 = audio;
    *world.resource_mut::<Events>() = events;
}
pub(in crate::simulation) fn legacy_after_models(world: &mut World) {
    if world.resource::<models::Events>().error.is_some() {
        return;
    }
    let seed = world.resource::<Rules>().seed;
    let clock = world.resource::<Frame>().game_time;
    let audience = old_listeners(world);
    let mut state = world.resource_mut::<reactions::Audio>().0.take();
    let mut events = std::mem::take(&mut *world.resource_mut::<Events>());
    for step in &world.resource::<models::Events>().footsteps {
        let audio = legacy_audio(&mut state, seed);
        let sounds = match step {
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
                    &world.resource::<models::Profiles>().quadrupeds.canter,
                    0.75,
                    *pitch,
                    Vec3::from_array(*position),
                    3.,
                    clock,
                )
                .into_iter()
                .collect(),
        };
        events.save = true;
        legacy_deliver(&mut events, sounds, &audience);
    }
    world.resource_mut::<reactions::Audio>().0 = state;
    *world.resource_mut::<Events>() = events;
}

#[test]
fn player_and_drive_footsteps_keep_distinct_listener_frames_and_shared_random_order() {
    let (mut app, mut actor) = crate::simulation::tests::fixture();
    actor.view.position = [10., 65. + sc_world::locomotion::EYE, 0.5];
    actor.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
        actor.view.position,
    )));
    let body = actor.body.as_mut().unwrap();
    body.velocity = [8., 0., 0.];
    body.standing = Some(2);
    actor.footsteps.phase = 0.9;
    actor.vitals.wetness = 0.8;
    let position = Vec3::from_array(body.position);
    let at = body.eye_with_yaw(actor.view.yaw);
    let mut other = actor.clone();
    other.view.id = 2;
    other.view.position[0] += 5.;
    other.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
        other.view.position,
    )));
    other.footsteps.phase = 0.;
    let other_at = other.body.as_ref().unwrap().eye_with_yaw(other.view.yaw);
    let mut offline = actor.clone();
    offline.view.id = 3;
    let first = spawn_player(app.world_mut(), actor, true).unwrap();
    spawn_player(app.world_mut(), other, true).unwrap();
    let cold = spawn_player(app.world_mut(), offline, false).unwrap();
    app.world_mut()
        .get_mut::<PlayerProjection>(first)
        .unwrap()
        .0
        .position = [9999.; 3];
    app.world_mut().resource_mut::<Frame>().dt = 0.1;
    app.world_mut().resource_mut::<Frame>().game_time = 5.;
    app.world_mut().resource_mut::<Rules>().seed = 42;
    let before = vec![(1, at - Vec3::X * 9.), (2, other_at - Vec3::X * 9.)];
    let motion = &mut *app.world_mut().resource_mut::<motion::Events>();
    motion.listeners = before.clone();
    motion.footsteps.push(motion::Footstep {
        material: "Dirt",
        custom: None,
        wetness: None,
        position,
        loudness: 1.,
    });
    motion.crushed.push(1);
    let mut expected = material_audio::State::new(42 ^ 0x534d5049, 42 ^ 0x534d434c);
    let mut events = Events::default();
    let sounds = expected
        .footstep(material_audio::Footstep {
            material: "Dirt",
            custom: None,
            wetness: None,
            position,
            loudness: 1.,
            clock: 5.,
        })
        .1;
    assert!(!sounds.is_empty());
    legacy_deliver(&mut events, sounds, &before);
    events
        .messages
        .push((1, ServerMessage::Effect("crushed".into())));
    let material = sc_world::footsteps::material(
        app.world()
            .resource::<Terrain>()
            .value((position + Vec3::Y * 0.1).floor().as_ivec3()),
        Some(2),
        0.,
        false,
        None,
    );
    let sounds = expected
        .footstep(material_audio::Footstep {
            material,
            custom: None,
            wetness: Some(0.8),
            position,
            loudness: 1.,
            clock: 5.,
        })
        .1;
    assert!(!sounds.is_empty());
    legacy_deliver(&mut events, sounds, &[(1, at), (2, other_at)]);
    app.world_mut().run_schedule(FootfallStep);
    let actual = app.world().resource::<Events>();
    assert_eq!(
        serde_json::to_value(&actual.messages).unwrap(),
        serde_json::to_value(&events.messages).unwrap()
    );
    assert!(actual.save);
    assert_eq!(
        serde_json::to_value(&app.world().resource::<reactions::Audio>().0).unwrap(),
        serde_json::to_value(Some(expected)).unwrap()
    );
    assert_eq!(
        app.world().get::<Actions>(cold).unwrap().footsteps.phase,
        0.9
    );
    assert!(app.world().get::<Actions>(first).unwrap().footsteps.phase > 1.);
}

#[test]
fn an_unresolved_surface_resets_player_cycle_without_creating_audio_or_saving() {
    let (mut app, mut actor) = crate::simulation::tests::fixture();
    actor.footsteps.phase = 0.9;
    actor.body.as_mut().unwrap().velocity = [8., 0., 0.];
    actor.body.as_mut().unwrap().standing = None;
    let player = spawn_player(app.world_mut(), actor, true).unwrap();
    app.world_mut().resource_mut::<Frame>().dt = 0.1;
    app.world_mut().run_schedule(FootfallStep);
    assert_eq!(
        app.world().get::<Actions>(player).unwrap().footsteps.phase,
        0.
    );
    assert!(app.world().resource::<reactions::Audio>().0.is_none());
    let events = app.world().resource::<Events>();
    assert!(events.messages.is_empty() && !events.save);
}

#[test]
fn failed_model_update_does_not_draw_audio_or_deliver_partial_steps() {
    let (mut app, _) = crate::simulation::tests::fixture();
    app.world_mut().resource_mut::<models::Events>().error = Some("invalid rig".into());
    app.world_mut()
        .resource_mut::<models::Events>()
        .footsteps
        .push(models::Footstep::Canter {
            pitch: 0.,
            position: [0., 65., 0.],
        });
    app.world_mut().run_schedule(ModelSoundStep);
    assert!(app.world().resource::<reactions::Audio>().0.is_none());
    let events = app.world().resource::<Events>();
    assert!(events.messages.is_empty() && !events.save);
}
