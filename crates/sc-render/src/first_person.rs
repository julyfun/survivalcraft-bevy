use crate::render::{CORNERS, tile};
#[cfg(not(target_arch = "wasm32"))]
use bevy::camera::visibility::NoFrustumCulling;
use bevy::{
    asset::RenderAssetUsages,
    camera::{CameraOutputMode, RenderTarget, visibility::RenderLayers},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
    render::render_resource::BlendState,
    window::WindowRef,
};
use sc_client::{Player, Session, client::Client};
use sc_world::{catalog::Catalog, creatures::roaming::normalize_angle, riding::RidingView};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

pub const LAYER: usize = 4;
const HAND_FAR: f32 = 16.;

pub fn world_projection() -> Projection {
    projection(crate::render::horizon::far(0.))
}

fn projection(far: f32) -> Projection {
    Projection::Perspective(PerspectiveProjection {
        fov: 80f32.to_radians(),
        near: 0.1,
        far,
        ..default()
    })
}

#[derive(Resource, Default)]
pub struct AimPose {
    offset: Vec3,
    rotation: Vec3,
    poke: sc_client::bridge::PokePhase,
    last_look: Option<Vec2>,
    lag: Vec2,
}

impl AimPose {
    fn look_lag(&mut self, rotation: Quat, ready: bool, dt: f32) -> Transform {
        if !ready {
            self.last_look = None;
            self.lag = Vec2::ZERO;
        } else if dt > 0. {
            let (yaw, pitch, _) = rotation.to_euler(EulerRot::YXZ);
            let look = Vec2::new(yaw, pitch);
            self.lag *= 0.2_f32.powf(dt);
            if let Some(last) = self.last_look.replace(look) {
                let delta = (look - last).map(normalize_angle);
                self.lag = (self.lag - 0.08 * delta).clamp(Vec2::splat(-0.1), Vec2::splat(0.1));
            }
        }
        Transform::from_rotation(Quat::from_euler(EulerRot::YXZ, self.lag.x, self.lag.y, 0.))
    }
}

fn bobbing(player: &Player, client: &Client) -> Transform {
    if let Some(id) = client.riding.and_then(RidingView::seated)
        && let Some(pose) = client
            .creatures
            .iter()
            .find(|c| c.id == id)
            .and_then(|c| c.pose.as_ref())
    {
        let wave = (pose.phase * TAU + 0.5).sin();
        return Transform::from_xyz(0., 0.02 * wave, 0.02 * wave)
            .with_rotation(Quat::from_rotation_x(0.05 * wave));
    }
    let phase = player.bob.phase.movement * TAU;
    let wave = phase.sin();
    let bob = Vec3::new(0.03 * wave, 0.02 * (2. * phase).sin(), 0.02 * wave);
    Transform::from_translation(bob).with_rotation(Quat::from_rotation_z(bob.x))
}

#[derive(Component)]
pub struct FirstPersonCamera;
#[derive(Component)]
pub struct Hand;
#[derive(Component)]
pub struct SupportHand;
#[derive(Component)]
pub struct Held {
    needle: Option<Entity>,
}
#[derive(Component)]
pub struct DiggingCracks;
#[derive(Resource)]
pub struct MiningOverlay {
    entity: Entity,
    stages: [Handle<crate::weather_splash_view::SplashMaterial>; 8],
    target: Option<(IVec3, u32, u64)>,
    hand_mesh: Handle<Mesh>,
    hand_material: Handle<StandardMaterial>,
    hand_skin: String,
    held_material: Handle<crate::air_fog_view::FogMaterial>,
    #[cfg(not(target_arch = "wasm32"))]
    warmup: Option<[Entity; 4]>,
}

// Keep first-person models in the sun layer without casting shadows into the world.
fn overlay_mesh(mesh: Handle<Mesh>) -> impl Bundle {
    (Mesh3d(mesh), RenderLayers::layer(LAYER), NotShadowCaster)
}

