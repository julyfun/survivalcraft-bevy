use super::*;
use sc_world::creature_fear;
fn fixture() -> App {
    let (mut app, _) = crate::simulation::tests::fixture();
    app.world_mut()
        .insert_resource(Catalog::load(std::path::Path::new("assets")).unwrap());
    app.world_mut().insert_resource(Frame {
        game_time: 2.,
        age: 2.,
        ..Default::default()
    });
    app.world_mut().resource_mut::<Rules>().seed = 42;
    app
}
fn creature(app: &mut App, id: u64, name: &str, position: Vec3) -> Entity {
    let defs = &app.world().resource::<Catalog>().creatures;
    let profile = defs.bodies[name];
    let (creature, _) = CreatureBundle::born(CreatureBirth {
        defs,
        id,
        template: name,
        position,
        yaw: 0.,
        duration: 2.,
        seed: 42,
        age: 0.,
        profile,
    })
    .into_record()
    .unwrap();
    let entity = spawn_creature(app.world_mut(), creature).unwrap();
    app.world_mut()
        .resource_mut::<SpatialIndex>()
        .0
        .update(BodyId::Creature(id), position);
    entity
}
fn player(app: &mut App, id: u64, position: Vec3, online: bool) -> Entity {
    let (_, mut actor) = crate::simulation::tests::fixture();
    actor.view.id = id;
    actor.view.position = position.to_array();
    spawn_player(app.world_mut(), actor, online).unwrap()
}
fn queue(app: &mut App, operations: Vec<Operation>) {
    app.world_mut().resource_mut::<Requests>().0 = operations;
    app.world_mut().run_schedule(ReactionStep);
    assert!(app.world().resource::<Events>().error.is_none());
}
fn nav(app: &App, entity: Entity) -> &creature_navigation::State {
    app.world()
        .get::<CreatureBehavior>(entity)
        .unwrap()
        .navigation
        .as_ref()
        .unwrap()
}
fn target(id: BodyId, position: Vec3) -> creature_chase::Body {
    creature_chase::Body {
        id,
        position,
        velocity: Vec3::ZERO,
        min: position,
        max: position + Vec3::ONE,
        eye: position + Vec3::Y,
        rotation: sc_world::creature_motion::Rotation::yaw(0.),
        category: 1,
        player: matches!(id, BodyId::Player(_)),
        added: true,
        health: 1.,
        immersion: 0.,
        parent: None,
        standing: None,
        hash: creature_chase::body_hash(id),
    }
}

#[test]
fn ecs_noise_preserves_original_thresholds_strict_3d_radius_and_body_registration() {
    let mut app = fixture();
    let source = creature(&mut app, 1, "Duck", Vec3::ZERO);
    let bird = creature(&mut app, 2, "Duck", Vec3::X * 2.);
    let boundary = creature(&mut app, 3, "Duck", Vec3::X * 6.);
    let high = creature(&mut app, 4, "Duck", Vec3::Y * 6.01);
    let cow = creature(&mut app, 5, "Cow_Brown", Vec3::X * 2.);
    let cold = creature(&mut app, 6, "Duck", Vec3::X);
    app.world_mut().entity_mut(cold).insert(BodyPending);
    app.world_mut().get_mut::<Life>(bird).unwrap().health = 0.2;
    queue(
        &mut app,
        vec![Operation::Noise {
            source: Some(BodyId::Creature(1)),
            position: Vec3::ZERO,
            loudness: 0.249,
            range: 6.,
        }],
    );
    assert!(nav(&app, bird).fly_escape.is_none());
    queue(
        &mut app,
        vec![Operation::Noise {
            source: Some(BodyId::Creature(1)),
            position: Vec3::ZERO,
            loudness: 0.25,
            range: 6.,
        }],
    );
    assert!(nav(&app, source).fly_escape.is_none());
    assert_eq!(
        nav(&app, bird).fly_escape.as_ref().unwrap().importance,
        300.
    );
    for entity in [boundary, high, cold] {
        assert!(nav(&app, entity).fly_escape.is_none());
    }
    assert!(!nav(&app, cow).fear.as_ref().unwrap().heard);
    queue(
        &mut app,
        vec![Operation::Noise {
            source: None,
            position: Vec3::ZERO,
            loudness: 1.,
            range: 6.,
        }],
    );
    assert!(nav(&app, cow).fear.as_ref().unwrap().heard);
    assert!(app.world().resource::<Events>().sounds.is_empty());
    assert!(app.world().resource::<Audio>().0.is_none());
}

