use crate::{Player, Session};
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

#[derive(Component)]
pub struct SkyLayer(u8);
#[derive(Resource)]
pub struct SkyMaterials {
    clouds: Handle<StandardMaterial>,
    sun: Handle<StandardMaterial>,
    moon: Handle<StandardMaterial>,
    phases: [Handle<Image>; 8],
}
pub fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let cloud: Handle<Image> = assets
        .load_builder()
        .with_settings(|s: &mut ImageLoaderSettings| {
            s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                ..ImageSamplerDescriptor::linear()
            });
        })
        .load("imported/Textures/Clouds.png");
    let mut positions = Vec::new();
    let mut uvs = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    for z in -3i32..=3 {
        for x in -3i32..=3 {
            let ring = x.abs().max(z.abs()) as usize;
            let radius = [0., 0.8, 0.95, 1.][ring];
            let p = Vec2::new(x as f32, z as f32).normalize_or_zero() * radius;
            positions.push([p.x * 1900., 600. - 540. * radius * radius, p.y * 1900.]);
            uvs.push((p * 1.75).to_array());
            colors.push([1., 1., 1., [0.92, 0.85, 0.5, 0.][ring]]);
            if x > -3 && z > -3 {
                let i = (x + 3 + (z + 3) * 7) as u32;
                indices.extend([i, i - 1, i - 8, i, i - 8, i - 7]);
            }
        }
    }
    let clouds = materials.add(StandardMaterial {
        base_color_texture: Some(cloud),
        unlit: true,
        fog_enabled: false,
        cull_mode: None,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices));
    commands.spawn((
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(clouds.clone()),
        SkyLayer(0),
    ));
    let phases =
        std::array::from_fn(|i| assets.load(format!("imported/Textures/Moon{}.png", i + 1)));
    let mut body = |texture: Handle<Image>, diameter: f32, index: u8| {
        let mat = materials.add(StandardMaterial {
            base_color_texture: Some(texture),
            unlit: true,
            fog_enabled: false,
            cull_mode: None,
            alpha_mode: AlphaMode::Blend,
            ..default()
        });
        commands.spawn((
            Mesh3d(meshes.add(Rectangle::new(diameter, diameter))),
            MeshMaterial3d(mat.clone()),
            SkyLayer(index),
        ));
        mat
    };
    let sun = body(assets.load("imported/Textures/Sun.png"), 180., 1);
    let moon = body(phases[0].clone(), 120., 2);
    commands.insert_resource(SkyMaterials {
        clouds,
        sun,
        moon,
        phases,
    });
}
pub fn update(
    game: Res<Session>,
    cam: Single<&Transform, With<Player>>,
    mut layers: Query<(&SkyLayer, &mut Transform), Without<Player>>,
    sky: Res<SkyMaterials>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let angle = (game.environment.time_of_day - 0.5) * std::f32::consts::TAU;
    let dir = Vec3::new(angle.sin(), angle.cos(), 0.);
    if let Some(mut m) = materials.get_mut(&sky.clouds) {
        let drift = Vec2::splat(-(game.elapsed as f32 * 0.002) % 1.);
        m.uv_transform =
            bevy::math::Affine2::from_translation(drift + cam.translation.xz() * (1.75 / 1900.));
        let light = (0.15 + game.environment.sky * 0.85) * (1. - 0.8 * game.weather.precipitation);
        m.base_color = Color::srgb(light, light, light);
    }
    if let Some(mut m) = materials.get_mut(&sky.moon) {
        m.base_color_texture = Some(sky.phases[game.environment.moon as usize].clone());
        let factor = (1. - game.environment.sky) * (1. - game.weather.precipitation);
        m.base_color = Color::srgba(factor, factor, factor, factor);
    }
    if let Some(mut m) = materials.get_mut(&sky.sun) {
        let factor = 1. - game.weather.precipitation;
        m.base_color = Color::srgba(factor, factor, factor, factor);
    }
    for (layer, mut t) in &mut layers {
        if layer.0 == 0 {
            t.translation = Vec3::new(cam.translation.x, 0., cam.translation.z);
        } else {
            t.translation = cam.translation + dir * if layer.0 == 1 { 900. } else { -900. };
            t.look_at(cam.translation, Vec3::Z);
        }
    }
}
