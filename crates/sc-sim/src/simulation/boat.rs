use super::{entities::*, *};
use bevy::ecs::{lifecycle::HookContext, world::DeferredWorld};
use sc_world::locomotion::Body;
use sc_world::riding::{LEFT, RIGHT, ROWING_HZ};

#[derive(Component, Default)]
pub(super) struct Boat {
    turn_speed: f32,
}

pub(super) fn sync_template(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(kind) = world.get::<CreatureIdentity>(entity) else {
        return;
    };
    let defs = &world.resource::<Catalog>().creatures;
    if defs.mounts.get(&kind.model).is_some_and(|p| p.boat) {
        if let Some(profile) = defs.bodies.get(&kind.model)
            && let Some(life) = world.get::<Life>(entity)
        {
            let density = density(life.health, profile.density);
            if let Some(mut physical) = world.get_mut::<PhysicalBody>(entity) {
                physical.body.profile.density = density;
            }
        }
        world
            .commands()
            .entity(entity)
            .insert_if_new(Boat::default());
    } else if world.get::<Boat>(entity).is_some() {
        world.commands().entity(entity).remove::<Boat>();
    }
}

pub(super) fn stage(health: f32) -> usize {
    if health < 0.33 {
        2
    } else if health < 0.66 {
        1
    } else {
        0
    }
}

fn density(health: f32, base: f32) -> f32 {
    [base, 0.7, 1.15][stage(health)]
}

pub(super) fn submerged(body: &Body) -> bool {
    body.immersion_factor > 0.95
}

impl Boat {
    fn update(&mut self, body: &mut Body, yaw: &mut f32, axes: [f32; 3], dt: f32) -> bool {
        self.turn_speed += 2.5 * dt * (axes[0] - self.turn_speed);
        if body.immersion_factor <= 0.01
            || submerged(body)
            || body.standing.is_some()
            || body.standing_body.is_some()
        {
            return false;
        }
        *yaw -= self.turn_speed * dt;
        let forward = Quat::from_rotation_y(*yaw) * Vec3::NEG_Z;
        body.velocity =
            (Vec3::from_array(body.velocity) + forward * (3. * -axes[2] * dt)).to_array();
        true
    }
}

type BoatRow = (
    &'static Identity,
    &'static CreatureIdentity,
    &'static Life,
    &'static mut Boat,
    &'static mut PhysicalBody,
    &'static mut CreatureFacing,
);

pub(super) fn drive(
    frame: Res<Frame>,
    catalog: Res<Catalog>,
    mut commands: Commands,
    mut riders: Query<(&mut riding::Rider, &Controller, &Conditions), With<Simulated>>,
    mut boats: Query<BoatRow, With<Simulated>>,
) {
    for (identity, creature, life, mut boat, mut physical, mut facing) in &mut boats {
        if let Some(profile) = catalog.creatures.bodies.get(&creature.model) {
            physical.body.profile.density = density(life.health, profile.density);
        }
        let mut axes = [0.; 3];
        let mut rowing = 0;
        if let Some((mut rider, controller, conditions)) = riders
            .iter_mut()
            .find(|(r, ..)| r.view().seated().map(BodyId::Creature) == Some(identity.id))
        {
            if controller.active(frame.tick) && !conditions.sleep_blocked() {
                axes = controller.input.axes;
                if axes[0] < -0.2 || -axes[2] > 0.2 {
                    rowing |= LEFT;
                }
                if axes[0] > 0.2 || -axes[2] > 0.2 {
                    rowing |= RIGHT;
                }
            }
            rider.rowing = rowing;
        }
        if boat.update(&mut physical.body, &mut facing.0, axes, frame.dt)
            && rowing != 0
            && sc_world::spread::periodic(frame.game_time, frame.dt, 1. / ROWING_HZ)
        {
            let position = Vec3::from_array(physical.body.position);
            let clock = frame.game_time;
            commands.queue(move |world: &mut World| {
                let seed = world.resource::<Rules>().seed;
                let audio = effects::material_state(world, seed);
                let volume = 0.4 + 0.2 * audio.pitch.unit();
                let pitch = -0.3 + 0.5 * audio.pitch.unit();
                let clip = audio.clips.range(1, 2);
                let sound = audio.fixed(
                    format!("Audio/Rowing/Rowing{clip}"),
                    volume,
                    pitch,
                    position,
                    4.,
                    clock,
                );
                if let Err(error) = effects::publish_material(world, sound, true) {
                    world.resource_mut::<life::Events>().error = Some(error);
                }
            });
        }
    }
}