fn spawn_camera_attachments(
    commands: &mut Commands,
    camera: Entity,
    hand_mesh: Handle<Mesh>,
    hand_material: Handle<StandardMaterial>,
    held_material: Handle<crate::air_fog_view::FogMaterial>,
) {
    commands.spawn((
        ChildOf(camera),
        FirstPersonCamera,
        Camera3d::default(),
        Camera {
            order: 1,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        Msaa::Off,
        bevy::light::cluster::ClusterConfig::Single,
        Tonemapping::None,
        DebandDither::Disabled,
        projection(HAND_FAR),
        Transform::IDENTITY,
        RenderLayers::layer(LAYER),
    ));
    let arm = || (
        ChildOf(camera),
        overlay_mesh(hand_mesh.clone()),
        MeshMaterial3d(hand_material.clone()),
        Transform::default(),
    );
    commands.spawn((arm(), Hand, Visibility::Visible));
    commands.spawn((arm(), SupportHand, Visibility::Hidden));
    commands.spawn((
        ChildOf(camera),
        Held { needle: None },
        overlay_mesh(Handle::default()),
        MeshMaterial3d(held_material),
        Visibility::Hidden,
    ));
}
#[expect(
    clippy::type_complexity,
    reason = "syncs main player camera state to the first-person overlay camera"
)]
pub fn sync_overlay_camera(
    main: Option<
        Single<
            (&mut Camera, Ref<RenderTarget>, Ref<Projection>, Ref<Msaa>, Has<bevy::camera::Hdr>),
            (With<Player>, Without<FirstPersonCamera>),
        >,
    >,
    mut ui: Query<
        (&mut Camera, &RenderTarget, &Msaa),
        (
            With<IsDefaultUiCamera>,
            Without<Player>,
            Without<FirstPersonCamera>,
        ),
    >,
    mut overlay: Query<(
        &mut Camera,
        &mut RenderTarget,
        &mut Projection,
        &mut Msaa,
        Ref<FirstPersonCamera>,
    ), Without<IsDefaultUiCamera>>,
    hand: Query<&Visibility, With<Hand>>,
    held: Query<&Visibility, With<Held>>,
) {
    let Some(main) = main else {
        if let Ok((mut camera, _, _)) = ui.single_mut()
            && !matches!(camera.output_mode, CameraOutputMode::Write { blend_state: None, clear_color: ClearColorConfig::Default })
        {
            camera.output_mode = default();
        }
        return;
    };
    let (mut main_cam, main_target, main_proj, main_msaa, main_hdr) = main.into_inner();
    // Only the final UI camera needs to present the shared window texture.
    let primary =
        |target: &RenderTarget| matches!(target, RenderTarget::Window(WindowRef::Primary));
    let shared = !main_hdr && *main_msaa == Msaa::Off
        && primary(&main_target)
        && ui.single().is_ok_and(|(camera, target, msaa)| {
            camera.is_active
                && camera.order > 1
                && primary(target)
                && *msaa == Msaa::Off
                && matches!(camera.output_mode, CameraOutputMode::Write { .. })
        });
    if shared != matches!(main_cam.output_mode, CameraOutputMode::Skip) {
        main_cam.output_mode = if shared {
            CameraOutputMode::Skip
        } else {
            default()
        };
    }
    let visible = hand.iter().any(|v| *v != Visibility::Hidden)
        || held.iter().any(|v| *v != Visibility::Hidden);
    let active = main_cam.is_active && visible;
    if let Ok((mut camera, _, _)) = ui.single_mut() {
        if main_hdr {
            if !matches!(camera.output_mode, CameraOutputMode::Write { blend_state: Some(BlendState::ALPHA_BLENDING), clear_color: ClearColorConfig::None }) {
                camera.output_mode = CameraOutputMode::Write { blend_state: Some(BlendState::ALPHA_BLENDING), clear_color: ClearColorConfig::None };
            }
            let needs_clear = !active;
            if needs_clear && !matches!(camera.clear_color, ClearColorConfig::Custom(color) if color == Color::NONE) {
                camera.clear_color = ClearColorConfig::Custom(Color::NONE);
            } else if !needs_clear && !matches!(camera.clear_color, ClearColorConfig::None) {
                camera.clear_color = ClearColorConfig::None;
            }
        } else {
            if !matches!(camera.output_mode, CameraOutputMode::Write { blend_state: None, clear_color: ClearColorConfig::Default }) {
                camera.output_mode = default();
            }
            if !matches!(camera.clear_color, ClearColorConfig::None) {
                camera.clear_color = ClearColorConfig::None;
            }
        }
    }
    for (mut cam, mut target, mut proj, mut msaa, marker) in &mut overlay {
        let added = marker.is_added();
        if cam.is_active != active {
            cam.is_active = active;
        }
        if added || main_cam.is_changed() {
            cam.viewport.clone_from(&main_cam.viewport);
        }
        let overlay_skip = main_hdr || shared;
        if overlay_skip != matches!(cam.output_mode, CameraOutputMode::Skip) {
            cam.output_mode = if overlay_skip { CameraOutputMode::Skip } else { main_cam.output_mode };
        }
        if main_hdr && !matches!(cam.clear_color, ClearColorConfig::Custom(color) if color == Color::NONE) {
            cam.clear_color = ClearColorConfig::Custom(Color::NONE);
        } else if !main_hdr && !matches!(cam.clear_color, ClearColorConfig::None) {
            cam.clear_color = ClearColorConfig::None;
        }
        if added || main_target.is_changed() {
            *target = (*main_target).clone();
        }
        if added || main_proj.is_changed() {
            *proj = (*main_proj).clone();
            if let Projection::Perspective(p) = &mut *proj {
                p.far = HAND_FAR;
            }
        }
        if added || main_msaa.is_changed() {
            *msaa = *main_msaa;
        }
    }
}
pub fn attach_camera(
    mut commands: Commands,
    camera: Single<Entity, With<Player>>,
    hands: Query<(), With<Hand>>,
    overlay: Res<MiningOverlay>,
) {
    if hands.is_empty() {
        spawn_camera_attachments(
            &mut commands,
            *camera,
            overlay.hand_mesh.clone(),
            overlay.hand_material.clone(),
            overlay.held_material.clone(),
        );
    }
}
pub fn setup(
    mut commands: Commands,
    camera: Single<Entity, With<Player>>,
    assets: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut fog_materials: ResMut<Assets<crate::air_fog_view::FogMaterial>>,
    mut particles: ResMut<Assets<crate::weather_splash_view::SplashMaterial>>,
    #[cfg(not(target_arch = "wasm32"))] mut meshes: ResMut<Assets<Mesh>>,
) {
    let hand_material = materials.add(StandardMaterial {
        fog_enabled: false,
        base_color_texture: Some(assets.load("imported/Textures/Creatures/HumanMale1.png")),
        cull_mode: None,
        ..default()
    });
    let hand_mesh = assets.load("imported/Models/FirstPersonHand.glb#Mesh0/Primitive0");
    let atlas = assets.load("imported/Textures/Blocks.png");
    let held = fog_materials.add(held_material(atlas.clone()));
    spawn_camera_attachments(
        &mut commands,
        *camera,
        hand_mesh.clone(),
        hand_material.clone(),
        held.clone(),
    );
    let stages = std::array::from_fn(|i| {
        particles.add(crate::weather_splash_view::cracks_material(
            StandardMaterial {
                base_color_texture: Some(
                    assets
                        .load_builder()
                        .with_settings(|s: &mut ImageLoaderSettings| {
                            s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                                address_mode_u: ImageAddressMode::Repeat,
                                address_mode_v: ImageAddressMode::Repeat,
                                ..ImageSamplerDescriptor::nearest()
                            });
                        })
                        .load(format!("imported/Textures/Cracks{}.png", i + 1)),
                ),
                unlit: true,
                alpha_mode: AlphaMode::Blend,
                ..default()
            },
        ))
    });
    let entity = commands
        .spawn((
            Mesh3d::default(),
            DiggingCracks,
            MeshMaterial3d(stages[0].clone()),
            Visibility::Hidden,
        ))
        .id();
    #[cfg(not(target_arch = "wasm32"))]
    let warmup = {
        // Degenerate meshes queue the exact world-view variants without painting
        // anything. Moving terrain needs both UV sets and vertex colors before
        // its first frame, when it takes over from the static terrain mesh.
        let mut crack = crate::block_debris_view::warmup_mesh();
        crack.insert_attribute(Mesh::ATTRIBUTE_UV_1, vec![[0.; 2]; 4]);
        let moving = commands.spawn((
            Mesh3d(meshes.add(crack.clone())),
            MeshMaterial3d(fog_materials.add(crate::moving_view::material(atlas.clone()))),
            NoFrustumCulling,
            Visibility::Hidden,
        )).id();
        crack.remove_attribute(Mesh::ATTRIBUTE_COLOR);
        let crack = commands
            .spawn((
                Mesh3d(meshes.add(crack)),
                MeshMaterial3d(stages[0].clone()),
                NoFrustumCulling,
                Visibility::Hidden,
            ))
            .id();
        let colored = meshes.add(crate::block_debris_view::warmup_mesh());
        let held = commands
            .spawn((
                overlay_mesh(colored.clone()),
                MeshMaterial3d(held.clone()),
                NoFrustumCulling,
                Visibility::Hidden,
            ))
            .id();
        let drop = commands
            .spawn((
                Mesh3d(colored),
                MeshMaterial3d(particles.add(crate::dropped::material(atlas))),
                NoFrustumCulling,
                Visibility::Hidden,
            ))
            .id();
        [crack, held, drop, moving]
    };
    commands.insert_resource(MiningOverlay {
        entity,
        stages,
        target: None,
        hand_mesh,
        hand_material,
        hand_skin: sc_world::player_profile::texture_path("", false),
        held_material: held,
        #[cfg(not(target_arch = "wasm32"))]
        warmup: Some(warmup),
    });
}
fn held_material(texture: Handle<Image>) -> crate::air_fog_view::FogMaterial {
    crate::air_fog_view::material(StandardMaterial {
        fog_enabled: false,
        base_color_texture: Some(texture),
        alpha_mode: AlphaMode::Mask(0.001),
        unlit: true,
        ..default()
    })
}
pub fn held_mesh(value: u32, mode: crate::draw_models::Mode, catalog: &Catalog) -> Mesh {
    if let Some(mesh) = crate::draw_models::mesh(value, mode) {
        return mesh;
    }
    if let Some(mesh) = crate::item_models::mesh(value) {
        return mesh;
    }
    if let Some(mesh) = crate::render::standalone_shape(value) {
        return mesh;
    }
    let id = (value & 1023) as u16;
    let mut vertices = Vec::new();
    let mut normals = Vec::new();
    let mut uv = Vec::new();
    let mut indices = Vec::new();
    for (face, quad) in CORNERS.iter().enumerate() {
        let slot = if sc_electric::wire_through::supported(value) {
            sc_electric::wire_through::tile(value, face)
        } else if id == 8 || id == 9 {
            tile(id, face)
        } else {
            catalog.blocks.get(&id).map_or(0, |b| u32::from(b.tile))
        };
        let n = [
            Vec3::Z,
            Vec3::X,
            Vec3::NEG_Z,
            Vec3::NEG_X,
            Vec3::Y,
            Vec3::NEG_Y,
        ][face];
        let offset = vertices.len() as u32;
        for (i, &p) in quad.iter().enumerate() {
            vertices.push(p.map(|n| n as f32 - 0.5));
            normals.push(n.to_array());
            let u = if i == 0 || i == 3 { 0.01 } else { 0.99 };
            let v = if i < 2 { 0.99 } else { 0.01 };
            uv.push([
                ((slot % 16) as f32 + u) / 16.,
                ((slot / 16) as f32 + v) / 16.,
            ]);
        }
        indices.extend([
            offset,
            offset + 1,
            offset + 2,
            offset,
            offset + 2,
            offset + 3,
        ]);
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_indices(Indices::U32(indices))
}
// The imported forearm is a box along -Z. The handle crosses the hand one
// half-width back from its end, so the elbow can stay below the view.
fn machete_pose(
    resting: Vec3,
    motion: Transform,
    slash: sc_world::slash::Pose,
) -> (Transform, Transform) {
    const SCALE: f32 = 0.76;
    // Grip near the pommel of the shared [-0.40, -0.23] handle so some wood
    // remains visible between the block hand and the blade.
    let handle = resting - Vec3::Y * 0.38;
    let rest = Vec3::new(0.39, -0.35, -0.58);
    let cut = Vec3::new(
        0.055 - 0.285 * slash.yaw.sin(),
        -0.265 + 0.21 * slash.pitch,
        -0.75 + 0.08 * slash.yaw.abs(),
    );
    let grip = motion.transform_point(rest.lerp(cut, slash.weight));
    let rotation = motion.rotation
        * Quat::from_rotation_z(0.1).slerp(
            Quat::from_euler(
                EulerRot::YXZ,
                slash.yaw * 0.25,
                -0.54 + 0.55 * slash.pitch,
                slash.yaw * 0.82,
            ),
            slash.weight,
        );
    let blade = Transform::from_translation(grip - rotation * (handle * SCALE))
        .with_rotation(rotation)
        .with_scale(Vec3::splat(SCALE));

    (blade, forearm(grip, Vec3::new(0.48, -0.63, -0.12), 0.073))
}

fn forearm(grip: Vec3, elbow: Vec3, radius: f32) -> Transform {
    let arm = grip - elbow;
    let rotation = Quat::from_rotation_arc(Vec3::NEG_Z, arm.normalize());
    let width = (radius * 2.) / 7.874;
    Transform::from_translation(elbow - rotation * (Vec3::X * radius))
        .with_rotation(rotation)
        .with_scale(Vec3::new(width, width, (arm.length() + radius) / 27.559))
}

// Both stocks share the same local axes before the first-person pose is baked.
fn stock_arms(model: &crate::draw_models::Model, held: Transform) -> (Transform, Transform) {
    let [pitch, yaw, roll] = model.first_person_rotation.map(f32::to_radians);
    let stock = held * Transform::from_translation(model.first_person_offset.into())
        .with_rotation(Quat::from_euler(EulerRot::YXZ, yaw, pitch, roll));
    let trigger = stock.transform_point(Vec3::new(0., -0.045, 0.16));
    let support = stock.transform_point(Vec3::new(-0.02, -0.035, -0.14));
    (
        forearm(trigger, Vec3::new(0.48, -0.55, -0.12), 0.055),
        forearm(support, Vec3::new(-0.26, -0.56, -0.14), 0.055),
    )
}

fn gun_carry(client: &Client, bob: Transform, dt: f32) -> Transform {
    let run = client
        .prediction
        .walk_motion(dt)
        .filter(|m| !m.flying && !m.ladder && client.riding.is_none())
        .map_or(0., |m| {
            sc_client::bridge::run_weight((m.velocity - m.standing_velocity).xz().length())
        });
    Transform::from_translation((bob.translation + Vec3::new(-0.14, -0.06, -0.09)) * run)
        .with_rotation(Quat::IDENTITY.slerp(
            bob.rotation * Quat::from_euler(EulerRot::YXZ, 0.63, -0.49, -0.12),
            run,
        ))
}

fn reload_motion(carry: Transform, progress: f32) -> Transform {
    let (turn, pull) = sc_client::bridge::reload_pose(progress);
    let offset = Vec3::new(-0.12 * turn, 0.05 * turn, 0.14 * pull);
    let rotation = Quat::from_euler(EulerRot::YXZ, 0.32 * turn, -0.12 * pull, -0.45 * turn);
    Transform::from_translation(carry.translation * (1. - turn) + offset)
        .with_rotation(carry.rotation.slerp(Quat::IDENTITY, turn) * rotation)
}

fn baked_held_transform(
    resting: Vec3,
    rest_deg: [f32; 3],
    aim_offset: Vec3,
    aim_rotation: Vec3,
    poke_rotation: Quat,
    poke_offset: Vec3,
) -> Transform {
    let rest = Vec3::from_array(rest_deg) * (std::f32::consts::PI / 180.);
    let aim_rot = rest + aim_rotation;
    let delta = Quat::from_euler(EulerRot::YXZ, aim_rot.y, aim_rot.x, aim_rot.z)
        * Quat::from_euler(EulerRot::YXZ, rest.y, rest.x, rest.z).inverse();
    let total = poke_rotation * delta;
    Transform::from_translation(resting + aim_offset + poke_offset - total * resting)
        .with_rotation(total)
}

fn split_compass(mesh: &mut Mesh) -> Mesh {
    // The dial and needle occupy the lower and upper halves of the atlas tile.
    // Both primitives are batched in order in the held model.
    let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
        unreachable!()
    };
    let first = uv.partition_point(|p| p[1] >= 11.5 / 16.) as u32;
    let Some(Indices::U32(indices)) = mesh.indices_mut() else {
        unreachable!()
    };
    let needle = indices.split_off(indices.partition_point(|&i| i < first));
    mesh.clone().with_inserted_indices(Indices::U32(needle))
}

