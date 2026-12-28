//! Read-only authoritative creature pose; per-animal injury/fade materials and glTF animation playback.
use crate::{air_fog_view::FogMaterial, item_lighting::ModelLight};
use bevy::{
    gltf::GltfAssetLabel,
    platform::time::Instant,
    prelude::*,
};
use sc_client::{
    camera_motion::{Sample, Seat, Segment},
    client::Client,
};
use sc_world::{
    creatures::model::{Rig, View as Pose},
    creatures::roaming::normalize_angle,
    creatures::GltfAnimations,
    protocol::CreatureView,
};
use std::{collections::HashMap, time::Duration};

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

struct CachedAnimGraph {
    graph: Handle<AnimationGraph>,
    nodes: [AnimationNodeIndex; 3],
}

/// Shared `AnimationGraph` cache so all instances of a glTF creature share one graph.
#[derive(Resource, Default)]
pub struct AnimGraphs(HashMap<(String, [u32; 3]), CachedAnimGraph>);

impl AnimGraphs {
    fn get_or_load(
        &mut self,
        assets: &AssetServer,
        graphs: &mut Assets<AnimationGraph>,
        glb_path: &str,
        anims: GltfAnimations,
    ) -> (&Handle<AnimationGraph>, [AnimationNodeIndex; 3]) {
        let key = (glb_path.to_owned(), [anims.idle, anims.walk, anims.run]);
        let entry = self.0.entry(key).or_insert_with(|| {
            let clips = [
                assets.load(GltfAssetLabel::Animation(anims.idle as usize).from_asset(glb_path.to_owned())),
                assets.load(GltfAssetLabel::Animation(anims.walk as usize).from_asset(glb_path.to_owned())),
                assets.load(GltfAssetLabel::Animation(anims.run as usize).from_asset(glb_path.to_owned())),
            ];
            let (graph, indices) = AnimationGraph::from_clips(clips);
            CachedAnimGraph {
                graph: graphs.add(graph),
                nodes: [indices[0], indices[1], indices[2]],
            }
        });
        (&entry.graph, entry.nodes)
    }
}

