//! Locomotion and body integration share the same authoritative entities.
use super::*;

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct MotionStep;

pub struct Footstep {
    pub material: &'static str,
    pub custom: Option<String>,
    pub wetness: Option<f32>,
    pub position: Vec3,
    pub loudness: f32,
}

#[derive(Resource, Default)]
pub struct Events {
    pub footsteps: Vec<Footstep>,
    /// Drive sounds use the listeners' pre-integration positions.
    pub listeners: Vec<(PlayerId, Vec3)>,
    pub contacts: Vec<(BodyId, BodyId)>,
    pub crushed: Vec<PlayerId>,
}

impl AuthorityWorld {
    pub fn clear_body_contacts(&mut self) {
        self.world.resource_mut::<Events>().contacts.clear();
    }
    pub fn body_contacts(&self) -> &[(BodyId, BodyId)] {
        &self.world.resource::<Events>().contacts
    }
}

// Isolated component-test harness; production ownership uses ActorsStep.
pub struct Batch {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
}
pub struct Output {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub events: Events,
}
pub struct Environment<'a> {
    pub fluids: &'a mut Fluids,
}

pub fn configure(app: &mut App) {
    app.init_resource::<Events>()
        .init_schedule(MotionStep)
        .add_systems(
            MotionStep,
            (
                clear_body_events,
                riding::advance,
                drive_players,
                collect_navigation_bodies,
                drive_creatures,
                boat::drive,
                capture_footfalls,
                register_bodies,
                integrate_bodies,
                (
                    record_body_contacts,
                    collect_outcomes,
                    project_motion_players,
                    project_creatures,
                ),
                apply_terrain_injury,
                contacts::react,
                riding::project,
            )
                .chain(),
        )
        .add_systems(
            actors::ActorsStep,
            (
                clear_body_events,
                drive_players,
                collect_navigation_bodies,
                drive_creatures,
                boat::drive,
                capture_footfalls,
            )
                .chain()
                .in_set(Phase::Drive),
        )
        .add_systems(actors::ActorsStep, register_bodies.in_set(Phase::Spatial))
        .add_systems(
            actors::ActorsStep,
            integrate_bodies.in_set(Phase::Integrate),
        )
        .add_systems(
            actors::ActorsStep,
            (
                record_body_contacts,
                collect_outcomes,
                project_motion_players,
                project_creatures,
            )
                .in_set(Phase::Readback),
        )
        .add_systems(
            actors::ActorsStep,
            (apply_terrain_injury, contacts::react)
                .chain()
                .in_set(Phase::Contacts),
        );
}

type PlayerMotionData = (
    &'static PhysicalBody,
    &'static mut CharacterValues,
    &'static Life,
    &'static Conditions,
    &'static IntegrationResult,
    &'static MotorControl,
    &'static mut entities::Controller,
    &'static mut entities::PlayerProjection,
);