#[test]
fn ecs_attack_recruits_the_herd_before_personal_retaliation_and_keeps_rng_exact() {
    let mut app = fixture();
    let caller = creature(&mut app, 1, "Bull_Brown", Vec3::new(1., 0., 0.));
    let helper = creature(&mut app, 2, "Bull_Brown", Vec3::new(3., 0., 0.));
    let busy = creature(&mut app, 3, "Bull_Brown", Vec3::new(4., 0., 0.));
    let dead = creature(&mut app, 4, "Bull_Brown", Vec3::new(5., 0., 0.));
    let boundary = creature(&mut app, 5, "Bull_Brown", Vec3::new(16., 0., 0.));
    app.world_mut().get_mut::<Life>(dead).unwrap().health = 0.;
    let attacker = target(BodyId::Player(7), Vec3::ZERO);
    let other = target(BodyId::Player(8), Vec3::X * 100.);
    let mut chase = creature_chase::State::new(17);
    chase.attack(&other, 20., 20., true);
    app.world_mut()
        .get_mut::<CreatureBehavior>(busy)
        .unwrap()
        .navigation
        .as_mut()
        .unwrap()
        .chase = Some(chase);
    let mut expected = creature_chase::State::new(42 ^ 1 ^ 0x43484153);
    expected.attack(&attacker, 20., 30., false);
    expected.attacked(
        app.world().resource::<Catalog>().creatures.chase_profile("Bull_Brown").unwrap(),
        &attacker,
    );
    queue(
        &mut app,
        vec![Operation::Attacked {
            creature: 1,
            attacker: attacker.id,
            position: attacker.position,
            frame: Some(attacker),
        }],
    );
    let actual = nav(&app, caller).chase.as_ref().unwrap();
    assert_eq!(
        (
            actual.target,
            actual.range,
            actual.remaining,
            actual.persistent,
            actual.importance,
            actual.random.state()
        ),
        (
            expected.target,
            expected.range,
            expected.remaining,
            expected.persistent,
            expected.importance,
            expected.random.state()
        )
    );
    for entity in [helper, dead] {
        let chase = nav(&app, entity).chase.as_ref().unwrap();
        assert_eq!(
            (chase.target, chase.range, chase.remaining, chase.persistent),
            (Some(BodyId::Player(7)), 20., 30., false)
        );
    }
    assert_eq!(
        nav(&app, busy).chase.as_ref().unwrap().target,
        Some(BodyId::Player(8))
    );
    assert!(nav(&app, boundary).chase.is_none());
    assert!(app.world().resource::<Events>().save);
}

#[test]
fn ecs_attack_without_a_body_frame_keeps_fear_callback_and_does_not_recruit_helpers() {
    let mut app = fixture();
    let cow = creature(&mut app, 9, "Cow_Brown", Vec3::X);
    let bull = creature(&mut app, 10, "Bull_Brown", Vec3::X * 2.);
    let mut expected = creature_fear::State::new(42 ^ 9 ^ 0x46454152);
    expected.attacked(BodyId::Player(3), Vec3::ZERO);
    queue(
        &mut app,
        vec![Operation::Attacked {
            creature: 9,
            attacker: BodyId::Player(3),
            position: Vec3::ZERO,
            frame: None,
        }],
    );
    let actual = nav(&app, cow).fear.as_ref().unwrap();
    assert_eq!(actual.attacker, expected.attacker);
    assert_eq!(actual.forget.to_bits(), expected.forget.to_bits());
    assert_eq!(actual.random.state(), expected.random.state());
    assert!(nav(&app, bull).chase.is_none());
    assert!(!app.world().resource::<Events>().save);
}

#[test]
fn ecs_removed_target_retains_last_geometry_and_does_not_drop_behavior_state() {
    let mut app = fixture();
    let entity = creature(&mut app, 4, "Bull_Brown", Vec3::ZERO);
    let id = BodyId::Player(6);
    let first = target(id, Vec3::X);
    let mut chase = creature_chase::State::new(7);
    chase.attack(&first, 20., 30., false);
    let mut fear = creature_fear::State::new(8);
    fear.attacked(id, first.position);
    {
        let mut behavior = app.world_mut().get_mut::<CreatureBehavior>(entity).unwrap();
        let n = behavior.navigation.as_mut().unwrap();
        n.chase = Some(chase);
        n.fear = Some(fear);
    }
    let last = target(id, Vec3::X * 50.);
    queue(
        &mut app,
        vec![Operation::Removed {
            id,
            last: Some(last),
        }],
    );
    let n = nav(&app, entity);
    let chase = n.chase.as_ref().unwrap();
    assert_eq!(chase.retained_target_position(), Some(Vec3::X * 50.));
    // A rejoined body must not replace the removed target's remembered geometry.
    let mut chase = chase.clone();
    chase.active = true;
    let me = target(BodyId::Creature(4), Vec3::ZERO);
    let rejoined = [target(id, Vec3::X * 3.)];
    let actions = chase.begin_update(
        &creature_chase::Context {
            me: &me,
            bodies: &rejoined,
            time: 2.,
            dt: DT,
            light: 1.,
            mode: 2,
            fixed: true,
            hit_moment: false,
            feed_available: false,
            reach: 5.,
        },
        app.world().resource::<Terrain>(),
    );
    assert_eq!(actions.look, Some(Vec3::X * 50. + Vec3::Y));
    let mut fear = n.fear.as_ref().unwrap().clone();
    fear.active = true;
    fear.running = true;
    let mut path = sc_world::creature_path::DirectPath::default();
    path.target.point = Some(Vec3::X * 100.);
    fear.update(
        app.world().resource::<Terrain>(),
        &mut path,
        &creature_fear::Context {
            position: Vec3::ZERO,
            health: 1.,
            change: 0.,
            dt: DT,
            attacker: Some(creature_fear::Attacker {
                position: Vec3::X,
                added: true,
                health: 1.,
            }),
            herd: None,
        },
    );
    assert_eq!(fear.attacker, None);
}