#[derive(Component)]
pub struct Grazer {
    id: u64,
    height: f32,
    light: ModelLight,
    pub(crate) template: String,
    texture: Option<Handle<Image>>,
    scale: f32,
    yaw_offset: f32,
    anim_binding: Option<(Handle<AnimationGraph>, [AnimationNodeIndex; 3])>,
    last_pos: Vec3,
    speed: f32,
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
type AnimPlayerQuery<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static mut AnimationPlayer, Option<&'static mut AnimationTransitions>),
>;
#[derive(bevy::ecs::system::SystemParam)]
pub struct Animations<'w, 's> {
    cache: ResMut<'w, AnimGraphs>,
    graphs: ResMut<'w, Assets<AnimationGraph>>,
    players: AnimPlayerQuery<'w, 's>,
}
fn gltf_rotation(yaw: f32, pitch: f32, yaw_offset: f32, death: f32, death_side: f32, gltf_anim: bool) -> Quat {
    let mut rot = Quat::from_rotation_y(yaw);
    if pitch != 0. {
        rot *= Quat::from_rotation_x(pitch);
    }
    if gltf_anim && death > 0. {
        let side = if death_side > 0. { 1. } else { -1. };
        rot *= Quat::from_rotation_z(death * std::f32::consts::FRAC_PI_2 * side);
    }
    // Apply glTF forward-axis alignment in model-local space so canonical pitch/roll stay upright.
    if yaw_offset != 0. {
        rot *= Quat::from_rotation_y(yaw_offset);
    }
    rot
}

fn placed_position(position: Vec3, height: f32, rot: Quat, pitch: f32, death: f32, gltf_anim: bool) -> Vec3 {
    if gltf_anim && death > 0. {
        // Match corpse_pose::body_delta so a rolled glTF mesh rests on the ground instead of hovering.
        position + Vec3::Y * (0.2 * height * death) + rot * (Vec3::Y * (-0.5 * height * death))
    } else if pitch != 0. {
        let pivot = Vec3::Y * (0.5 * height);
        position + pivot - rot * pivot
    } else {
        position
    }
}

pub fn update(
    mut commands: Commands,
    view: View,
    mut herd: Query<(Entity, &mut Transform, &mut Grazer)>,
    mut nodes: AnimatedNodes,
    parents: Query<&ChildOf>,
    mut materials: Materials,
    mut anims: Animations,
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
    let dt = time.delta_secs();
    let probe = |position: Vec3, height: f32| position + Vec3::Y * (0.95 * height);
    let rotation =
        |v: &CreatureView,
         yaw: f32,
         pitch: f32,
         yaw_offset: f32,
         death: f32,
         death_side: f32,
         gltf_anim: bool| {
            if v.model == "Boat"
                && let Some(body) = catalog.creatures.bodies.get(&v.model)
                && let Some((surface, fluid)) = sc_world::fluids::surface(
                    &terrain,
                    Vec3::from_array(v.position).floor().as_ivec3(),
                )
                && sc_world::fluids::is_water(fluid)
                && (0. ..body.size[1]).contains(&(surface - v.position[1]))
            {
                let sway = sc_world::locomotion::water_sway(body.mass, game.elapsed);
                Quat::from_rotation_y(yaw)
                    * Quat::from_rotation_x(0.04 * sway)
                    * Quat::from_rotation_y(yaw_offset)
            } else {
                gltf_rotation(yaw, pitch, yaw_offset, death, death_side, gltf_anim)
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
            && animal.template == v.model
        {
            animal.motion.push(Frame::from(v), client.tick, now);
            present_ids.insert(animal.id);
            let frame = animal.motion.sample(now);
            let gltf_anim = animal.anim_binding.is_some();
            if gltf_anim && dt > 1e-4 {
                let delta = frame.position - animal.last_pos;
                let dist = if frame.pose.pitch.abs() > 0.1 {
                    delta.length()
                } else {
                    delta.xz().length()
                };
                if dist < 4.0 {
                    let inst = dist / dt;
                    animal.speed += (12. * dt).min(1.) * (inst - animal.speed);
                }
                animal.last_pos = frame.position;
            }
            let rot = rotation(
                v,
                frame.yaw,
                frame.pose.pitch,
                animal.yaw_offset,
                frame.pose.death,
                frame.pose.death_side,
                gltf_anim,
            );
            t.translation = placed_position(
                frame.position,
                animal.height,
                rot,
                frame.pose.pitch,
                frame.pose.death,
                gltf_anim,
            );
            t.rotation = rot;
            t.scale = Vec3::splat(animal.scale);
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
        let scale = crate::creature_visual::scale(&catalog, &v.model);
        let yaw_offset = crate::creature_visual::yaw_offset(&catalog, &v.model);
        let anim_binding = crate::creature_visual::animations(&catalog, &v.model).map(|spec| {
            let glb_path = crate::creature_visual::model_glb_path(&catalog, &v.model);
            let (graph, nodes) = anims
                .cache
                .get_or_load(&assets, &mut anims.graphs, &glb_path, spec);
            (graph.clone(), nodes)
        });
        let gltf_anim = anim_binding.is_some();
        let rot = rotation(
            v,
            frame.yaw,
            frame.pose.pitch,
            yaw_offset,
            frame.pose.death,
            frame.pose.death_side,
            gltf_anim,
        );
        let translation = placed_position(
            frame.position,
            height,
            rot,
            frame.pose.pitch,
            frame.pose.death,
            gltf_anim,
        );
        let mut root = commands.spawn((
            Name::new(v.model.clone()),
            WorldAssetRoot(
                assets.load(crate::creature_visual::model_asset_path(&catalog, &v.model)),
            ),
            Transform::from_translation(translation)
                .with_rotation(rot)
                .with_scale(Vec3::splat(scale)),
            // Scene meshes can render before the first pose and per-instance materials are bound.
            Visibility::Hidden,
            Grazer {
                id: v.id,
                template: v.model.clone(),
                texture: texture(&assets, &catalog, &v.model),
                scale,
                yaw_offset,
                anim_binding,
                last_pos: frame.position,
                speed: 0.,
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
        if !present_ids.contains(&animal.id) {
            continue;
        }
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
    for (e, mut player, transitions) in &mut anims.players {
        let Some(root) = parents.iter_ancestors(e).find(|id| herd.contains(*id)) else {
            continue;
        };
        let Ok((_, _, animal)) = herd.get(root) else {
            continue;
        };
        if !present_ids.contains(&animal.id) {
            continue;
        }
        let Some((graph, nodes)) = animal.anim_binding.as_ref() else {
            continue;
        };
        let Some(mut transitions) = transitions else {
            let mut created = AnimationTransitions::new();
            let anim = created.play(&mut player, nodes[0], Duration::ZERO).repeat();
            if !animal.alive {
                anim.pause();
            }
            commands
                .entity(e)
                .try_insert((AnimationGraphHandle(graph.clone()), created));
            continue;
        };
        if !animal.alive {
            player.pause_all();
            continue;
        }
        let (clip, playback_speed): (usize, f32) = if animal.speed >= 2.8 || animal.pose.gait == 2 {
            (2, (animal.speed / 3.8).clamp(0.85, 1.75))
        } else if animal.speed >= 0.15 {
            (1, (animal.speed / 1.8).clamp(0.75, 1.55))
        } else {
            (0, 1.0)
        };
        let node = nodes[clip];
        if transitions.get_main_animation() != Some(node) {
            transitions
                .play(&mut player, node, Duration::from_millis(200))
                .repeat()
                .set_speed(playback_speed);
        } else if let Some(active) = player.animation_mut(node) {
            if active.is_paused() {
                active.resume();
            }
            active.set_speed(playback_speed);
        }
    }
    for (e, mut mesh) in &mut materials.meshes {
        let Some(root) = parents.iter_ancestors(e).find(|id| herd.contains(*id)) else {
            continue;
        };
        let Ok((_, _, mut animal)) = herd.get_mut(root) else {
            continue;
        };
        if !present_ids.contains(&animal.id) {
            continue;
        }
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
    crate::creature_visual::texture_asset_path(catalog, template).map(|path| assets.load(path))
}

/// Release per-animal materials and cached animation graphs along with the model tree when changing worlds.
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
    if let Some(mut graphs) = world.get_resource_mut::<AnimGraphs>() {
        let ids: Vec<_> = graphs.0.drain().map(|(_, entry)| entry.graph.id()).collect();
        if let Some(mut assets) = world.get_resource_mut::<Assets<AnimationGraph>>() {
            for id in ids {
                assets.remove(id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gltf_rotation_and_death_grounding_match_canonical_frame() {
        let climb = gltf_rotation(0., std::f32::consts::FRAC_PI_2, std::f32::consts::PI, 0., 1., true);
        let nose = climb * Vec3::Z;
        assert!((nose - Vec3::Y).length() < 1e-4, "climbing nose should point up, got {nose}");

        let death_pos = gltf_rotation(0., 0., std::f32::consts::PI, 1., 1., true);
        let death_neg = gltf_rotation(0., 0., std::f32::consts::PI, 1., -1., true);
        assert!(((death_pos * Vec3::Y).x + 1.).abs() < 1e-4);
        assert!(((death_neg * Vec3::Y).x - 1.).abs() < 1e-4);

        let base = Vec3::new(0., 65., 0.);
        let height = 0.65;
        let t = placed_position(base, height, death_pos, 0., 1., true);
        // Body centerline (y = 0.5 * height) should sit at 0.2 * height above base after rolling.
        let center_after = t + death_pos * (Vec3::Y * (0.5 * height));
        assert!((center_after.y - (base.y + 0.2 * height)).abs() < 1e-4);
        assert!(center_after.x.abs() < 1e-4 && center_after.z.abs() < 1e-4);
    }
}