fn project_motion_players(
    frame: Res<Frame>,
    rules: Res<Rules>,
    mut players: Query<PlayerMotionData, With<Simulated>>,
) {
    let predictable_step = (frame.dt - sc_world::protocol::DT).abs() < 1e-4;
    let mode = sc_world::world_rules::Mode::ALL[usize::from(rules.mode)];
    for (physical, mut values, life, conditions, result, motor, mut controller, mut projection) in
        &mut players
    {
        if physical.body.target_crouch > 0. {
            values.flying = false;
        }
        projection.0.position = physical.body.eye_with_yaw(values.yaw).to_array();
        projection.0.crouch = physical.body.crouch;
        let flying = values.flying;
        let level = values.level;
        let stats = &mut values.statistics;
        stats.highest_level = stats.highest_level.max(level);
        let body = &physical.body;
        if life.health > 0. && body.stun_time <= 0. {
            let delta = Vec3::from_array(body.position) - Vec3::from_array(result.initial);
            let distance = f64::from(delta.length().min(25. * frame.dt));
            stats.distance += distance;
            let traveled = if motor.0.parent_target.is_some() {
                &mut stats.ridden
            } else if body.motion.ladder.is_some() {
                &mut stats.climbed
            } else if flying {
                &mut stats.flown
            } else if physical.grounded {
                &mut stats.walked
            } else if body.immersion_factor > 0. {
                &mut stats.swum
            } else {
                &mut stats.fallen
            };
            *traveled += distance;
            let altitude = body.position[1];
            let [low, high] = stats.altitude.get_or_insert([altitude; 2]);
            *low = low.min(altitude);
            *high = high.max(altitude);
            stats.deepest_dive = stats.deepest_dive.max(body.immersion_depth);
            stats.easiest_mode = Some(stats.easiest_mode.map_or(mode, |previous| previous.min(mode)));
        }
        if !controller.input.active || life.health <= 0. || conditions.sleep_blocked() {
            controller.simulated_frame = 0;
            controller.consumed_input_frame = 0;
        } else if predictable_step && controller.input.prediction_frame > 0 {
            controller.simulated_frame = if controller.simulated_frame == 0
                || controller.input.prediction_frame > controller.simulated_frame.saturating_add(16)
            {
                controller.input.prediction_frame
            } else {
                controller.simulated_frame.saturating_add(1)
            };
            controller.consumed_input_frame = controller.input.prediction_frame;
        }
    }
}

type SoundData = (
    &'static PhysicalBody,
    Option<&'static Conditions>,
    Option<&'static entities::CreatureIdentity>,
);

pub(super) fn capture_footfalls(
    terrain: Res<Terrain>,
    profiles: Res<models::Profiles>,
    identities: Res<entities::Identities>,
    body_events: Res<BodyEvents>,
    bodies: Query<SoundData, With<Simulated>>,
    players: Query<(&Identity, &entities::PlayerProjection), With<Simulated>>,
    mut events: ResMut<Events>,
) {
    *events = Events::default();
    events.listeners = players
        .iter()
        .filter_map(|(identity, projection)| match identity.id {
            BodyId::Player(id) => Some((id, Vec3::from_array(projection.0.position))),
            BodyId::Creature(_) => None,
        })
        .collect();
    events.listeners.sort_by_key(|(id, _)| *id);
    // Preserve player-before-creature selection and each body's footfall order.
    let mut ordered: Vec<_> = body_events.footfalls.iter().collect();
    ordered.sort_by_key(|(id, _)| *id);
    for &(id, ref footfall) in ordered {
        let entity = match id {
            BodyId::Player(id) => identities.players.get(&id),
            BodyId::Creature(id) => identities.creatures.get(&id),
        };
        let Some(&entity) = entity else { continue };
        let Ok((physical, conditions, creature)) = bodies.get(entity) else {
            continue;
        };
        let body = &physical.body;
        let position = Vec3::from_array(body.position);
        let ladder = if creature.is_some() {
            body.motion.ladder
        } else {
            footfall.ladder
        };
        let material = sc_world::footsteps::material(
            terrain.value((position + Vec3::Y * 0.1).floor().as_ivec3()),
            body.standing,
            body.immersion_depth,
            body.immersion_fluid == Some(18),
            ladder,
        );
        if material.is_empty() {
            continue;
        }
        let custom = creature
            .and_then(|c| profiles.quadrupeds.profiles.get(&c.model))
            .and_then(|p| p.custom.get(material))
            .cloned();
        events.footsteps.push(Footstep {
            material,
            custom,
            wetness: conditions.map(|c| c.vitals.wetness),
            position,
            loudness: footfall.loudness,
        });
    }
}

pub(super) fn collect_outcomes(
    bodies: Query<(&Identity, &IntegrationResult), With<Simulated>>,
    mut events: ResMut<Events>,
) {
    let mut ordered: Vec<_> = bodies.iter().collect();
    ordered.sort_by_key(|(identity, _)| identity.id);
    for (identity, result) in ordered {
        events.contacts.extend(
            result
                .outcome
                .contacts
                .iter()
                .map(|&other| (identity.id, other)),
        );
        if result.outcome.crushed_sound
            && let BodyId::Player(id) = identity.id
        {
            events.crushed.push(id);
        }
    }
}

