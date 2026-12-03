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

// Isolated component-test harness; production ownership uses ActorsStep.
#[cfg(test)]
pub struct Batch {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
}
#[cfg(test)]
pub struct Output {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub events: Events,
}
#[cfg(test)]
pub struct Environment<'a> {
    pub terrain: &'a mut Terrain,
    pub catalog: &'a mut Catalog,
    pub fluids: &'a mut Fluids,
    pub space: &'a mut BodySpace,
}

pub fn configure(app: &mut App) {
    app.init_resource::<Events>()
        .init_schedule(MotionStep)
        .add_systems(
            MotionStep,
            (
                clear_body_events,
                drive_players,
                collect_navigation_bodies,
                drive_creatures,
                capture_footfalls,
                register_bodies,
                integrate_bodies,
                record_body_contacts,
                collect_outcomes,
                project_motion_players,
                project_creatures,
                contacts::react,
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
            (record_body_contacts, collect_outcomes)
                .chain()
                .in_set(Phase::Act),
        )
        .add_systems(
            actors::ActorsStep,
            (project_motion_players, project_creatures)
                .chain()
                .in_set(Phase::Project),
        )
        .add_systems(actors::ActorsStep, contacts::react.in_set(Phase::Contacts));
}

fn project_motion_players(
    mut players: Query<
        (
            &PhysicalBody,
            &mut CharacterValues,
            &mut entities::PlayerProjection,
        ),
        With<Simulated>,
    >,
) {
    for (physical, mut values, mut projection) in &mut players {
        if physical.body.target_crouch > 0. {
            values.flying = false;
        }
        projection.0.position = physical.body.eye_with_yaw(values.yaw).to_array();
        projection.0.crouch = physical.body.crouch;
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
        let material = crate::footsteps::material(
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

#[cfg(test)]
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
        let Environment {
            terrain,
            catalog,
            fluids,
            space,
        } = environment;
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(fluids, &mut self.world.resource_mut::<FluidState>().0);
        std::mem::swap(space, &mut self.world.resource_mut::<SpatialIndex>().0);
        self.world.insert_resource(frame);
        self.world.insert_resource(rules);
        self.world.run_schedule(MotionStep);
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(fluids, &mut self.world.resource_mut::<FluidState>().0);
        std::mem::swap(space, &mut self.world.resource_mut::<SpatialIndex>().0);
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
