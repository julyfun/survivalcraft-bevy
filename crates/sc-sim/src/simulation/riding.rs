use super::{entities::*, *};
use sc_world::riding::{Phase as RidePhase, RidingView, score_mount};

#[derive(Component)]
#[component(on_remove = clear_seat)]
pub struct Rider {
    pub(super) rowing: u8,
    pub(super) mount: u64,
    mount_yaw: f32,
    seat: Vec3,
    state: State,
}

fn clear_seat(
    mut world: bevy::ecs::world::DeferredWorld,
    context: bevy::ecs::lifecycle::HookContext,
) {
    if let Some(mut projection) = world.get_mut::<PlayerProjection>(context.entity) {
        projection.0.riding = None;
    }
}

enum State {
    Mounting(Transition),
    Thrown,
    Riding { displaced: f32 },
    Dismounting { motion: Transition, target: Vec3 },
}

struct Transition {
    offset: Vec3,
    yaw: f32,
    elapsed: f32,
}

impl Transition {
    fn start(body: &PhysicalBody, yaw: f32, mount: &PhysicalBody, facing: f32) -> Self {
        let delta = Vec3::from_array(body.body.position) - Vec3::from_array(mount.body.position);
        Self {
            offset: Quat::from_rotation_y(-facing) * delta,
            yaw: sc_world::creatures::roaming::normalize_angle(yaw - facing),
            elapsed: 0.,
        }
    }

    fn step(&mut self, target: Vec3, yaw: f32, dt: f32) -> bool {
        let t = (8. * dt).min(1.);
        self.elapsed += dt;
        self.offset = self.offset.lerp(target, t);
        self.yaw += (yaw - self.yaw) * t;
        self.offset.distance(target) < 0.1 || self.elapsed > 0.75
    }
}

fn exit_offset(terrain: &Terrain, body: &PhysicalBody, facing: f32, mut offset: Vec3) -> Vec3 {
    if offset.x == 0. {
        return offset;
    }
    let (min, max) = body.body.bounds();
    let center = (min + max) * 0.5;
    let ray = Quat::from_rotation_y(facing) * Vec3::X * (offset.x + 0.5);
    let clearance = |end| {
        sc_world::raycast::segment(terrain, center, end)
            .map_or(offset.x, |hit| (hit.distance - 0.5).max(0.))
    };
    let left = clearance(center - ray);
    let right = clearance(center + ray);
    offset.x = if left >= right { -left } else { right };
    offset
}

impl Rider {
    pub(super) fn view(&self) -> RidingView {
        let phase = match self.state {
            State::Mounting(_) => RidePhase::Mounting,
            State::Riding { .. } => RidePhase::Riding,
            State::Thrown | State::Dismounting { .. } => RidePhase::Dismounting,
        };
        RidingView {
            mount: self.mount,
            rowing: if phase == RidePhase::Riding {
                self.rowing
            } else {
                0
            },
            phase,
        }
    }

    pub(super) fn target(&mut self, values: &mut CharacterValues, facing: f32, dt: f32) -> Vec3 {
        let seat = self.seat;
        let (offset, yaw, previous) = match &mut self.state {
            State::Mounting(motion) => {
                if motion.step(seat, 0., dt) {
                    self.state = State::Riding { displaced: 0. };
                    (seat, facing, facing)
                } else {
                    (motion.offset, facing + motion.yaw, facing)
                }
            }
            State::Thrown | State::Riding { .. } => (seat, values.yaw, self.mount_yaw),
            State::Dismounting { motion, target } => {
                let yaw = if target.x == 0. {
                    0.
                } else {
                    -target.x.signum() * std::f32::consts::FRAC_PI_3
                };
                if motion.step(*target, yaw, dt) {
                    motion.offset = *target;
                    motion.yaw = yaw;
                }
                (motion.offset, facing + motion.yaw, facing)
            }
        };
        self.mount_yaw = facing;
        (values.yaw, values.pitch) =
            sc_world::riding::riding_look(yaw, values.pitch, previous, facing);
        Quat::from_rotation_y(facing) * offset
    }

