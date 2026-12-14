//! Read-only authoritative creature pose; per-animal injury/fade materials.
use crate::air_fog_view::FogMaterial;
use bevy::prelude::*;
use sc_client::{camera_motion::Seat, client::Client};
#[derive(Component)]
pub struct Grazer {
    id: u64,
    height: f32,
    template: String,
    texture: Option<Handle<Image>>,
    alive: bool,
    pose: sc_world::creature_model::View,
    materials: Vec<OwnedMaterial>,
}
struct OwnedMaterial {
    source: AssetId<FogMaterial>,
    handle: Handle<FogMaterial>,
    color: Color,
    alpha: AlphaMode,
}
#[derive(Component)]
pub struct Leg;
#[derive(Component)]
pub struct Bone {
    pub rest: Transform,
    pub name: String,
}
impl Grazer {
    pub fn pose(&self) -> &sc_world::creature_model::View {
        &self.pose
    }
}
#[derive(Resource, Default)]
pub struct Diagnostics {
    pub dead_bones: usize,
    pub laid_bodies: usize,
    pub living_bones: usize,
    pub fading_materials: usize,
    pub injured_materials: usize,
    pub material_instances: usize,
}

type NewBoneNodes<'w, 's> =
    Query<'w, 's, (Entity, &'static Name, &'static Transform), (Added<Name>, Without<Mesh3d>)>;
pub fn bind_legs(mut commands: Commands, nodes: NewBoneNodes) {
    for (e, name, t) in &nodes {
        // Primitive names can equal the bones above them. Never animate both.
        if matches!(
            name.as_str(),
            "Body"
                | "Head"
                | "Neck"
                | "Leg1"
                | "Leg2"
                | "Leg3"
                | "Leg4"
                | "Tail1"
                | "Tail2"
                | "Jaw"
                | "Wing1"
                | "Wing2"
        ) {
            commands.entity(e).insert(Bone {
                rest: *t,
                name: name.to_string(),
            });
            if name.as_str().starts_with("Leg") {
                commands.entity(e).insert(Leg);
            }
        }
    }
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    time: Res<'w, Time>,
    client: Res<'w, Client>,
    terrain: Res<'w, sc_world::terrain::Terrain>,
    game: Res<'w, sc_client::Session>,
    assets: Res<'w, AssetServer>,
    catalog: Res<'w, sc_world::catalog::Catalog>,
    diagnostics: ResMut<'w, Diagnostics>,
}
type AnimatedNodes<'w, 's> =
    Query<'w, 's, (Entity, &'static mut Transform, &'static Bone), Without<Grazer>>;
