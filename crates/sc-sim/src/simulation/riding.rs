use super::{entities::*, *};
use sc_world::riding::{Phase as RidePhase, RidingView, score_mount};

#[derive(Component)]
pub struct Rider(pub RidingView);

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Mounts<'w, 's> {
    ids: Res<'w, Identities>,
    space: Res<'w, SpatialIndex>,
    profiles: Res<'w, sc_world::riding::Profiles>,
    creatures: Query<
        'w,
        's,
        (
            &'static CreatureIdentity,
            &'static CreatureFacing,
            &'static PhysicalBody,
            &'static Life,
        ),
        Without<BodyPending>,
    >,
}

impl Mounts<'_, '_> {
    fn get(&self, id: u64) -> Option<(&PhysicalBody, f32, Vec3)> {
        let entity = *self.ids.creatures.get(&id)?;
        let (kind, facing, body, life) = self.creatures.get(entity).ok()?;
        let mount = self.profiles.mounts.get(&kind.model)?;
        (life.health > 0.).then(|| (body, facing.0, Vec3::from_array(mount.mount_offset)))
    }

    fn best(
        &self,
        physical: &PhysicalBody,
        yaw: f32,
        pitch: f32,
        occupied: &BTreeSet<u64>,
    ) -> Option<u64> {
        let body = &physical.body;
        let position = Vec3::from_array(body.position);
        let eye = body.eye_with_yaw(yaw);
        let forward = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.) * Vec3::NEG_Z;
        self.space
            .0
            .nearby(position)
            .into_iter()
            .filter_map(|id| {
                let BodyId::Creature(id) = id else {
                    return None;
                };
                if occupied.contains(&id) {
                    return None;
                }
                let (physical, yaw, offset) = self.get(id)?;
                let body = &physical.body;
                let score = score_mount(
                    position,
                    eye,
                    forward,
                    Vec3::from_array(body.position),
                    Vec3::from_array(body.velocity),
                    yaw,
                    offset,
                )?;
                Some((id, score))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
            .map(|(id, _)| id)
    }
}

type Player = (
    &'static PhysicalBody,
    &'static Life,
    &'static Conditions,
    &'static Controller,
    Option<&'static mut Rider>,
);

pub(super) fn advance(
    mut commands: Commands,
    frame: Res<Frame>,
    mounts: Mounts,
    mut players: Query<Player, With<Simulated>>,
) {
    let requested = |controller: &Controller, conditions: &Conditions| {
        controller.input.toggle_mount
            && controller.active(frame.tick)
            && !conditions.sleep_blocked()
    };
    let mut occupied = BTreeSet::new();
    for &entity in mounts.ids.players.values() {
        let Ok((_, life, conditions, controller, Some(mut rider))) = players.get_mut(entity) else {
            continue;
        };
        let ride = &mut rider.0;
        if life.health <= 0.
            || mounts.get(ride.mount).is_none()
            || ride.phase == RidePhase::Dismounting
        {
            commands.entity(entity).remove::<Rider>();
            continue;
        }
        occupied.insert(ride.mount);
        ride.phase = if ride.phase == RidePhase::Riding && requested(controller, conditions) {
            RidePhase::Dismounting
        } else {
            RidePhase::Riding
        };
    }
    // The identity map orders simultaneous claims by player ID.
    for &entity in mounts.ids.players.values() {
        let Ok((body, life, conditions, controller, None)) = players.get(entity) else {
            continue;
        };
        let input = &controller.input;
        if requested(controller, conditions)
            && life.health > 0.
            && let Some(mount) = mounts.best(body, input.yaw, input.pitch, &occupied)
        {
            occupied.insert(mount);
            commands.entity(entity).insert(Rider(RidingView {
                mount,
                phase: RidePhase::Mounting,
            }));
        }
    }
}

type Projection = (
    Entity,
    &'static PhysicalBody,
    &'static CharacterValues,
    &'static Life,
    &'static Conditions,
    Option<&'static Rider>,
    &'static mut PlayerProjection,
);

pub(super) fn project(
    mut commands: Commands,
    mounts: Mounts,
    mut players: Query<Projection, With<Simulated>>,
) {
    let mut occupied = BTreeSet::new();
    for (entity, _, _, life, _, rider, mut projection) in &mut players {
        projection.0.riding = rider.and_then(|r| {
            if life.health > 0. && mounts.get(r.0.mount).is_some() {
                occupied.insert(r.0.mount);
                Some(r.0)
            } else {
                commands.entity(entity).remove::<Rider>();
                None
            }
        });
    }
    for (_, body, values, life, conditions, _, mut projection) in &mut players {
        projection.0.can_mount = projection.0.riding.is_none()
            && life.health > 0.
            && !conditions.sleep_blocked()
            && mounts
                .best(body, values.yaw, values.pitch, &occupied)
                .is_some();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(count: u64) -> (App, Entity) {
        let (mut app, mut actor) = crate::simulation::tests::fixture();
        let world = app.world_mut();
        world.resource_mut::<Rules>().survival = false;
        actor.input.active = true;
        actor.view.flying = true;
        for id in (1..=count).rev() {
            actor.view.id = id;
            actor.body.as_mut().unwrap().position[0] = id as f32 - 1.;
            spawn_player(world, actor.clone(), true).unwrap();
        }
        world.insert_resource(Catalog::load(std::path::Path::new("assets")).unwrap());
        let id = residents::spawn_from_template(
            world,
            42,
            "Horse_Bay_Saddled",
            Vec3::new(0.5, 65., -1.),
            0.,
            0.,
        )
        .unwrap();
        let mount = world.resource::<Identities>().creatures[&id];
        (app, mount)
    }

    fn step(world: &mut World, toggle: bool) {
        for mut controller in world.query::<&mut Controller>().iter_mut(world) {
            controller.input.toggle_mount = toggle;
        }
        world.run_schedule(AuthorityStep);
    }

    fn view(world: &World, id: u64) -> sc_world::protocol::PlayerView {
        players::read(world, id).unwrap().network_view(0, false)
    }

    #[test]
    fn mount_and_dismount() {
        let (mut app, _) = scene(1);
        let world = app.world_mut();
        step(world, false);
        assert!(view(world, 1).can_mount);
        let player = world.resource::<Identities>().players[&1];
        world
            .get_mut::<PhysicalBody>(player)
            .unwrap()
            .body
            .target_crouch = 1.;
        step(world, true);
        let owner = view(world, 1);
        assert_eq!(
            owner.riding,
            Some(RidingView {
                mount: 1,
                phase: RidePhase::Mounting
            })
        );
        assert!(!owner.flying && !owner.can_mount);
        assert_eq!(
            world
                .get::<PhysicalBody>(player)
                .unwrap()
                .body
                .target_crouch,
            0.
        );
        assert!(!world.get::<Controller>(player).unwrap().input.toggle_mount);
        for (toggle, phase) in [(false, RidePhase::Riding), (true, RidePhase::Dismounting)] {
            step(world, toggle);
            assert_eq!(view(world, 1).riding.unwrap().phase, phase);
        }
        step(world, false);
        assert!(world.get::<Rider>(player).is_none());
        assert!(view(world, 1).riding.is_none());
    }

    #[test]
    fn mount_request_rechecks_velocity_and_sleep() {
        let (mut app, mount) = scene(1);
        let world = app.world_mut();
        step(world, false);
        assert!(view(world, 1).can_mount);
        world.get_mut::<PhysicalBody>(mount).unwrap().body.velocity = [1., 0., 0.];
        step(world, true);
        assert!(view(world, 1).riding.is_none());
        world.get_mut::<PhysicalBody>(mount).unwrap().body.velocity = [0.; 3];
        let player = world.resource::<Identities>().players[&1];
        world.get_mut::<Conditions>(player).unwrap().sleep = Some(sc_world::sleep::State {
            start: Some(0.),
            ..default()
        });
        step(world, true);
        let owner = view(world, 1);
        assert!(!owner.can_mount && owner.riding.is_none());
    }

    #[test]
    fn tick_publishes_the_best_mount_and_consumes_the_edge_once() {
        let (mut app, _) = scene(1);
        let mut authority = AuthorityWorld {
            world: std::mem::take(app.world_mut()),
        };
        authority.set_natural_spawning(false);
        authority.set_player_connected(1, true).unwrap();
        let world = &mut authority.world;
        let id =
            residents::spawn_from_template(world, 42, "Donkey", Vec3::new(-0.5, 65., -0.7), 0., 0.)
                .unwrap();
        let player = world.resource::<Identities>().players[&1];
        let input = &mut world.get_mut::<Controller>(player).unwrap().input;
        input.active = true;
        input.toggle_mount = true;
        authority.run_authority_tick().unwrap();
        let motion = sc_world::protocol::PlayerMotion::from(&view(&authority.world, 1));
        assert_eq!(motion.riding.unwrap().mount, id);
        for _ in 0..2 {
            authority.run_authority_tick().unwrap();
            assert_eq!(
                view(&authority.world, 1).riding.unwrap().phase,
                RidePhase::Riding
            );
        }
    }

    #[test]
    fn concurrent_claims_follow_player_id() {
        let (mut app, _) = scene(2);
        let world = app.world_mut();
        step(world, true);
        assert_eq!(view(world, 1).riding.unwrap().mount, 1);
        let other = view(world, 2);
        assert!(other.riding.is_none() && !other.can_mount);
    }

    #[test]
    fn death_or_removal_releases_mount() {
        for case in 0..3 {
            let (mut app, mount) = scene(1);
            let world = app.world_mut();
            let player = world.resource::<Identities>().players[&1];
            step(world, true);
            assert!(world.get::<Rider>(player).is_some());
            match case {
                0 => world.get_mut::<Life>(player).unwrap().health = 0.,
                1 => world.get_mut::<Life>(mount).unwrap().health = 0.,
                _ => {
                    residents::remove_creature(world, 1);
                }
            }
            step(world, false);
            assert!(world.get::<Rider>(player).is_none());
            assert!(!view(world, 1).can_mount);
        }
    }
}