    pub(super) fn finished(&mut self, error: f32, dt: f32) -> bool {
        match &mut self.state {
            State::Thrown => true,
            State::Mounting(_) => false,
            State::Riding { displaced } => {
                *displaced = if error > 0.4 { *displaced + dt } else { 0. };
                *displaced > 0.1 + f32::EPSILON
            }
            State::Dismounting { motion, target } => motion.offset == *target,
        }
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Mounts<'w, 's> {
    ids: Res<'w, Identities>,
    space: Res<'w, SpatialIndex>,
    catalog: Res<'w, Catalog>,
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
    fn get(&self, id: u64) -> Option<(&PhysicalBody, f32, &sc_world::riding::Mount)> {
        let entity = *self.ids.creatures.get(&id)?;
        let (kind, facing, body, life) = self.creatures.get(entity).ok()?;
        let mount = self.catalog.creatures.mounts.get(&kind.model)?;
        (!(mount.boat && boat::submerged(&body.body))
            && life.health > 0.
            && life.state.as_ref().is_none_or(|s| s.despawn_time.is_none()))
        .then_some((body, facing.0, mount))
    }

    fn rider(
        &self,
        mount: u64,
        mount_yaw: f32,
        profile: &sc_world::riding::Mount,
        state: State,
    ) -> Rider {
        Rider {
            rowing: 0,
            mount,
            mount_yaw,
            seat: self.catalog.creatures.seat(profile),
            state,
        }
    }

    fn best(
        &self,
        physical: &PhysicalBody,
        yaw: f32,
        pitch: f32,
        occupied: &BTreeSet<u64>,
    ) -> Option<Rider> {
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
                    eye,
                    forward,
                    Vec3::from_array(body.position),
                    Vec3::from_array(body.velocity),
                    yaw,
                    Vec3::from_array(offset.mount_offset),
                )?;
                Some((id, score, physical, yaw, offset))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
            .map(|(mount, _, parent, facing, profile)| {
                self.rider(
                    mount,
                    facing,
                    profile,
                    State::Mounting(Transition::start(physical, yaw, parent, facing)),
                )
            })
    }
}

pub(super) fn restore(
    In(riders): In<Vec<(Entity, u64)>>,
    mut commands: Commands,
    mounts: Mounts,
    mut players: Query<(&Life, &mut PlayerProjection), Without<BodyPending>>,
) {
    let mut occupied = BTreeSet::new();
    for (entity, mount) in riders {
        if let Ok((life, mut projection)) = players.get_mut(entity)
            && life.health > 0.
            && let Some((_, yaw, profile)) = mounts.get(mount)
            && occupied.insert(mount)
        {
            let rider = mounts.rider(mount, yaw, profile, State::Riding { displaced: 0. });
            projection.0.riding = Some(rider.view());
            commands.entity(entity).insert(rider);
        }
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
    terrain: Res<Terrain>,
    inactive: Query<&Rider, Without<Simulated>>,
    mut players: Query<Player, With<Simulated>>,
) {
    let requested = |controller: &Controller, conditions: &Conditions| {
        controller.input.toggle_mount
            && controller.active(frame.tick)
            && !conditions.sleep_blocked()
    };
    let mut occupied: BTreeSet<_> = inactive.iter().map(|r| r.mount).collect();
    for &entity in mounts.ids.players.values() {
        let Ok((body, life, conditions, controller, Some(mut rider))) = players.get_mut(entity)
        else {
            continue;
        };
        let Some((parent, yaw, profile)) = mounts.get(rider.mount).filter(|_| life.health > 0.)
        else {
            commands.entity(entity).remove::<Rider>();
            continue;
        };
        occupied.insert(rider.mount);
        if matches!(rider.state, State::Riding { .. }) && requested(controller, conditions) {
            rider.state = State::Dismounting {
                motion: Transition::start(body, controller.input.yaw, parent, yaw),
                target: exit_offset(&terrain, body, yaw, profile.dismount_offset.into()),
            };
        }
    }
    // The identity map orders simultaneous claims by player ID.
    for &entity in mounts.ids.players.values() {
        let Ok((body, life, conditions, controller, None)) = players.get(entity) else {
            continue;
        };
        let input = &controller.input;
        if requested(controller, conditions)
            && life.health > 0.
            && let Some(rider) = mounts.best(body, input.yaw, input.pitch, &occupied)
        {
            occupied.insert(rider.mount);
            commands.entity(entity).insert(rider);
        }
    }
}

pub(super) fn orders(
    world: &mut World,
    steed: &mut sc_world::riding::Steed,
    behavior: sc_world::riding::Behavior,
    rider: Option<Entity>,
    blocked: bool,
    frame: &Frame,
    survival: bool,
) -> ((sc_world::navigation::Orders, f32), bool) {
    use sc_world::riding::Behavior;
    let stop = (
        sc_world::navigation::Orders {
            walk: Some(Vec2::ZERO),
            ..default()
        },
        1.,
    );
    let Some(player) = rider else {
        return (stop, false);
    };
    let mut player = world.entity_mut(player);
    let Ok((mut rider, mut life, controller, conditions, equipment, identity)) = player
        .get_components_mut::<(&mut Rider, &mut Life, &Controller, &Conditions, &Equipment, &Identity)>()
    else {
        return (stop, false);
    };
    if matches!(rider.state, State::Dismounting { .. }) {
        return (stop, false);
    }
    let active = controller.active(frame.tick) && !conditions.sleep_blocked();
    let input = &controller.input;
    let axes = if active { input.axes } else { [0.; 3] };
    let jump = active && input.jump;
    match behavior {
        Behavior::Ride => {
            let factor = equipment.clothing.as_ref().map_or(1., |c| c.steed);
            (
                (steed.control(axes, jump, blocked, frame.dt), factor),
                false,
            )
        }
        Behavior::Stubborn => {
            let refused = sc_world::riding::Steed::ordered(axes, jump) && steed.refuse();
            (stop, refused)
        }
        Behavior::Dump if matches!(rider.state, State::Riding { .. }) => {
            let (orders, throw) = steed.buck(frame.dt);
            if orders.jump > 0. {
                life::injure(
                    &mut life,
                    0.01,
                    life::invulnerable(identity.id, survival),
                    false,
                    "Thrown by mount",
                );
            }
            if throw {
                rider.state = State::Thrown;
            }
            ((orders, 1.), false)
        }
        _ => (stop, false),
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
    inactive: Query<&Rider, Without<Simulated>>,
    mut players: Query<Projection, With<Simulated>>,
) {
    let mut occupied: BTreeSet<_> = inactive.iter().map(|r| r.mount).collect();
    for (entity, _, _, life, _, rider, mut projection) in &mut players {
        projection.0.riding = rider.and_then(|r| {
            if life.health > 0. && mounts.get(r.mount).is_some() {
                occupied.insert(r.mount);
                Some(r.view())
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
    use crate::authority::{Config, Core};
    use sc_world::riding::{LEFT, RIGHT};
    use sc_world::protocol::{Input, Intent, ServerMessage};

    fn scene(count: u64) -> (App, Entity) {
        scene_with(count, "Horse_Bay_Saddled")
    }

    fn scene_with(count: u64, name: &str) -> (App, Entity) {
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
        let id = residents::spawn_from_template(world, 42, name, Vec3::new(0.5, 65., -1.), 0., 0.)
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

    fn settle(world: &mut World) {
        for _ in 1..22 {
            step(world, false);
            if view(world, 1).riding.unwrap().phase == RidePhase::Riding {
                return;
            }
        }
        panic!("mounting timed out");
    }

    #[test]
    fn steed_drive_uses_clothing_and_wins_over_navigation() {
        let (mut app, horse) = scene(1);
        let world = app.world_mut();
        let player = world.resource::<Identities>().players[&1];
        step(world, false);
        let mut behavior = world.get_mut::<CreatureBehavior>(horse).unwrap();
        let nav = behavior.navigation.as_mut().unwrap();
        nav.pilot.next = 10.;
        nav.pilot.orders.walk = Some(Vec2::X);
        nav.pilot.target.point = Some(Vec3::X);
        world.resource_mut::<brains::Policy>().enabled = true;
        world
            .get_mut::<Equipment>(player)
            .unwrap()
            .clothing
            .as_mut()
            .unwrap()
            .steed = 1.5;
        let input = &mut world.get_mut::<Controller>(player).unwrap().input;
        input.axes = [1., 0., -1.];
        input.jump = true;
        step(world, true);
        assert!(world.resource::<brains::Events>().error.is_none());
        let nav = world
            .get::<CreatureBehavior>(horse)
            .unwrap()
            .navigation
            .as_ref()
            .unwrap();
        assert_eq!(nav.motion.last_walk, Some(Vec2::Y * 0.33));
        assert_eq!(nav.motion.last_jump, 1.);
        assert!(nav.motion.last_turn.x > 0.);
        assert_eq!(
            world.get::<PhysicalBody>(horse).unwrap().body.profile.walk,
            nav.motion.speeds[0] * 1.5
        );
        assert!(nav.pilot.target.point.is_none());
        assert_eq!(nav.pilot.orders.walk, None);
        assert!(world.get::<PhysicalBody>(horse).unwrap().body.velocity[2] < 0.);
    }

    #[test]
    fn steed_bucking_hurts_and_releases_only_unsaddled_dump_riders() {
        for name in ["Horse_Bay", "Camel", "Donkey"] {
            let (mut app, _) = scene_with(1, name);
            let world = app.world_mut();
            let player = world.resource::<Identities>().players[&1];
            step(world, true);
            settle(world);
            world.resource_mut::<Rules>().survival = true;
            world.resource_mut::<brains::Policy>().enabled = true;
            for _ in 0..600 {
                step(world, false);
                if world.get::<Rider>(player).is_none() {
                    break;
                }
            }
            assert!(world.resource::<brains::Events>().error.is_none());
            assert_eq!(
                world.get::<Life>(player).unwrap().health < 1.,
                name != "Donkey",
                "{name}"
            );
            assert_eq!(view(world, 1).riding.is_none(), name != "Donkey", "{name}");
        }
    }

    #[test]
    fn riding_follows_integrated_mount_without_walking_or_hitting_it() {
        let (mut app, horse) = scene(1);
        let world = app.world_mut();
        let player = world.resource::<Identities>().players[&1];
        let eye = Vec3::new(0.5, 66., 0.5);
        let ray = |world: &World| interactions::nearest_body(world, 1, eye, Vec3::NEG_Z, 4.);
        assert_eq!(ray(world).unwrap().0, BodyId::Creature(1));
        step(world, true);
        settle(world);
        assert!(ray(world).is_none());
        assert_eq!(world.get::<Actions>(player).unwrap().footsteps.movement, 0.);
        let input = &mut world.get_mut::<Controller>(player).unwrap().input;
        input.axes = [1., 0., -1.];
        input.jump = true;
        input.toggle_flight = true;
        let before = world.get::<PhysicalBody>(player).unwrap().body.position;
        world.get_mut::<PhysicalBody>(horse).unwrap().body.velocity = [3., 3., 0.];
        let navigation = &mut world.get_mut::<CreatureBehavior>(horse).unwrap().navigation;
        navigation.as_mut().unwrap().motion.rotation =
            sc_world::creatures::motion::Rotation::yaw(0.5);
        world.run_schedule(motion::MotionStep);
        let position = |e| Vec3::from_array(world.get::<PhysicalBody>(e).unwrap().body.position);
        let delta = position(player) - Vec3::from_array(before);
        assert!(delta.x > 0. && delta.y > 0.);
        let seat = position(horse) + Quat::from_rotation_y(0.5) * Vec3::new(0., 0.64, 0.15);
        assert!(position(player).distance(seat) < 1e-4);
        let values = world.get::<CharacterValues>(player).unwrap();
        assert!((values.yaw - 0.5).abs() < 1e-5);
        assert!(!values.flying);
        assert_eq!(values.statistics.walked, 0.);
        assert_eq!(values.statistics.jumps, 0);
        assert!((values.statistics.ridden - f64::from(delta.length())).abs() < 1e-5);
        let events = world.resource::<motion::Events>();
        assert!(events.contacts.is_empty());
    }

    #[test]
    fn riding_low_ceiling_requires_sustained_displacement() {
        let (mut app, horse) = scene(1);
        let world = app.world_mut();
        step(world, true);
        settle(world);
        for z in -2..=0 {
            world
                .resource_mut::<Terrain>()
                .edit(IVec3::new(0, 67, z), 2);
        }
        for _ in 0..3 {
            step(world, false);
            assert!(view(world, 1).riding.is_some());
        }
        let player = world.resource::<Identities>().players[&1];
        let height = |e| world.get::<PhysicalBody>(e).unwrap().body.position[1];
        assert!(height(horse) + 0.64 - height(player) > 0.4);
        step(world, false);
        assert!(view(world, 1).riding.is_none());
    }

    #[test]
    fn riding_exit_prefers_left_then_right_then_longer_clearance() {
        let (mut app, _) = scene(1);
        let world = app.world_mut();
        let player = world.resource::<Identities>().players[&1];
        let body = world.get::<PhysicalBody>(player).unwrap().clone();
        let mut terrain = world.resource_mut::<Terrain>();
        let exit = |t: &Terrain| exit_offset(t, &body, 0., Vec3::new(1.5, 0.3, 0.)).x;
        assert_eq!(exit(&terrain), -1.5);
        terrain.edit(IVec3::new(-1, 65, 0), 2);
        assert_eq!(exit(&terrain), 1.5);
        terrain.edit(IVec3::new(1, 65, 0), 2);
        assert_eq!(exit(&terrain), 0.5);
    }

    #[test]
    fn mount_and_dismount() {
        let (mut app, horse) = scene(1);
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
                phase: RidePhase::Mounting,
                rowing: 0,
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
        settle(world);
        dismount(
            world,
            horse,
            Vec3::new(-1.5, 0.3, 0.),
            std::f32::consts::FRAC_PI_3,
        );
    }

    #[test]
    fn boat_damage_uses_resilience_without_regeneration() {
        let (mut app, boat) = scene_with(1, "Boat");
        let world = app.world_mut();
        step(world, false);
        let target = world.get::<Identity>(boat).unwrap().id;
        for melee in [true, false] {
            let report = strikes::apply(
                world,
                strikes::Request {
                    target,
                    source: None,
                    power: 20.,
                    direction: Vec3::X,
                    melee,
                    experience: true,
                },
            )
            .unwrap()
            .unwrap();
            assert!((report.outcome.damage - 20.).abs() < 1e-5);
        }
        assert!((world.get::<Life>(boat).unwrap().health - 0.8).abs() < 1e-6);
        world.resource_mut::<Frame>().dt = 1.;
        world
            .get_mut::<PhysicalBody>(boat)
            .unwrap()
            .body
            .motion
            .collision[1] = -9.;
        world.run_schedule(life::LifeStep);
        assert!((world.get::<Life>(boat).unwrap().health - 0.65).abs() < 1e-6);
        world
            .get_mut::<PhysicalBody>(boat)
            .unwrap()
            .body
            .motion
            .collision[1] = 7.5;
        let mut fire = sc_world::on_fire::State::new(1);
        fire.set(None, 2.);
        world.entity_mut(boat).insert(ignition::BodyFire(fire));
        world.run_schedule(life::LifeStep);
        assert!((world.get::<Life>(boat).unwrap().health - 0.6).abs() < 1e-6);
        world.entity_mut(boat).remove::<ignition::BodyFire>();
        world.resource_mut::<Frame>().dt = 0.25;
        world.get_mut::<PhysicalBody>(boat).unwrap().body.crushed = 0.01;
        world.run_schedule(life::LifeStep);
        assert!((world.get::<Life>(boat).unwrap().health - 0.35).abs() < 1e-6);
    }

    #[test]
    fn boat_submersion_and_destruction_release_riders() {
        for destroy in [false, true] {
            let (mut app, boat) = scene_with(1, "Boat");
            let world = app.world_mut();
            let player = world.resource::<Identities>().players[&1];
            step(world, false);
            step(world, true);
            settle(world);
            let id = world.get::<Rider>(player).unwrap().mount;
            if destroy {
                let report = strikes::apply(
                    world,
                    strikes::Request {
                        target: BodyId::Creature(id),
                        source: None,
                        power: 200.,
                        direction: Vec3::X,
                        melee: true,
                        experience: true,
                    },
                )
                .unwrap()
                .unwrap();
                assert!(report.experience.is_empty() && !report.outcome.killed);
                assert!(world.get_entity(boat).is_err());
                assert!(!world.resource::<Identities>().creatures.contains_key(&id));
                world.run_schedule(life::LifeStep);
                let events = world.resource::<life::Events>();
                assert!(events.loot.is_empty() && events.creature_deaths.is_empty());
            } else {
                world.resource_mut::<Frame>().dt = 1.;
                for immersion in [0.95, 0.951] {
                    world
                        .get_mut::<PhysicalBody>(boat)
                        .unwrap()
                        .body
                        .immersion_factor = immersion;
                    world.run_schedule(life::LifeStep);
                    if immersion == 0.95 {
                        assert!(world.get::<Rider>(player).is_some());
                        assert_eq!(world.get::<Life>(boat).unwrap().health, 1.);
                    }
                }
                assert_eq!(world.get::<Life>(boat).unwrap().health, 0.995);
            }
            assert!(world.get::<Rider>(player).is_none());
        }
    }

    #[test]
    fn boat_receives_only_active_seated_input() {
        let (mut app, boat) = scene_with(1, "Boat");
        let world = app.world_mut();
        let player = world.resource::<Identities>().players[&1];
        step(world, false);
        step(world, true);
        let drive = |world: &mut World, active| {
            let input = &mut world.get_mut::<Controller>(player).unwrap().input;
            input.active = active;
            input.axes = [1., 0., -1.];
            let body = &mut world.get_mut::<PhysicalBody>(boat).unwrap().body;
            body.standing = None;
            body.immersion_factor = 0.2;
            world.run_system_cached(boat::drive).unwrap();
            world.get::<CreatureFacing>(boat).unwrap().0
        };
        assert_eq!(drive(world, true), 0.);
        settle(world);
        assert_eq!(drive(world, false), 0.);
        assert!(drive(world, true) < 0.);
        assert!(world.get::<PhysicalBody>(boat).unwrap().body.velocity[2] < 0.);
    }

    #[test]
    fn rider_follows_and_leaves_boat_without_animal_behavior() {
        let (mut app, boat) = scene_with(1, "Boat");
        let world = app.world_mut();
        let player = world.resource::<Identities>().players[&1];
        step(world, false);
        let record = creature_snapshot(world, boat).unwrap();
        assert!(record.navigation.is_none());
        assert!(record.model_state.is_none());
        assert!(record.view.pose.is_none());
        assert!(view(world, 1).can_mount);
        world.entity_mut(boat).remove::<CreatureBehavior>();
        step(world, true);
        settle(world);
        let defs = &world.resource::<Catalog>().creatures;
        let seat = defs.seat(&defs.mounts["Boat"]);
        let before = world.get::<PhysicalBody>(boat).unwrap().body.position[0];
        world.get_mut::<PhysicalBody>(boat).unwrap().body.velocity[0] = 2.;
        step(world, false);
        assert_eq!(view(world, 1).riding.unwrap().phase, RidePhase::Riding);
        assert!(world.get::<PhysicalBody>(boat).unwrap().body.position[0] > before);
        assert!(relative_position(world, player, boat).abs_diff_eq(seat, 0.001));
        dismount(world, boat, Vec3::new(0., 0.5, 0.4), 0.);
    }

    fn relative_position(world: &World, player: Entity, mount: Entity) -> Vec3 {
        let position = |e| Vec3::from_array(world.get::<PhysicalBody>(e).unwrap().body.position);
        position(player) - position(mount)
    }

    fn dismount(world: &mut World, mount: Entity, offset: Vec3, yaw: f32) {
        let player = world.resource::<Identities>().players[&1];
        step(world, true);
        assert_eq!(view(world, 1).riding.unwrap().phase, RidePhase::Dismounting);
        for _ in 0..22 {
            world.get_mut::<PhysicalBody>(mount).unwrap().body.velocity[0] = 2.;
            step(world, false);
            if world.get::<Rider>(player).is_none() {
                break;
            }
        }
        let body = &world.get::<PhysicalBody>(player).unwrap().body;
        let parent = &world.get::<PhysicalBody>(mount).unwrap().body;
        assert!(parent.velocity[0] > 0.);
        assert_eq!(body.velocity, parent.velocity);
        assert!(relative_position(world, player, mount).abs_diff_eq(offset, 0.001));
        assert!((view(world, 1).yaw - yaw).abs() < 0.001);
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
                RidePhase::Mounting
            );
        }
    }

    fn saved_world(path: &std::path::Path) -> impl Fn() -> Core + '_ {
        let catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
        move || {
            Core::open(
                Config {
                    seed: 42,
                    flat: true,
                    survival: false,
                    natural_spawning: false,
                    save: path.to_owned(),
                    source: None,
                },
                catalog.clone(),
            )
            .unwrap()
        }
    }

    fn board(core: &mut Core, id: PlayerId, model: &str) -> u64 {
        let pos = Vec3::from_array(core.player(id).unwrap().view.position)
            - Vec3::Y * sc_world::locomotion::EYE;
        let mount = core
            .spawn_creature(model, pos - Vec3::Z * 1.4, 0., 0.)
            .unwrap();
        for seq in 1..=24 {
            core.command(
                id,
                seq,
                core.tick(),
                Intent::Input(Input {
                    active: true,
                    toggle_mount: seq == 2,
                    ..default()
                }),
            )
            .unwrap();
            core.step();
            assert!(
                core.simulation_error.is_none(),
                "{:?}",
                core.simulation_error
            );
        }
        mount
    }

    #[test]
    fn boat_save_restores_damage_and_seat_and_clears_remote_state() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("world.json");
        let open = saved_world(&path);
        let mut core = open();
        let (id, token) = core.join("Rider".into(), None).unwrap();
        let (peer, peer_token) = core.join("Peer".into(), None).unwrap();
        let mount = board(&mut core, id, "Boat");
        let mut boats = Vec::new();
        for (i, (damage, density)) in [(0., 0.2), (0.5, 0.7), (0.75, 1.15)]
            .into_iter()
            .enumerate()
        {
            let pos = Vec3::new(8. + 4. * i as f32, 65., 0.);
            let boat = core.spawn_creature("Boat", pos, 0.7, 0.).unwrap();
            core.injure_body(BodyId::Creature(boat), damage, false, "");
            boats.push((boat, pos, 1. - damage, density));
        }
        core.save().unwrap();
        let loaded = open();
        for (boat, pos, health, density) in boats {
            let c = loaded.simulation.creature(boat).unwrap();
            assert_eq!(c.view.model, "Boat");
            assert_eq!(c.view.position, pos.to_array());
            assert_eq!(c.view.yaw, 0.7);
            assert_eq!(c.view.health, health);
            assert_eq!(c.body.as_ref().unwrap().profile.density, density);
        }
        let remote = |core: &Core| {
            let ServerMessage::Snapshot { others, .. } = core.snapshot(peer) else {
                panic!()
            };
            others
                .into_iter()
                .find(|p| p.id == id)
                .map(|p| (p.riding, p.rowing))
        };
        for destroy in [false, true] {
            let mut world = open();
            world.join("Peer".into(), Some(&peer_token)).unwrap();
            world.join("Rider".into(), Some(&token)).unwrap();
            assert_eq!(remote(&world), Some((Some(mount), 0)));
            world
                .command(
                    id,
                    25,
                    world.tick(),
                    Intent::Input(Input {
                        active: true,
                        axes: [0., 0., -1.],
                        ..default()
                    }),
                )
                .unwrap();
            world.step();
            assert_eq!(remote(&world), Some((Some(mount), LEFT | RIGHT)));
            if destroy {
                world.injure_body(BodyId::Creature(mount), 1., false, "");
                assert!(world.simulation.creature(mount).is_none());
            } else {
                world.disconnect(id);
                assert_eq!(remote(&world), None);
                world.join("Rider".into(), Some(&token)).unwrap();
            }
            assert_eq!(remote(&world), Some((None, 0)));
        }
    }

    #[test]
    fn riding_save_restores_seat_and_remote_snapshot_or_releases_invalid_mount() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("world.json");
        let open = saved_world(&path);
        let mut core = open();
        let (id, token) = core.join("Rider".into(), None).unwrap();
        let (peer, _) = core.join("Peer".into(), None).unwrap();
        let model = "Horse_Bay_Saddled";
        let mount = board(&mut core, id, model);
        let ServerMessage::Snapshot { others, .. } = core.snapshot(peer) else {
            panic!()
        };
        assert_eq!(others[0].riding, Some(mount));
        core.save().unwrap();
        let read_save =
            || serde_json::from_slice::<serde_json::Value>(&std::fs::read(&path).unwrap()).unwrap();
        let initial = read_save();
        let index = initial["creatures"]
            .as_array()
            .unwrap()
            .iter()
            .position(|c| c["view"]["id"] == mount)
            .unwrap();
        let horse = &initial["creatures"][index];
        assert!(horse.get("stubborn_end_time").is_none());
        assert!(horse["navigation"].get("steed").is_none());
        core.configure_creature(mount, |c| {
            c.navigation
                .as_mut()
                .unwrap()
                .steed(42 ^ mount as u32)
                .stubborn_end_time = 120.;
        });
        core.save().unwrap();
        let saved = read_save();
        assert_eq!(saved["creatures"][index]["stubborn_end_time"], 120.);
        assert_eq!(saved["players"][id.to_string()]["mount"], mount);
        assert!(
            saved["players"][id.to_string()]["view"]
                .get("riding")
                .is_none()
        );
        assert!(saved["players"][peer.to_string()].get("mount").is_none());
        let mut loaded = open();
        loaded.join("Rider".into(), Some(&token)).unwrap();
        let horse = loaded.simulation.creature(mount).unwrap();
        assert_eq!(horse.view.model, model);
        assert_eq!(
            horse
                .navigation
                .as_ref()
                .unwrap()
                .steed
                .as_ref()
                .unwrap()
                .stubborn_end_time,
            120.
        );
        let player = loaded.player(id).unwrap();
        assert_eq!(player.view.riding.unwrap().phase, RidePhase::Riding);
        loaded.step();
        assert_eq!(loaded.player(id).unwrap().view.riding.unwrap().mount, mount);
        let Some(ServerMessage::PauseStatistics {
            summary: Some(summary),
            ..
        }) = loaded.pause_statistics(id, 1, 0)
        else {
            panic!()
        };
        assert!(summary.lifetime.ridden > 0.);
        for case in 0..3 {
            let mut data = saved.clone();
            let creature = &mut data["creatures"][index];
            match case {
                0 => data["players"][id.to_string()]["mount"] = u64::MAX.into(),
                1 => creature["view"]["health"] = 0.into(),
                _ => creature["view"]["model"] = "Cow_Brown".into(),
            }
            std::fs::write(&path, serde_json::to_vec(&data).unwrap()).unwrap();
            let loaded = open();
            let player = loaded.player(id).unwrap();
            assert!(player.view.riding.is_none());
            assert!(
                loaded
                    .simulation
                    .world
                    .get::<Rider>(player.entity)
                    .is_none()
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
