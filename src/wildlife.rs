//! Creature transforms are server snapshots; client only interpolates models and animates legs.
use crate::client::Client;
use bevy::prelude::*;
#[derive(Component)]
pub struct Grazer {
    id: u64,
    phase: f32,
    speed: f32,
    death: f32,
    height: f32,
    alive: bool,
}
#[derive(Component)]
pub struct Leg {
    rest: Transform,
    offset: f32,
    angle: f32,
}
#[derive(Component)]
pub struct DeathBone {
    rest: Transform,
    body: bool,
    head: bool,
}
#[derive(Resource, Default)]
pub struct Diagnostics {
    pub dead_bones: usize,
    pub laid_bodies: usize,
}
type NewBoneNodes<'w, 's> =
    Query<'w, 's, (Entity, &'static Name, &'static Transform), (Added<Name>, Without<Mesh3d>)>;
pub fn bind_legs(mut commands: Commands, nodes: NewBoneNodes) {
    // glTF primitives inherit the mesh's bone-like name too. Animate only the
    // hierarchy node: applying the override to its mesh child doubles the pose.
    for (e, name, t) in &nodes {
        if matches!(name.as_str(), "Body" | "Head" | "Neck") {
            commands.entity(e).insert(DeathBone {
                rest: *t,
                body: name.as_str() == "Body",
                head: name.as_str() == "Head",
            });
        }
        let offset = match name.as_str() {
            "Leg1" => 0.,
            "Leg2" => 0.5,
            "Leg3" => 0.25,
            "Leg4" => 0.75,
            _ => continue,
        };
        commands.entity(e).insert(Leg {
            rest: *t,
            offset,
            angle: 0.,
        });
    }
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    time: Res<'w, Time>,
    client: Res<'w, Client>,
    assets: Res<'w, AssetServer>,
    catalog: Res<'w, crate::catalog::Catalog>,
    game: Res<'w, crate::Session>,
    diagnostics: ResMut<'w, Diagnostics>,
}
type AnimatedNodes<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut Transform,
        Option<&'static mut Leg>,
        Option<&'static DeathBone>,
    ),
    (Without<Grazer>, Or<(With<Leg>, With<DeathBone>)>),
>;
pub fn update(
    mut commands: Commands,
    view: View,
    mut herd: Query<(Entity, &mut Transform, &mut Grazer)>,
    mut nodes: AnimatedNodes,
    parents: Query<&ChildOf>,
) {
    let View {
        time,
        client,
        assets,
        catalog,
        game,
        mut diagnostics,
    } = view;
    diagnostics.dead_bones = 0;
    diagnostics.laid_bodies = 0;
    for (e, mut t, mut animal) in &mut herd {
        if let Some(v) = client.creatures.iter().find(|v| v.id == animal.id) {
            let blend = (time.delta_secs() * 15.).min(1.);
            t.translation = t.translation.lerp(Vec3::from_array(v.position), blend);
            t.rotation = t.rotation.slerp(Quat::from_rotation_y(v.yaw), blend);
            animal.phase = v.phase;
            animal.speed = v.speed;
            animal.alive = v.health > 0.;
            if !animal.alive && (game.playing || game.page == crate::Page::Craft) {
                animal.death = (animal.death + 3. * time.delta_secs()).min(1.);
            }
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
                death: 0.,
                alive: v.health > 0.,
                height: catalog.bodies.get(&v.model).map_or(1., |p| p.size[1]),
            },
        ));
    }
    for (e, mut t, leg, bone) in &mut nodes {
        let Some((_, _, animal)) = parents.iter_ancestors(e).find_map(|id| herd.get(id).ok())
        else {
            continue;
        };
        if let Some(mut leg) = leg {
            let angle =
                (std::f32::consts::TAU * (animal.phase + leg.offset)).sin() * 0.4 * animal.speed;
            if animal.alive {
                leg.angle = angle;
                t.rotation = leg.rest.rotation * Quat::from_rotation_x(angle);
            } else {
                // Original death branch damps the last living leg angle; the existing
                // grazing animation is still a separate, approximate live gait.
                *t = Transform::from_matrix(crate::corpse_pose::apply(
                    leg.rest.to_matrix(),
                    Mat4::from_rotation_x(leg.angle * (1. - animal.death)),
                ));
                diagnostics.dead_bones += 1;
            }
        }
        if let Some(bone) = bone {
            if animal.alive {
                *t = bone.rest;
                continue;
            }
            let delta = if bone.body {
                crate::corpse_pose::body_delta(animal.height, animal.death, -1.)
            } else if bone.head {
                crate::corpse_pose::head(animal.death)
            } else {
                Mat4::IDENTITY
            };
            *t = Transform::from_matrix(crate::corpse_pose::apply(bone.rest.to_matrix(), delta));
            diagnostics.dead_bones += 1;
            if bone.body && animal.death >= 0.99 {
                diagnostics.laid_bodies += 1;
            }
        }
    }
}
