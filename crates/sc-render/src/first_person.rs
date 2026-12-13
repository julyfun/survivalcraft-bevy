use sc_client::{
    Player,
    Session,
};
use sc_world::catalog::Catalog;
use crate::render::{CORNERS, tile};
#[cfg(not(target_arch = "wasm32"))]
use bevy::camera::visibility::NoFrustumCulling;
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};

pub fn projection() -> Projection {
    Projection::Perspective(PerspectiveProjection {
        fov: 80f32.to_radians(),
        far: 2048.,
        ..default()
    })
}

#[derive(Resource, Default)]
pub struct AimPose {
    offset: Vec3,
    rotation: Vec3,
}
#[derive(Component)]
pub struct Hand;
#[derive(Component)]
pub struct Held;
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
    warmup: Option<[Entity; 3]>,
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
        Hand,
        Mesh3d(hand_mesh),
        MeshMaterial3d(hand_material),
        Transform::default(),
    ));
    commands.spawn((
        ChildOf(camera),
        Held,
        Mesh3d::default(),
        MeshMaterial3d(held_material),
        Visibility::Hidden,
    ));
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
        // anything. These three layouts match a crack, a held block and a drop.
        let mut crack = crate::block_debris_view::warmup_mesh();
        crack.remove_attribute(Mesh::ATTRIBUTE_COLOR);
        crack.insert_attribute(Mesh::ATTRIBUTE_UV_1, vec![[0.; 2]; 4]);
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
                Mesh3d(colored.clone()),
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
        [crack, held, drop]
    };
    commands.insert_resource(MiningOverlay {
        entity,
        stages,
        target: None,
        hand_mesh,
        hand_material,
        hand_skin: sc_core::player_profile::texture_path("", false),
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
pub fn held_mesh(value: u32, catalog: &Catalog) -> Mesh {
    if let Some(mesh) = crate::draw_models::mesh(value, crate::draw_models::Mode::First) {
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
pub fn poke_amount(phase: f32) -> f32 {
    if phase > 0. {
        (phase.sqrt() * std::f32::consts::PI).sin()
    } else {
        0.
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)] // Bevy system parameters.
pub fn update(
    mut commands: Commands,
    game: Res<Session>,
    client: Res<sc_client::client::Client>,
    world: Res<sc_world::terrain::Terrain>,
    time: Res<Time>,
    mut aim_pose: ResMut<AimPose>,
    catalog: Res<Catalog>,
    assets: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut fog_materials: ResMut<Assets<crate::air_fog_view::FogMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut previous: Local<Option<(u32, u8, u32)>>,
    camera: Single<&Transform, (With<Player>, Without<Hand>, Without<Held>)>,
    mut hand: Single<(&mut Transform, &mut Visibility), With<Hand>>,
    mut held: Single<
        (
            &mut Transform,
            &mut Visibility,
            &mut Mesh3d,
            &mut MeshMaterial3d<crate::air_fog_view::FogMaterial>,
        ),
        (With<Held>, Without<Hand>),
    >,
    mut overlay: ResMut<MiningOverlay>,
) {
    let value = game.held();
    let hand_skin = sc_core::player_profile::texture_path(&game.player_skin, game.player_female);
    if overlay.hand_skin != hand_skin {
        if let Some(mut material) = materials.get_mut(&overlay.hand_material) {
            material.base_color_texture = Some(assets.load(format!("imported/{hand_skin}")));
        }
        overlay.hand_skin = hand_skin;
    }
    // Prepare first-person meshes/materials behind the opaque loading screen so
    // their first visible frame does not wait for a new GPU pipeline.
    let loading = game.started && game.page == sc_client::Page::Loading;
    let view_ready = (loading || game.world_view_visible()) && game.health > 0. && game.intro.is_none();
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
    // Source poke increment only; swap, movement bob and view lag remain separate.
    let amount = poke_amount(game.poking);
    if view_ready && value.is_none() {
        *hand.1 = Visibility::Visible;
        *hand.0 = Transform::from_translation(
            Vec3::new(0.25, -0.3, -0.05) + Vec3::new(-0.1, 0.2, -0.05) * amount,
        )
        .with_rotation(
            Quat::from_rotation_x(-std::f32::consts::FRAC_PI_4 * amount)
                * Quat::from_rotation_y(0.4)
                * Quat::from_rotation_x(0.8),
        )
        .with_scale(Vec3::splat(0.01));
    } else {
        *hand.1 = Visibility::Hidden;
    }
    if let Some(v) = value.filter(|_| view_ready) {
        let key = crate::draw_models::model(v).map_or(v, |m| m.value);
        let light = world.display_light_at(camera.translation.floor().as_ivec3());
        let brightness = crate::render::dark_area_brightness().to_bits();
        if previous.is_none_or(|(old_key, _, _)| old_key != key) {
            let texture = crate::draw_models::model(v).map_or("Textures/Blocks.png", |m| {
                m.texture(crate::draw_models::Mode::First)
            });
            *held.3 = MeshMaterial3d(
                fog_materials.add(held_material(assets.load(format!("imported/{texture}")))),
            );
        }
        if *previous != Some((key, light, brightness)) {
            let mut mesh = held_mesh(v, &catalog);
            crate::item_lighting::shade(&mut mesh, key, light);
            *held.2 = Mesh3d(meshes.add(mesh));
            *previous = Some((key, light, brightness));
        }
        *held.1 = Visibility::Visible;
        let rotation = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2 * amount);
        let offset = Vec3::new(-0.5, 0.1, 0.) * amount;
        *held.0 = if let Some(model) = crate::draw_models::model(v) {
            // Resting scale, yaw/pitch/roll and offset are already applied by block draw geometry.
            let resting = Vec3::from_array(model.first_person_offset);
            Transform::from_translation(resting + offset - rotation * resting)
                .with_rotation(rotation)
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
        let aim = client
            .aim
            .as_ref()
            .filter(|a| a.slot as usize == game.selected && game.playing);
        let target_offset = aim.map_or(Vec3::ZERO, |a| Vec3::from_array(a.offset));
        let target_rotation = aim.map_or(Vec3::ZERO, |a| Vec3::from_array(a.rotation));
        let blend = (10. * time.delta_secs()).clamp(0., 1.);
        aim_pose.offset = aim_pose.offset + (target_offset - aim_pose.offset) * blend;
        aim_pose.rotation = aim_pose.rotation + (target_rotation - aim_pose.rotation) * blend;
        if let Some(model) = crate::draw_models::model(v) {
            let rest =
                Vec3::from_array(model.first_person_rotation) * (std::f32::consts::PI / 180.);
            let rotation = rest + aim_pose.rotation;
            let delta = Quat::from_euler(EulerRot::YXZ, rotation.y, rotation.x, rotation.z)
                * Quat::from_euler(EulerRot::YXZ, rest.y, rest.x, rest.z).inverse();
            let resting = Vec3::from_array(model.first_person_offset);
            held.0.translation = resting + aim_pose.offset - delta * resting + offset;
            held.0.rotation = delta * held.0.rotation;
        }
    } else {
        *held.1 = Visibility::Hidden;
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
    let Some(entity) = world.get_resource_mut::<MiningOverlay>().map(|mut overlay| {
        overlay.target = None;
        overlay.entity
    }) else {
        return;
    };
    if let Ok(mut entity) = world.get_entity_mut(entity) {
        entity.insert((Visibility::Hidden, Mesh3d::default()));
    }
}
