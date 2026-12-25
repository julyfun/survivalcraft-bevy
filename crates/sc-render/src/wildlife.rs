//! Read-only authoritative creature pose; per-animal injury/fade materials.
use crate::{air_fog_view::FogMaterial, item_lighting::ModelLight};
use bevy::{platform::time::Instant, prelude::*};
use sc_client::{
    camera_motion::{Sample, Seat, Segment},
    client::Client,
};
use sc_world::{
    creature_model::{Rig, View as Pose},
    creature_roaming::normalize_angle,
    protocol::CreatureView,
};

#[derive(Clone, PartialEq)]
struct Frame {
    position: Vec3,
    yaw: f32,
    pose: Pose,
}

impl From<&CreatureView> for Frame {
    fn from(v: &CreatureView) -> Self {
        Self {
            position: v.position.into(),
            yaw: v.yaw,
            pose: v.pose.clone().unwrap_or_else(|| Pose {
                opacity: 1.,
                ..default()
            }),
        }
    }
}

impl Sample for Frame {
    fn position(&self) -> Vec3 {
        self.position
    }

    fn blend(&self, target: &Self, alpha: f32) -> Self {
        fn blend_array<const N: usize>(a: [f32; N], b: [f32; N], t: f32) -> [f32; N] {
            std::array::from_fn(|i| a[i].lerp(b[i], t))
        }
        let a = &self.pose;
        let mut pose = target.pose.clone();
        pose.bob = a.bob.lerp(pose.bob, alpha);
        pose.head = blend_array(a.head, pose.head, alpha);
        pose.neck = blend_array(a.neck, pose.neck, alpha);
        pose.legs = blend_array(a.legs, pose.legs, alpha);
        pose.death = a.death.lerp(pose.death, alpha);
        pose.pitch = a.pitch.lerp(pose.pitch, alpha);
        match (&a.rig, &mut pose.rig) {
            (Some(Rig::Bird(a)), Some(Rig::Bird(b))) => {
                b.offset = blend_array(a.offset, b.offset, alpha);
                b.pitch = a.pitch.lerp(b.pitch, alpha);
                b.head = blend_array(a.head, b.head, alpha);
                b.neck = blend_array(a.neck, b.neck, alpha);
                b.wing = a.wing.lerp(b.wing, alpha);
                b.legs = blend_array(a.legs, b.legs, alpha);
            }
            (Some(Rig::Fish(a)), Some(Rig::Fish(b))) => {
                b.offset = a.offset.lerp(b.offset, alpha);
                b.roll = a.roll.lerp(b.roll, alpha);
                b.jaw = a.jaw.lerp(b.jaw, alpha);
                for (from, to) in a.tails.iter().zip(&mut b.tails) {
                    *to = blend_array(*from, *to, alpha);
                }
            }
            _ => {}
        }
        Self {
            position: self.position.lerp(target.position, alpha),
            yaw: self.yaw + normalize_angle(target.yaw - self.yaw) * alpha,
            pose,
        }
    }
}