fn compass_transform(
    model: &crate::draw_models::Model,
    camera: &Transform,
    target: [f32; 2],
) -> Transform {
    // The red tip is along +Z before the baked first-person rotation.
    let d = Vec2::from_array(target) - camera.translation.xz();
    let yaw = camera.rotation.to_euler(EulerRot::YXZ).0;
    let angle = d.x.atan2(d.y) - yaw - model.first_person_rotation[1].to_radians();
    let mut transform = Transform::IDENTITY;
    transform.rotate_around(
        model.first_person_offset.into(),
        Quat::from_rotation_y(angle),
    );
    transform
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)] // Bevy system parameters.
pub fn update(
    mut commands: Commands,
    game: Res<Session>,
    client: Res<Client>,
    world: Res<sc_world::terrain::Terrain>,
    time: Res<Time>,
    mut aim_pose: ResMut<AimPose>,
    catalog: Res<Catalog>,
    assets: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut fog_materials: ResMut<Assets<crate::air_fog_view::FogMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut previous: Local<Option<(Entity, u32, u8, u32)>>,
    camera: Single<(&Transform, &Player), (Without<Hand>, Without<SupportHand>, Without<Held>)>,
    mut arms: Query<(&mut Transform, &mut Visibility, Has<Hand>), Or<(With<Hand>, With<SupportHand>)>>,
    mut held: Single<
        (
            Entity,
            &mut Transform,
            &mut Visibility,
            &mut Mesh3d,
            &mut MeshMaterial3d<crate::air_fog_view::FogMaterial>,
            &mut Held,
        ),
        (Without<Hand>, Without<SupportHand>),
    >,
    mut overlay: ResMut<MiningOverlay>,
) {
    let value = game.held();
    let hand_skin = sc_world::player_profile::texture_path(&game.player_skin, game.player_female);
    if overlay.hand_skin != hand_skin {
        if let Some(mut material) = materials.get_mut(&overlay.hand_material) {
            material.base_color_texture = Some(assets.load(format!("imported/{hand_skin}")));
        }
        overlay.hand_skin = hand_skin;
    }
    // Prepare first-person meshes/materials behind the opaque loading screen so
    // their first visible frame does not wait for a new GPU pipeline.
    let loading = game.started && game.page == sc_client::Page::Loading;
    let (camera, player) = camera.into_inner();
    let show_model = game.started
        && (loading || game.world_view_visible())
        && game.health > 0.
        && game.intro.is_none()
        && player.bob.external_eye().is_none()
        && client.active_scope(&game).is_none();
    #[cfg(not(target_arch = "wasm32"))]
    if game.playing {
        if let Some(entities) = overlay.warmup.take() {
            for entity in entities {
                commands.entity(entity).despawn();
            }
        }
    } else if loading && let Some(entities) = overlay.warmup {
        for entity in entities {
            commands.entity(entity).insert(Visibility::Visible);
        }
    }
    let dt = if game.world_view_animating() {
        time.delta_secs()
    } else {
        0.
    };
    let amount = sc_client::bridge::poke_amount(aim_pose.poke.advance(game.poking, dt));
    let slash = client.swing.map(|view| {
        let (yaw, pitch, _) = camera.rotation.to_euler(EulerRot::YXZ);
        let mut pose = view.pose(yaw);
        pose.pitch -= pitch;
        pose
    }).unwrap_or_default();
    let lag = aim_pose.look_lag(camera.rotation, show_model && !loading, dt);
    let bob = bobbing(player, &client);
    let mut support = None;
    let mut hand = if show_model && (loading || value.is_none()) {
        let offset = bob.translation + Vec3::new(-0.1, 0.2, -0.05) * amount;
        let rotation = bob.rotation * Quat::from_rotation_x(-FRAC_PI_4 * amount);
        let rest = Transform::from_translation(Vec3::new(0.25, -0.3, -0.05) + offset)
            .with_rotation(rotation * Quat::from_rotation_y(0.4) * Quat::from_rotation_x(0.8))
            .with_scale(Vec3::splat(0.01));
        let fist = Vec3::new(0.07 - 0.28 * slash.yaw.sin(), -0.16 + 0.2 * slash.pitch, -0.63);
        let punch = forearm(bob.transform_point(fist), Vec3::new(0.36, -0.48, -0.08), 0.073);
        Some(lag * Transform {
            translation: rest.translation.lerp(punch.translation, slash.weight),
            rotation: rest.rotation.slerp(punch.rotation, slash.weight),
            scale: rest.scale.lerp(punch.scale, slash.weight),
        })
    } else {
        None
    };
    if let Some(v) = value.filter(|_| show_model) {
        let baked = crate::draw_models::model(v);
        let key = baked.map_or(v, |m| m.value);
        let light = world.display_light_at(camera.translation.floor().as_ivec3());
        let brightness = crate::render::dark_area_brightness().to_bits();
        if previous.is_none_or(|(old_entity, old_key, _, _)| old_entity != held.0 || old_key != key) {
            let texture = baked.map_or("Textures/Blocks.png", |m| {
                m.texture(crate::draw_models::Mode::First)
            });
            *held.4 = MeshMaterial3d(
                fog_materials.add(held_material(assets.load(format!("imported/{texture}")))),
            );
        }
        if *previous != Some((held.0, key, light, brightness)) {
            let mut mesh = held_mesh(v, crate::draw_models::Mode::First, &catalog);
            crate::item_lighting::shade(&mut mesh, key, light);
            if let Some(entity) = held.5.needle.take() {
                commands.entity(entity).despawn();
            }
            if key == 117 {
                held.5.needle = Some(
                    commands
                        .spawn((
                            ChildOf(held.0),
                            overlay_mesh(meshes.add(split_compass(&mut mesh))),
                            held.4.clone(),
                        ))
                        .id(),
                );
            }
            *held.3 = Mesh3d(meshes.add(mesh));
            *previous = Some((held.0, key, light, brightness));
        }
        if let (Some(needle), Some(model)) = (held.5.needle, baked) {
            commands
                .entity(needle)
                .insert(compass_transform(model, camera, client.compass_target));
        }
        *held.2 = Visibility::Visible;
        let aim = client
            .aim
            .as_ref()
            .filter(|a| a.slot as usize == game.selected && game.playing);
        let target_offset = aim.map_or(Vec3::ZERO, |a| Vec3::from_array(a.offset));
        let target_rotation = aim.map_or(Vec3::ZERO, |a| Vec3::from_array(a.rotation));
        let blend = (10. * dt).clamp(0., 1.);
        aim_pose.offset = aim_pose.offset.lerp(target_offset, blend);
        aim_pose.rotation = aim_pose.rotation.lerp(target_rotation, blend);
        let bob = if v & 1023 == 212 && aim.is_none() {
            gun_carry(&client, bob, dt)
        } else {
            bob
        };
        let bob = client
            .reload_progress(&game)
            .map_or(bob, |t| reload_motion(bob, t));
        let rotation = bob.rotation * Quat::from_rotation_x(-FRAC_PI_2 * amount);
        let offset = bob.translation + Vec3::new(-0.5, 0.1, 0.) * amount;
        let local = if let Some(model) = baked.filter(|_| sc_world::slash::machete(v)) {
            let (blade, arm) = machete_pose(model.first_person_offset.into(), bob, slash);
            hand = Some(lag * arm);
            blade
        } else if let Some(model) = baked {
            baked_held_transform(
                Vec3::from_array(model.first_person_offset),
                model.first_person_rotation,
                aim_pose.offset,
                aim_pose.rotation,
                rotation,
                offset,
            )
        } else if let Some(model) = crate::item_models::originals()
            .iter()
            .find(|m| m.id == v & 1023)
        {
            let r = model.first_person_rotation.map(f32::to_radians);
            Transform::from_translation(Vec3::from_array(model.first_person_offset) + offset)
                .with_rotation(rotation * Quat::from_euler(EulerRot::YXZ, r[1], r[0], r[2]))
                .with_scale(Vec3::splat(model.first_person_scale))
        } else {
            Transform::from_translation(Vec3::new(0.31, -0.25, -0.43) + offset)
                .with_rotation(rotation * Quat::from_euler(EulerRot::YXZ, -0.65, 0.14, 0.))
                .with_scale(Vec3::splat(0.22))
        };
        *held.1 = lag * local;
        if let Some(model) = baked.filter(|_| matches!(v & 1023, 200 | 212)) {
            let (right, left) = stock_arms(model, *held.1);
            hand = Some(right);
            support = Some(left);
        }
    } else {
        *held.2 = Visibility::Hidden;
    }
    for (mut transform, mut visibility, primary) in &mut arms {
        if let Some(pose) = if primary { hand } else { support } {
            *transform = pose;
            *visibility = Visibility::Visible;
        } else {
            *visibility = Visibility::Hidden;
        }
    }
    if let Some((cell, progress)) = game
        .mining
        .filter(|(_, progress)| game.playing && *progress > 0. && game.dig_time > 0.2)
    {
        let chunk = sc_world::terrain::key(cell);
        let target = (cell, world.value(cell), client.revision(chunk));
        if overlay.target != Some(target) {
            let mut mesh = crate::render::block_mesh(&world, cell);
            if let Some(VertexAttributeValues::Float32x2(uvs)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
            {
                for uv in uvs {
                    *uv = uv.map(|component| component * 16.);
                }
            }
            let normals = mesh.attribute(Mesh::ATTRIBUTE_NORMAL).cloned();
            if let (
                Some(VertexAttributeValues::Float32x3(normals)),
                Some(VertexAttributeValues::Float32x3(vertices)),
            ) = (normals, mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION))
            {
                for (position, normal) in vertices.iter_mut().zip(normals) {
                    *position =
                        (Vec3::from_array(*position) + Vec3::from_array(normal) * 0.001).to_array();
                }
            }
            mesh.remove_attribute(Mesh::ATTRIBUTE_COLOR);
            commands
                .entity(overlay.entity)
                .insert(Mesh3d(meshes.add(mesh)));
            overlay.target = Some(target);
        }
        commands.entity(overlay.entity).insert((
            Visibility::Visible,
            Transform::from_xyz((chunk.x * 16) as f32, 0., (chunk.y * 16) as f32),
            MeshMaterial3d(overlay.stages[((progress * 8.) as usize).min(7)].clone()),
        ));
    } else if overlay.target.take().is_some() {
        commands
            .entity(overlay.entity)
            .insert((Visibility::Hidden, Mesh3d::default()));
    }
}

