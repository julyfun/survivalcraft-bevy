//! Creature transforms are server snapshots; client only interpolates models and animates legs.
use crate::client::Client;
use bevy::prelude::*;
#[derive(Component)]
pub struct Grazer {
    id: u64,
    phase: f32,
    speed: f32,
}
#[derive(Component)]
pub struct Leg {
    rest: Quat,
    offset: f32,
}
pub fn bind_legs(mut commands: Commands, nodes: Query<(Entity, &Name, &Transform), Added<Name>>) {
    for (e, name, t) in &nodes {
        let offset = match name.as_str() {
            "Leg1" => 0.,
            "Leg2" => 0.5,
            "Leg3" => 0.25,
            "Leg4" => 0.75,
            _ => continue,
        };
        commands.entity(e).insert(Leg {
            rest: t.rotation,
            offset,
        });
    }
}
pub fn update(
    mut commands: Commands,
    time: Res<Time>,
    client: Res<Client>,
    assets: Res<AssetServer>,
    mut herd: Query<(Entity, &mut Transform, &mut Grazer)>,
    mut legs: Query<(Entity, &mut Transform, &Leg), Without<Grazer>>,
    parents: Query<&ChildOf>,
) {
    for (e, mut t, mut animal) in &mut herd {
        if let Some(v) = client.creatures.iter().find(|v| v.id == animal.id) {
            let blend = (time.delta_secs() * 15.).min(1.);
            t.translation = t.translation.lerp(Vec3::from_array(v.position), blend);
            t.rotation = t.rotation.slerp(Quat::from_rotation_y(v.yaw), blend);
            animal.phase = v.phase;
            animal.speed = v.speed;
        } else {
            commands.entity(e).despawn();
        }
    }
    for v in &client.creatures {
        if herd.iter().any(|(_, _, a)| a.id == v.id) {
            continue;
        }
        commands.spawn((
            WorldAssetRoot(assets.load(format!("imported/Models/{}.glb#Scene0", v.model))),
            Transform::from_translation(Vec3::from_array(v.position)),
            Grazer {
                id: v.id,
                phase: v.phase,
                speed: v.speed,
            },
        ));
    }
    for (e, mut t, leg) in &mut legs {
        let Some((_, _, animal)) = parents.iter_ancestors(e).find_map(|id| herd.get(id).ok())
        else {
            continue;
        };
        let angle =
            (std::f32::consts::TAU * (animal.phase + leg.offset)).sin() * 0.4 * animal.speed;
        t.rotation = leg.rest * Quat::from_rotation_x(angle);
    }
}