#[derive(bevy::ecs::system::SystemParam)]
pub struct Materials<'w, 's> {
    assets: ResMut<'w, Assets<FogMaterial>>,
    meshes: Query<
        'w,
        's,
        (Entity, &'static mut MeshMaterial3d<FogMaterial>),
        (With<Mesh3d>, Added<MeshMaterial3d<FogMaterial>>),
    >,
}
pub fn update(
    mut commands: Commands,
    view: View,
    mut herd: Query<(Entity, &mut Transform, &mut Grazer)>,
    mut nodes: AnimatedNodes,
    parents: Query<&ChildOf>,
    mut materials: Materials,
) {
    let View {
        time,
        client,
        terrain,
        game,
        assets,
        catalog,
        mut diagnostics,
    } = view;
    *diagnostics = Diagnostics::default();
    let by_id: std::collections::HashMap<u64, usize> = client
        .creatures
        .iter()
        .enumerate()
        .map(|(i, v)| (v.id, i))
        .collect();
    let pose = |v: &sc_world::protocol::CreatureView| {
        v.pose.clone().unwrap_or_else(|| sc_world::creature_model::View {
            opacity: 1.,
            ..default()
        })
    };
    let rotation = |v: &sc_world::protocol::CreatureView| {
        let yaw = Quat::from_rotation_y(v.yaw);
        if v.model == "Boat"
            && let Some(body) = catalog.bodies.get(&v.model)
            && let Some((surface, fluid)) =
                sc_world::fluids::surface(&terrain, Vec3::from_array(v.position).floor().as_ivec3())
            && sc_world::fluids::is_water(fluid)
            && (0. ..body.size[1]).contains(&(surface - v.position[1]))
        {
            let sway = sc_world::locomotion::water_sway(body.mass, game.elapsed);
            yaw * Quat::from_rotation_x(0.04 * sway)
        } else {
            yaw
        }
    };
    let seat = |v: &sc_world::protocol::CreatureView| {
        let profiles = &catalog.database_profiles().ok()?.riding;
        Some(Seat {
            mount: v.id,
            offset: profiles.seat(profiles.mounts.get(&v.model)?),
        })
    };
    let mut present_ids = std::collections::HashSet::with_capacity(by_id.len());
    for (e, mut t, mut animal) in &mut herd {
        if let Some(v) = by_id.get(&animal.id).map(|&i| &client.creatures[i]) {
            present_ids.insert(animal.id);
            let blend = (time.delta_secs() * 15.).min(1.);
            t.translation = t.translation.lerp(Vec3::from_array(v.position), blend);
            t.rotation = t.rotation.slerp(rotation(v), blend);
            if animal.template != v.model {
                if let Some(seat) = seat(v) {
                    commands.entity(e).insert(seat);
                } else {
                    commands.entity(e).remove::<Seat>();
                }
                animal.template.clone_from(&v.model);
                animal.texture = texture(&assets, &v.model);
            }
            animal.alive = v.health > 0.;
            animal.pose = pose(v);
        } else {
            for owned in &animal.materials {
                materials.assets.remove(owned.handle.id());
            }
            commands.entity(e).despawn();
        }
    }
    for v in &client.creatures {
        if present_ids.contains(&v.id) {
            continue;
        }
        let mut root = commands.spawn((
            Name::new(v.model.clone()),
            WorldAssetRoot(assets.load(format!(
                "imported/Models/{}.glb#Scene0",
                crate::creature_visual::model(&v.model)
            ))),
            Transform::from_translation(Vec3::from_array(v.position))
                .with_rotation(rotation(v)),
            Grazer {
                id: v.id,
                template: v.model.clone(),
                texture: texture(&assets, &v.model),
                height: catalog.bodies.get(&v.model).map_or(1., |p| p.size[1]),
                alive: v.health > 0.,
                pose: pose(v),
                materials: Vec::new(),
            },
        ));
        if let Some(seat) = seat(v) {
            root.insert(seat);
        }
    }
    for (e, mut t, bone) in &mut nodes {
        let Some((_, _, animal)) = parents.iter_ancestors(e).find_map(|id| herd.get(id).ok())
        else {
            continue;
        };
        *t = Transform::from_matrix(sc_world::corpse_pose::apply(
            bone.rest.to_matrix(),
            animal.pose.delta(&bone.name, animal.height),
        ));
        if animal.alive {
            diagnostics.living_bones += 1;
        } else {
            diagnostics.dead_bones += 1;
            if bone.name == "Body" && animal.pose.death >= 0.99 {
                diagnostics.laid_bodies += 1;
            }
        }
    }
    for (e, mut mesh) in &mut materials.meshes {
        let Some(root) = parents.iter_ancestors(e).find(|id| herd.contains(*id)) else {
            continue;
        };
        let Ok((_, _, mut animal)) = herd.get_mut(root) else {
            continue;
        };
        if animal.materials.iter().any(|m| m.handle.id() == mesh.id()) {
            continue;
        }
        if let Some(owned) = animal.materials.iter().find(|m| m.source == mesh.id()) {
            mesh.0 = owned.handle.clone();
            continue;
        }
        if let Some(base) = materials.assets.get(&mesh.0).cloned() {
            let owned = OwnedMaterial {
                source: mesh.id(),
                color: base.base.base_color,
                alpha: base.base.alpha_mode,
                handle: materials.assets.add(base),
            };
            mesh.0 = owned.handle.clone();
            animal.materials.push(owned);
        }
    }
    for (_, _, animal) in &herd {
        for owned in &animal.materials {
            let tint = owned.color.to_linear();
            let injury = animal.pose.injury;
            let opacity = animal.pose.opacity;
            let color = Color::linear_rgba(
                tint.red,
                tint.green * (1. - injury),
                tint.blue * (1. - injury),
                tint.alpha * opacity,
            );
            let alpha_mode = if opacity < 1. {
                AlphaMode::Premultiplied
            } else {
                owned.alpha
            };
            let Some(mut material) = materials.assets.get_mut(&owned.handle) else {
                continue;
            };
            let texture_changed = animal
                .texture
                .as_ref()
                .is_some_and(|texture| material.base.base_color_texture.as_ref() != Some(texture));
            // A tracked write prepares the full GPU material again, including its buffers.
            if texture_changed
                || material.base.base_color != color
                || material.base.alpha_mode != alpha_mode
            {
                if texture_changed {
                    material.base.base_color_texture.clone_from(&animal.texture);
                }
                material.base.base_color = color;
                material.base.alpha_mode = alpha_mode;
            }
            diagnostics.material_instances += 1;
            if opacity < 1. {
                diagnostics.fading_materials += 1;
            }
            if injury > 0. {
                diagnostics.injured_materials += 1;
            }
        }
    }
}

fn texture(assets: &AssetServer, template: &str) -> Option<Handle<Image>> {
    crate::creature_visual::texture(template)
        .map(|texture| assets.load(format!("imported/{texture}.png")))
}

/// Release per-animal materials along with the model tree when changing worlds.
pub fn clear(world: &mut World) {
    let owned: Vec<_> = world
        .query::<(Entity, &Grazer)>()
        .iter(world)
        .map(|(entity, grazer)| {
            (
                entity,
                grazer
                    .materials
                    .iter()
                    .map(|m| m.handle.id())
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    for (entity, materials) in owned {
        for material in materials {
            world
                .resource_mut::<Assets<crate::air_fog_view::FogMaterial>>()
                .remove(material);
        }
        world.despawn(entity);
    }
}