#[derive(Component)]
pub struct Grazer {
    id: u64,
    height: f32,
    light: ModelLight,
    pub(crate) template: String,
    texture: Option<Handle<Image>>,
    alive: bool,
    motion: Segment<Frame>,
    pose: Pose,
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
    pub fn pose(&self) -> &Pose {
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
pub fn bind_bones(mut commands: Commands, nodes: NewBoneNodes) {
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
                | "Hand1"
                | "Hand2"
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
type FogMeshQuery<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static mut MeshMaterial3d<FogMaterial>),
    (With<Mesh3d>, Added<MeshMaterial3d<FogMaterial>>),
>;
#[derive(bevy::ecs::system::SystemParam)]
pub struct Materials<'w, 's> {
    assets: ResMut<'w, Assets<FogMaterial>>,
    meshes: FogMeshQuery<'w, 's>,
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
    let now = Instant::now();
    let elapsed = time.elapsed_secs_f64();
    let probe = |position: Vec3, height: f32| position + Vec3::Y * (0.95 * height);
    let rotation = |v: &CreatureView, yaw: f32, pitch: f32| {
        let yaw = Quat::from_rotation_y(yaw);
        if v.model == "Boat"
            && let Some(body) = catalog.creatures.bodies.get(&v.model)
            && let Some((surface, fluid)) =
                sc_world::fluids::surface(&terrain, Vec3::from_array(v.position).floor().as_ivec3())
            && sc_world::fluids::is_water(fluid)
            && (0. ..body.size[1]).contains(&(surface - v.position[1]))
        {
            let sway = sc_world::locomotion::water_sway(body.mass, game.elapsed);
            yaw * Quat::from_rotation_x(0.04 * sway)
        } else if pitch != 0. {
            yaw * Quat::from_rotation_x(pitch)
        } else {
            yaw
        }
    };
    let placed = |position: Vec3, height: f32, rot: Quat, pitch: f32| {
        let pivot = Vec3::Y * (0.5 * height);
        if pitch != 0. {
            position + pivot - rot * pivot
        } else {
            position
        }
    };
    let seat = |v: &CreatureView| {
        let creatures = &catalog.creatures;
        Some(Seat {
            mount: v.id,
            offset: creatures.seat(creatures.mounts.get(&v.model)?),
        })
    };
    let mut present_ids = std::collections::HashSet::with_capacity(by_id.len());
    for (e, mut t, mut animal) in &mut herd {
        if let Some(v) = by_id.get(&animal.id).map(|&i| &client.creatures[i])
            && (animal.template == v.model
                || crate::creature_visual::model(&catalog, &animal.template)
                    == crate::creature_visual::model(&catalog, &v.model))
        {
            let target = Frame::from(v);
            if animal.template == v.model {
                animal.motion.push(target, client.tick, now);
            } else {
                animal.motion = Segment::new(target, client.tick, now);
                if let Some(seat) = seat(v) {
                    commands.entity(e).insert(seat);
                } else {
                    commands.entity(e).remove::<Seat>();
                }
                animal.template.clone_from(&v.model);
                animal.texture = texture(&assets, &catalog, &v.model);
            }
            present_ids.insert(animal.id);
            let frame = animal.motion.sample(now);
            let rot = rotation(v, frame.yaw, frame.pose.pitch);
            t.translation = placed(frame.position, animal.height, rot, frame.pose.pitch);
            t.rotation = rot;
            let point = probe(frame.position, animal.height);
            animal.light.update(&terrain, point, elapsed);
            animal.alive = v.health > 0.;
            animal.pose = frame.pose;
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
        let frame = Frame::from(v);
        let height = catalog.creatures.bodies.get(&v.model).map_or(1., |p| p.size[1]);
        let rot = rotation(v, frame.yaw, frame.pose.pitch);
        let translation = placed(frame.position, height, rot, frame.pose.pitch);
        let mut root = commands.spawn((
            Name::new(v.model.clone()),
            WorldAssetRoot(assets.load(format!(
                "imported/Models/{}.glb#Scene0",
                crate::creature_visual::model(&catalog, &v.model)
            ))),
            Transform::from_translation(translation).with_rotation(rot),
            // Scene meshes can render before the first pose and per-instance materials are bound.
            Visibility::Hidden,
            Grazer {
                id: v.id,
                template: v.model.clone(),
                texture: texture(&assets, &catalog, &v.model),
                height,
                light: ModelLight::new(&terrain, probe(frame.position, height), elapsed),
                alive: v.health > 0.,
                pose: frame.pose.clone(),
                motion: Segment::new(frame, client.tick, now),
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
            if animal.materials.is_empty() {
                commands.entity(root).insert(Visibility::Inherited);
            }
            animal.materials.push(owned);
        }
    }
    for (_, _, animal) in &herd {
        let light = animal.light.tint;
        let injury = animal.pose.injury;
        let opacity = animal.pose.opacity;
        for owned in &animal.materials {
            let tint = owned.color.to_linear();
            let color = Color::linear_rgba(
                tint.red * light.red,
                tint.green * light.green * (1. - injury),
                tint.blue * light.blue * (1. - injury),
                tint.alpha * opacity,
            );
            let alpha_mode = if opacity < 1. {
                AlphaMode::Blend
            } else {
                owned.alpha
            };
            let Some(mut material) = materials.assets.get_mut(&owned.handle) else {
                continue;
            };
            let texture_changed = animal.texture.as_ref().is_some_and(|texture| {
                material.base.base_color_texture.as_ref() != Some(texture)
                    && assets.is_loaded_with_dependencies(texture.id())
            });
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

fn texture(
    assets: &AssetServer,
    catalog: &sc_world::catalog::Catalog,
    template: &str,
) -> Option<Handle<Image>> {
    crate::creature_visual::texture(catalog, template)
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