#[test]
fn ecs_food_events_preserve_diet_distance_and_original_candidate_slot_reuse_order() {
    let mut app = fixture();
    let cow = creature(&mut app, 1, "Cow_Brown", Vec3::ZERO);
    let boundary = creature(&mut app, 2, "Cow_Brown", Vec3::X * 16.);
    let fish = creature(&mut app, 3, "Bass_Freshwater", Vec3::ZERO);
    app.world_mut()
        .get_mut::<CreatureProjection>(cow)
        .unwrap()
        .0
        .position = [500., 0., 0.];
    let add = |id, value| pickables::Event::Added {
        id,
        value,
        position: [0., 0., 0.],
    };
    queue(
        &mut app,
        vec![Operation::Food(vec![
            add(1, 174),
            add(2, 174),
            pickables::Event::Removed(1),
            add(3, 174),
            add(4, 2),
        ])],
    );
    let eater = nav(&app, cow).eating.as_ref().unwrap();
    assert_eq!(eater.cache.ids().collect::<Vec<_>>(), [3, 2]);
    assert_eq!(eater.current, Some(3));
    assert_eq!(
        eater.random.state(),
        sc_core::noise::Random::new(42 ^ 1 ^ 0x45415450).state()
    );
    assert!(
        nav(&app, boundary)
            .eating
            .as_ref()
            .unwrap()
            .cache
            .ids()
            .next()
            .is_none()
    );
    assert!(nav(&app, fish).eating.is_none());
    assert!(!app.world().resource::<Events>().save);
}

#[test]
fn ecs_voice_selection_and_listener_records_match_original_shared_audio_rng_and_cooldown() {
    let mut app = fixture();
    let cow = creature(&mut app, 9, "Cow_Brown", Vec3::new(3., 4., 5.));
    player(&mut app, 1, Vec3::new(3., 4., 5.), true);
    player(&mut app, 2, Vec3::new(123., 4., 5.), true);
    player(&mut app, 3, Vec3::ZERO, false);
    let mut voice = None;
    let mut audio = material_audio::State::new(42 ^ 0x534d5049, 42 ^ 0x534d434c);
    for _ in 0..2 {
        let expected = select_voice(
            &app.world().resource::<Catalog>().creatures,
            &mut voice,
            42 ^ 9 ^ 0x564f4943,
            "Cow_Brown",
            VoiceCall::Pain,
            2.,
        )
        .and_then(|(directory, pitch, minimum)| {
            audio.select_paths(
                &app.world().resource::<Catalog>().creatures.fear_directories[&directory],
                1.,
                pitch,
                Vec3::new(3., 4., 5.),
                minimum,
                2.,
            )
        });
        queue(
            &mut app,
            vec![Operation::Voice {
                creature: 9,
                call: VoiceCall::Pain,
            }],
        );
        let events = app.world().resource::<Events>();
        assert!(!events.save);
        let expected: Vec<_> = expected
            .into_iter()
            .flat_map(|sound| {
                [
                    (
                        1,
                        sound.for_listeners_with_delay(
                            std::iter::once(Vec3::new(3., 4., 5.)),
                            false,
                        ),
                    ),
                    (
                        2,
                        sound.for_listeners_with_delay(
                            std::iter::once(Vec3::new(123., 4., 5.)),
                            false,
                        ),
                    ),
                ]
            })
            .collect();
        assert_eq!(events.sounds, expected);
        assert_eq!(
            nav(&app, cow).voice.as_ref().unwrap().random.state(),
            voice.as_ref().unwrap().random.state()
        );
        assert_eq!(
            serde_json::to_value(app.world().resource::<Audio>().0.as_ref().unwrap()).unwrap(),
            serde_json::to_value(&audio).unwrap()
        );
    }
}