fn apply_terrain_injury(
    frame: Res<Frame>,
    rules: Res<Rules>,
    mut bodies: Query<
        (
            &Identity,
            &IntegrationResult,
            &mut Life,
            &mut entities::SpikeContact,
        ),
        With<Simulated>,
    >,
) {
    for (identity, result, mut health, mut spike) in &mut bodies {
        let invulnerable = matches!(identity.id, BodyId::Player(_)) && !rules.survival;
        if result.outcome.cactus_impact > 0. {
            life::injure(
                &mut health,
                0.01 * result.outcome.cactus_impact,
                invulnerable,
                false,
                "Spiked by cactus",
            );
        }
        if result.outcome.spike_contact && frame.game_time - spike.0 > 1. {
            spike.0 = frame.game_time;
            life::injure(&mut health, 0.1, invulnerable, false, "Spiked by a trap");
        }
    }
}

impl AuthorityWorld {
    pub fn motion(
        &mut self,
        environment: Environment<'_>,
        rules: Rules,
        frame: Frame,
        batch: Batch,
    ) -> Result<Output, String> {
        let player_ids: Vec<_> = batch.players.keys().copied().collect();
        for actor in batch.players.into_values() {
            entities::spawn_player(&mut self.world, actor, true)?;
        }
        let Environment { fluids } = environment;
        std::mem::swap(fluids, &mut self.world.resource_mut::<FluidState>().0);
        self.world.insert_resource(frame);
        self.world.insert_resource(rules);
        self.world.run_schedule(MotionStep);
        std::mem::swap(fluids, &mut self.world.resource_mut::<FluidState>().0);
        let mut players = BTreeMap::new();
        for id in player_ids {
            let (actor, _) = entities::take_player(&mut self.world, id)?;
            players.insert(id, actor);
        }
        Ok(Output {
            players,
            events: std::mem::take(&mut *self.world.resource_mut::<Events>()),
        })
    }
}

#[cfg(test)]
#[test]
fn spike_injuries_are_directional_and_wait_more_than_one_second() {
    let mut terrain = Terrain::new(42, true);
    let block = IVec3::new(0, 70, 0);
    terrain.edit(block, 86);
    let mut falling =
        sc_world::locomotion::Body::from_eye(Vec3::new(0.5, 71. + sc_world::locomotion::EYE, 0.5));
    falling.velocity[1] = -8.;
    let outcome = falling.integrate(
        &terrain,
        &Control::default(),
        0.1,
        &mut [],
        &mut Fluids::default(),
        2.,
    );
    assert!(outcome.spike_contact);
    terrain.edit(block, 86 | (1 << 14));
    let mut falling =
        sc_world::locomotion::Body::from_eye(Vec3::new(0.5, 70.5 + sc_world::locomotion::EYE, 0.5));
    falling.velocity[1] = -8.;
    assert!(
        !falling
            .integrate(
                &terrain,
                &Control::default(),
                0.1,
                &mut [],
                &mut Fluids::default(),
                2.
            )
            .spike_contact
    );

    let (mut app, player) = super::tests::fixture();
    let body = entities::spawn_player(app.world_mut(), player, true).unwrap();
    app.add_systems(Update, apply_terrain_injury);
    app.world_mut().entity_mut(body).insert(IntegrationResult {
        outcome,
        ..default()
    });
    for (time, health) in [(2., 0.9), (2.5, 0.9), (3., 0.9), (3.01, 0.8)] {
        app.world_mut().resource_mut::<Frame>().game_time = time;
        app.update();
        assert!((app.world().get::<Life>(body).unwrap().health - health).abs() < 0.0001);
    }
}