pub fn clear(world: &mut World) {
    let Some((entity, warmup)) = world.get_resource_mut::<MiningOverlay>().map(|mut overlay| {
        overlay.target = None;
        #[cfg(not(target_arch = "wasm32"))]
        let warmup = overlay.warmup.take();
        #[cfg(target_arch = "wasm32")]
        let warmup: Option<[Entity; 4]> = None;
        (overlay.entity, warmup)
    }) else {
        return;
    };
    if let Ok(mut entity) = world.get_entity_mut(entity) {
        entity.insert((Visibility::Hidden, Mesh3d::default()));
    }
    if let Some(entities) = warmup {
        for entity in entities {
            if world.get_entity(entity).is_ok() {
                world.despawn(entity);
            }
        }
    }
}

#[cfg(test)]
mod overlay_camera_tests {
    use super::*;

    #[test]
    fn compass_red_tip_tracks_world_target_as_camera_turns() {
        let model = crate::draw_models::model(117).unwrap();
        let mut dial = model.geometry(crate::draw_models::Mode::First).mesh();
        let count = dial.indices().unwrap().len();
        let needle = split_compass(&mut dial);
        let indices = needle.indices().unwrap();
        assert_eq!(count, indices.len() + dial.indices().unwrap().len());
        let Some(VertexAttributeValues::Float32x3(vertices)) =
            needle.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("missing compass vertices");
        };
        let pivot = Vec3::from_array(model.first_person_offset);
        // The red end is longer than the silver end.
        let tip = indices
            .iter()
            .map(|i| Vec3::from_array(vertices[i]))
            .max_by(|a, b| {
                a.distance_squared(pivot)
                    .total_cmp(&b.distance_squared(pivot))
            })
            .unwrap();
        for yaw in [0., 1., -2.] {
            let camera = Transform::from_xyz(2., 70., 5.).with_rotation(Quat::from_euler(
                EulerRot::YXZ,
                yaw,
                -0.7,
                0.,
            ));
            for target in [Vec2::ZERO, Vec2::new(2., 11.), Vec2::new(18., 5.)] {
                let transform = compass_transform(model, &camera, target.to_array());
                let world = Quat::from_rotation_y(yaw) * (transform.transform_point(tip) - pivot);
                assert!(
                    world
                        .xz()
                        .normalize()
                        .dot((target - camera.translation.xz()).normalize())
                        > 0.9999
                );
            }
        }
    }

    #[test]
    fn overlay_camera_tracks_main_camera_and_hides_when_first_person_hidden() {
        let mut app = App::new();
        app.add_systems(Update, sync_overlay_camera);
        let target = RenderTarget::Image(Handle::<Image>::default().into());
        let main = app
            .world_mut()
            .spawn((
                Player::default(),
                Camera3d::default(),
                Camera {
                    order: 0,
                    is_active: true,
                    ..default()
                },
                target,
                world_projection(),
                Msaa::Sample4,
            ))
            .id();
        let mut commands = app.world_mut().commands();
        spawn_camera_attachments(
            &mut commands,
            main,
            Handle::default(),
            Handle::default(),
            Handle::default(),
        );
        app.world_mut().flush();
        app.update();

        let world = app.world_mut();
        let (cam, synced_target, msaa, layers, player_tag) = world
            .query_filtered::<(
                &Camera,
                &RenderTarget,
                &Msaa,
                &RenderLayers,
                Option<&Player>,
            ), With<FirstPersonCamera>>()
            .single(world)
            .unwrap();
        assert_eq!(cam.order, 1);
        assert!(matches!(cam.clear_color, ClearColorConfig::None));
        assert!(cam.is_active);
        assert!(matches!(synced_target, RenderTarget::Image(_)));
        assert_eq!(*msaa, Msaa::Sample4);
        assert_eq!(*layers, RenderLayers::layer(LAYER));
        assert!(player_tag.is_none());

        for mut vis in world
            .query_filtered::<&mut Visibility, Or<(With<Hand>, With<Held>)>>()
            .iter_mut(world)
        {
            *vis = Visibility::Hidden;
        }
        app.update();
        let cam = app
            .world_mut()
            .query_filtered::<&Camera, With<FirstPersonCamera>>()
            .single(app.world())
            .unwrap();
        assert!(!cam.is_active);
    }

    fn assert_held(arm: Transform, grip: Vec3) {
        let point = arm.compute_affine().inverse().transform_point3(grip);
        assert!(point.x > 0. && point.x < 7.874 && point.y.abs() < 3.937, "{point:?}");
        assert!(point.z > -27.559 && point.z < 0., "{point:?}");
    }

    #[test]
    fn reload_starts_and_ends_in_the_current_carry_pose() {
        let carry = Transform::from_xyz(-0.14, -0.06, -0.09)
            .with_rotation(Quat::from_euler(EulerRot::YXZ, 0.63, -0.49, -0.12));
        for t in [0., 1.] {
            let pose = reload_motion(carry, t);
            assert!(pose.translation.abs_diff_eq(carry.translation, 1e-6));
            assert!(pose.rotation.abs_diff_eq(carry.rotation, 1e-6));
        }
    }

    #[test]
    fn both_hands_follow_the_stock_through_reload_and_aim() {
        for (id, aim) in [(200, Vec3::new(-0.44, 0.3, 0.2)), (212, Vec3::new(-0.42, 0.3, 0.16))] {
            let model = crate::draw_models::model(id).unwrap();
            let rest = model.first_person_offset.into();
            for (offset, rotation, motion) in [
                (Vec3::ZERO, Vec3::ZERO, Transform::IDENTITY),
                (Vec3::ZERO, Vec3::ZERO, reload_motion(Transform::IDENTITY, 0.4)),
                (aim, Vec3::new(-0.7, 0., 0.), Transform::IDENTITY),
            ] {
                let held = baked_held_transform(
                    rest,
                    model.first_person_rotation,
                    offset,
                    rotation,
                    motion.rotation,
                    motion.translation,
                );
                let (right, left) = stock_arms(model, held);
                // Points on the grip and forestock in the baked first-person meshes.
                assert_held(right, held.transform_point(Vec3::new(0.6, -0.61, -0.48)));
                assert_held(left, held.transform_point(Vec3::new(0.6, -0.41, -0.715)));
            }
        }
    }

    #[test]
    fn machete_handle_stays_in_the_hand_throughout_the_cut() {
        let moves = sc_world::slash::Moves::bundled();
        for id in [124, 125, 221] {
            let model = crate::draw_models::model(id).unwrap();
            let geometry = model.geometry(crate::draw_models::Mode::First);
            // Recover the grip from the two lowest rings in the actual mesh.
            let mut heights: Vec<_> = geometry.vertices.iter().map(|v| v.position[1]).collect();
            heights.sort_by(f32::total_cmp);
            heights.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
            let resting = Vec3::from_array(model.first_person_offset);
            let handle = resting.with_y((heights[0] + heights[1]) * 0.5);
            for pose in moves.machete.into_iter().flat_map(|clip| {
                (0..=40).map(move |i| clip.pose(clip.duration * i as f32 / 40.))
            }) {
                let (blade, arm) = machete_pose(resting, Transform::IDENTITY, pose);
                assert_held(arm, blade.transform_point(handle));
            }
        }
    }

    #[test]
    fn baked_held_transform_pivots_forward_around_resting_offset_with_and_without_aim() {
        let resting = Vec3::new(0.5, -0.5, -0.6);
        let rest_deg = [-20., 45., 10.];
        let rest_rad = Vec3::from_array(rest_deg) * (std::f32::consts::PI / 180.);
        let rest_quat = Quat::from_euler(EulerRot::YXZ, rest_rad.y, rest_rad.x, rest_rad.z);
        let poke_rot = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        let poke_offset = Vec3::new(-0.5, 0.1, 0.);
        let local_tip = Vec3::new(0., 0.2, 0.);
        let baked_tip = rest_quat * local_tip + resting;

        for (aim_offset, aim_rot) in [
            (Vec3::ZERO, Vec3::ZERO),
            (Vec3::new(-0.15, 0.08, -0.1), Vec3::new(0.2, -0.3, 0.1)),
        ] {
            let transform = baked_held_transform(
                resting,
                rest_deg,
                aim_offset,
                aim_rot,
                poke_rot,
                poke_offset,
            );
            let actual = transform.transform_point(baked_tip);
            let total_rest = rest_rad + aim_rot;
            let expected = poke_rot
                * (Quat::from_euler(EulerRot::YXZ, total_rest.y, total_rest.x, total_rest.z)
                    * local_tip)
                + poke_offset
                + resting
                + aim_offset;
            assert!(
                actual.distance(expected) < 1e-5,
                "actual={actual:?} expected={expected:?}"
            );
        }

        // Without aim, a vertical tip (+Y) pitches forward (-Z) rather than plunging behind camera.
        let unrotated = baked_held_transform(
            resting,
            [0., 0., 0.],
            Vec3::ZERO,
            Vec3::ZERO,
            poke_rot,
            poke_offset,
        );
        let pitched = unrotated.transform_point(resting + Vec3::Y * 0.2);
        assert!(pitched.z < resting.z - 0.15);
        assert!((pitched.y - (resting.y + poke_offset.y)).abs() < 1e-5);
    }
}
