use crate::{
    Player, Session,
    catalog::Catalog,
    render::{CORNERS, tile},
};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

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
}
pub fn setup(
    mut commands: Commands,
    camera: Single<Entity, With<Player>>,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut particles: ResMut<Assets<crate::weather_splash_view::SplashMaterial>>,
) {
    let hand_material = materials.add(StandardMaterial {
        fog_enabled: false,
        base_color_texture: Some(assets.load("imported/Textures/Creatures/HumanMale1.png")),
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        ChildOf(*camera),
        Hand,
        Mesh3d(assets.load("imported/Models/FirstPersonHand.glb#Mesh0/Primitive0")),
        MeshMaterial3d(hand_material),
        Transform::default(),
    ));
    let atlas = materials.add(StandardMaterial {
        fog_enabled: false,
        base_color_texture: Some(assets.load("imported/Textures/Blocks.png")),
        alpha_mode: AlphaMode::Mask(0.35),
        ..default()
    });
    commands.spawn((
        ChildOf(*camera),
        Held,
        Mesh3d::default(),
        MeshMaterial3d(atlas),
        Visibility::Hidden,
    ));
    let stages = std::array::from_fn(|i| {
        particles.add(crate::weather_splash_view::cracks_material(
            StandardMaterial {
                base_color_texture: Some(
                    assets.load(format!("imported/Textures/Cracks{}.png", i + 1)),
                ),
                unlit: true,
                alpha_mode: AlphaMode::Blend,
                ..default()
            },
        ))
    });
    let entity = commands
        .spawn((
            Mesh3d(meshes.add(Cuboid::from_length(1.003))),
            DiggingCracks,
            MeshMaterial3d(stages[0].clone()),
            Visibility::Hidden,
        ))
        .id();
    commands.insert_resource(MiningOverlay { entity, stages });
}
pub(crate) fn held_mesh(value: u32, catalog: &Catalog) -> Mesh {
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
        let slot = if crate::wire_through::supported(value) {
            crate::wire_through::tile(value, face)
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
#[allow(clippy::too_many_arguments, clippy::type_complexity)] // Bevy system parameters.
pub fn update(
    mut commands: Commands,
    game: Res<Session>,
    client: Res<crate::client::Client>,
    time: Res<Time>,
    mut aim_pose: ResMut<AimPose>,
    catalog: Res<Catalog>,
    assets: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut previous: Local<Option<u32>>,
    mut hand: Single<(&mut Transform, &mut Visibility), With<Hand>>,
    mut held: Single<
        (
            &mut Transform,
            &mut Visibility,
            &mut Mesh3d,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        (With<Held>, Without<Hand>),
    >,
    overlay: Res<MiningOverlay>,
) {
    let value = game.held();
    // Prepare first-person meshes/materials behind the opaque loading screen so
    // their first visible frame does not wait for a new GPU pipeline.
    let view_ready = game.playing || (game.started && game.page == crate::Page::Loading);
    // Source poke increment only; swap, movement bob and view lag remain separate.
    let amount = if game.poking > 0. {
        f64::from((f64::from(game.poking).sqrt() as f32) * std::f32::consts::PI).sin() as f32
    } else {
        0.
    };
    if view_ready && game.health > 0. && game.intro.is_none() && value.is_none() {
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
    if let Some(v) = value.filter(|_| view_ready && game.health > 0. && game.intro.is_none()) {
        let key = crate::draw_models::model(v).map_or(v, |m| m.value);
        if *previous != Some(key) {
            *held.2 = Mesh3d(meshes.add(held_mesh(v, &catalog)));
            let texture = crate::draw_models::model(v).map_or("Textures/Blocks.png", |m| {
                m.geometry(crate::draw_models::Mode::First).texture.as_str()
            });
            *held.3 = MeshMaterial3d(materials.add(StandardMaterial {
                fog_enabled: false,
                base_color_texture: Some(assets.load(format!("imported/{texture}"))),
                alpha_mode: AlphaMode::Mask(0.001),
                perceptual_roughness: 1.,
                ..default()
            }));
            *previous = Some(key);
        }
        *held.1 = Visibility::Visible;
        let rotation = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2 * amount);
        let offset = Vec3::new(-0.5, 0.1, 0.) * amount;
        *held.0 = if let Some(model) = crate::draw_models::model(v) {
            // Resting scale, yaw/pitch/roll and offset are already applied by original DrawBlock.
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
        commands.entity(overlay.entity).insert((
            Visibility::Visible,
            Transform::from_translation(cell.as_vec3() + Vec3::splat(0.5)),
            MeshMaterial3d(overlay.stages[((progress * 8.) as usize).min(7)].clone()),
        ));
    } else {
        commands.entity(overlay.entity).insert(Visibility::Hidden);
    }
}