#[test]
fn ecs_wings_and_plain_tones_share_audio_stream_but_keep_original_distance_delay_policy() {
    let mut app = fixture();
    let at = Vec3::X * 120.;
    player(&mut app, 1, at, true);
    let tone = select_voice(
        &app.world().resource::<Catalog>().creatures,
        &mut None,
        5,
        "Cow_Brown",
        VoiceCall::Pain,
        2.,
    )
    .unwrap();
    let mut audio = material_audio::State::new(42 ^ 0x534d5049, 42 ^ 0x534d434c);
    let wings = audio
        .select_paths(
            &app.world().resource::<Catalog>().creatures.escape_wings,
            0.8,
            0.1,
            Vec3::ZERO,
            3.,
            2.,
        )
        .unwrap();
    let plain = audio
        .select_paths(
            &app.world().resource::<Catalog>().creatures.fear_directories[&tone.0],
            1.,
            tone.1,
            Vec3::ZERO,
            tone.2,
            2.,
        )
        .unwrap();
    queue(
        &mut app,
        vec![
            Operation::Wings {
                position: Vec3::ZERO,
                pitch: 0.1,
            },
            Operation::Tone {
                tone: Some(tone),
                position: Vec3::ZERO,
            },
        ],
    );
    assert_eq!(
        app.world().resource::<Events>().sounds,
        vec![
            (1, wings.for_listeners_with_delay(std::iter::once(at), true)),
            (
                1,
                plain.for_listeners_with_delay(std::iter::once(at), false)
            ),
        ]
    );
    assert_eq!(
        serde_json::to_value(app.world().resource::<Audio>().0.as_ref().unwrap()).unwrap(),
        serde_json::to_value(audio).unwrap()
    );
}

#[test]
fn ecs_invalid_noise_does_not_mutate_behavior_or_advance_the_audio_stream() {
    let mut app = fixture();
    let bird = creature(&mut app, 1, "Duck", Vec3::ZERO);
    app.world_mut()
        .resource_mut::<Requests>()
        .0
        .push(Operation::Noise {
            source: None,
            position: Vec3::ZERO,
            loudness: 1.,
            range: f32::NAN,
        });
    app.world_mut().run_schedule(ReactionStep);
    assert!(app.world().resource::<Events>().error.is_some());
    assert!(nav(&app, bird).fly_escape.is_none());
    assert!(app.world().resource::<Audio>().0.is_none());
    assert!(app.world().resource::<Requests>().0.is_empty());
}

#[test]
fn reaction_adapter_preserves_resident_order_uninitialized_bodies_and_shared_audio_storage() {
    let mut app = fixture();
    let cold = creature(&mut app, 8, "Cow_Brown", Vec3::ZERO);
    creature(&mut app, 2, "Bull_Brown", Vec3::X);
    app.world_mut().entity_mut(cold).insert(BodyPending);
    let (mut first, _) = take_creature(app.world_mut(), 8).unwrap();
    first.body = None;
    let (second, _) = take_creature(app.world_mut(), 2).unwrap();
    let spatial = std::mem::take(&mut app.world_mut().resource_mut::<SpatialIndex>().0);
    let mut authority = AuthorityWorld::new().unwrap();
    authority.restore_body_space(spatial).unwrap();
    let out = authority
        .reactions(
            Frame {
                game_time: 2.,
                age: 2.,
                ..Default::default()
            },
            Rules {
                seed: 42,
                ..Default::default()
            },
            Batch {
                operations: vec![Operation::Voice {
                    creature: 8,
                    call: VoiceCall::Pain,
                }],
                creatures: vec![first, second].into(),
                audience: BTreeMap::from([(4, Vec3::ZERO)]),
            },
        )
        .unwrap();
    assert!(out.events.error.is_none());
    assert_eq!(
        out.creatures.iter().map(|c| c.view.id).collect::<Vec<_>>(),
        [8, 2]
    );
    assert!(out.creatures[0].body.is_none());
    assert!(
        out.creatures[0]
            .navigation
            .as_ref()
            .unwrap()
            .voice
            .is_some()
    );
    assert!(matches!(
        authority.outbox().as_slice(),
        [(4, sc_world::protocol::ServerMessage::MaterialSound(_))]
    ));
    assert!(authority.world.resource::<Audio>().0.is_some());
    assert!(authority.world.resource::<Audience>().0.is_none());
    assert!(
        authority
            .world
            .resource::<Identities>()
            .creatures
            .is_empty()
    );
}