pub(super) fn place(world: &mut World, player: PlayerId, point: Vec3) -> Result<bool, String> {
    let ids = world.resource::<Identities>();
    let mut boats = world
        .resource::<SpatialIndex>()
        .0
        .around(point, 8.)
        .into_iter()
        .filter_map(|id| match id {
            BodyId::Creature(id) => ids.creatures.get(&id),
            BodyId::Player(_) => None,
        })
        .filter(|&&entity| world.get::<Boat>(entity).is_some());
    if boats.nth(5).is_some() {
        return Ok(false);
    }
    let seed = world.resource::<Rules>().seed;
    let mut random =
        sc_core::noise::Random::new(seed ^ world.resource::<Frame>().tick as u32 ^ player as u32);
    let yaw = random.unit() * std::f32::consts::TAU;
    residents::spawn_from_template(world, seed, "Boat", point, yaw, 0.)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boat_density_thresholds_are_strict() {
        for (health, expected) in [(0.66, 0.2), (0.659, 0.7), (0.33, 0.7), (0.329, 1.15)] {
            assert_eq!(density(health, 0.2), expected);
        }
    }

    #[test]
    fn boat_thrust_and_smoothed_steering_require_free_flotation() {
        for sign in [-1., 1.] {
            let mut boat = Boat::default();
            let mut body = Body {
                immersion_factor: 0.2,
                ..default()
            };
            let mut yaw = 0.;
            boat.update(&mut body, &mut yaw, [sign, 0., -sign], 0.1);
            assert_eq!(boat.turn_speed, sign * 0.25);
            assert_eq!(yaw, -sign * 0.025);
            let forward = Quat::from_rotation_y(yaw) * Vec3::NEG_Z;
            assert!(forward.x * sign > 0.);
            assert!(Vec3::from_array(body.velocity).abs_diff_eq(forward * (0.3 * sign), 1e-6));
            boat.update(&mut body, &mut yaw, [0.; 3], 0.1);
            assert_eq!(boat.turn_speed, sign * 0.1875);
        }
        for (immersion_factor, standing, standing_body) in [
            (0.01, None, None),
            (0.96, None, None),
            (0.2, Some(3), None),
            (0.2, None, Some(BodyId::Creature(1))),
        ] {
            let mut body = Body {
                immersion_factor,
                standing,
                standing_body,
                ..default()
            };
            let mut yaw = 0.;
            Boat::default().update(&mut body, &mut yaw, [1., 0., -1.], 0.1);
            assert_eq!(yaw, 0.);
            assert_eq!(body.velocity, [0.; 3]);
        }
    }

    #[test]
    fn boat_floats_in_still_water() {
        let (mut app, _) = crate::simulation::tests::fixture();
        let world = app.world_mut();
        let catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
        let mut terrain = world.resource_mut::<Terrain>();
        terrain.configure_blocks(&catalog);
        for x in -2..=2 {
            for z in -2..=2 {
                terrain.edit(IVec3::new(x, 65, z), 18);
            }
        }
        let mut body = Body {
            profile: catalog.creatures.bodies["Boat"],
            position: [0.5, 65.875, 0.5],
            ..default()
        };
        for _ in 0..180 {
            body.step(&terrain, &Control::default(), DT);
        }
        assert!(body.standing.is_none());
        assert!((body.immersion_factor - 0.2).abs() < 0.02, "{body:?}");
        assert!(body.velocity[1].abs() < 0.02);
    }
}
