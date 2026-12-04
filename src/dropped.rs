//! Presentation of server-owned pickables; physics and collection stay on the server.
use crate::{
    Player, Session, catalog::Catalog, client::Client, pickables::Pickable, terrain::Terrain,
};
use bevy::ecs::system::SystemParam;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use std::collections::{BTreeSet, HashMap};
#[derive(Component)]
pub struct Dropped {
    pub(crate) id: u64,
    value: u32,
    material: Handle<crate::weather_splash_view::SplashMaterial>,
    light: u8,
}
#[derive(Resource, Default)]
pub struct DropMeshes(HashMap<(u32, [u32; 3], u8), Handle<Mesh>>);
#[derive(SystemParam)]
pub struct DropView<'w> {
    client: Res<'w, Client>,
    game: Res<'w, Session>,
    catalog: Res<'w, Catalog>,
    world: Res<'w, Terrain>,
    assets: Res<'w, AssetServer>,
    time: Res<'w, Time>,
    fog: Res<'w, crate::air_fog_view::Presentation>,
}
type DropQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut Dropped,
        &'static mut Transform,
        &'static mut Visibility,
        &'static mut Mesh3d,
    ),
    Without<Player>,
>;
pub(crate) fn flat(value: u32) -> bool {
    if let Some(model) = crate::draw_models::model(value) {
        return model.billboard;
    }
    crate::raycast::cross((value & 1023) as u16) || matches!(value & 1023, 232 | 233 | 248)
}
fn sprite(value: u32, catalog: &Catalog) -> Mesh {
    let uv = if value & 1023 == 248 {
        vec![[0., 1.], [1., 1.], [1., 0.], [0., 0.]]
    } else {
        let slot = match value & 1023 {
            232 => 104,
            233 => 105,
            _ => catalog
                .blocks
                .get(&((value & 1023) as u16))
                .map_or(0, |b| u32::from(b.tile)),
        };
        [(0., 1.), (1., 1.), (1., 0.), (0., 0.)]
            .map(|(u, v)| {
                crate::fluids::atlas_uv(
                    slot,
                    if u == 0. { 0.001 } else { 0.999 },
                    if v == 0. { 0.001 } else { 0.999 },
                    false,
                )
            })
            .to_vec()
    };
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [-0.85, -0.85, 0.],
            [0.85, -0.85, 0.],
            [0.85, 0.85, 0.],
            [-0.85, 0.85, 0.],
        ],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; 4])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}
pub(crate) fn mesh(
    value: u32,
    catalog: &Catalog,
    cache: &mut DropMeshes,
    meshes: &mut Assets<Mesh>,
    tint: [f32; 4],
) -> Handle<Mesh> {
    lit_mesh(value, catalog, cache, meshes, tint, 15)
}
pub(crate) fn lit_mesh(
    value: u32,
    catalog: &Catalog,
    cache: &mut DropMeshes,
    meshes: &mut Assets<Mesh>,
    tint: [f32; 4],
    light: u8,
) -> Handle<Mesh> {
    let tint = if crate::leaves::supported(value) {
        let climate = if tint == [1.; 4] {
            crate::terrain::tint_color((value & 1023) as u16, 8, 15, 64, true)
        } else {
            tint
        };
        crate::leaves::color(value, climate, None)
    } else {
        tint
    };
    cache
        .0
        .entry((
            value,
            [tint[0].to_bits(), tint[1].to_bits(), tint[2].to_bits()],
            light,
        ))
        .or_insert_with(|| {
            let mut mesh = if crate::leaves::supported(value)
                && let Some(mesh) =
                    crate::leaves::mesh(value, crate::draw_models::Mode::World, tint)
            {
                mesh
            } else if let Some(m) = crate::draw_models::model(value) {
                m.geometry(crate::draw_models::Mode::World)
                    .world_mesh(value, tint)
            } else if flat(value) {
                sprite(value, catalog)
            } else {
                crate::first_person::held_mesh(value, catalog)
            };
            let canonical = crate::draw_models::model(value).map_or(value, |m| m.value);
            if let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
            {
                for (i, color) in colors.iter_mut().enumerate() {
                    if !crate::item_lighting::emissive(canonical, i) {
                        *color = crate::item_lighting::color(*color, light);
                    }
                }
            } else if value & 1023 != 248 {
                let color = crate::item_lighting::color([1.; 4], light);
                let count = mesh.count_vertices();
                mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![color; count]);
            }
            meshes.add(mesh)
        })
        .clone()
}
fn transform(item: &Pickable, time: f64, camera: Vec3) -> Transform {
    let size = if crate::draw_models::model(item.value).is_some() {
        1.
    } else if item.value & 1023 == 248 {
        0.3 * 0.18
    } else {
        0.3
    };
    if let Some(matrix) = item.stuck {
        return Transform::from_matrix(
            Mat4::from_cols_array(&matrix) * Mat4::from_scale(Vec3::splat(size)),
        );
    }
    let mut pos = Vec3::from_array(item.position);
    let direction = pos - camera;
    let age = (time - item.creation_time) as f32;
    pos.y += 0.25 * (3. * age).clamp(0., 1.);
    pos.y += 0.03 * ((3. * age).sin() + 1.);
    let period = f64::from(std::f32::consts::TAU);
    let spin = (time - (time / period).floor() * period) as f32;
    let rotation = if flat(item.value) && direction != Vec3::ZERO {
        let normalize = |v: Vec3| {
            if v.length() > 0. {
                v / v.length()
            } else {
                Vec3::X
            }
        };
        let right = normalize(direction.cross(Vec3::Y));
        let up = -normalize(direction.cross(right));
        Quat::from_mat3(&Mat3::from_cols(right, up, right.cross(up)))
    } else {
        Quat::from_rotation_y(spin)
    };
    Transform::from_translation(pos)
        .with_rotation(rotation)
        .with_scale(Vec3::splat(size))
}
pub fn update(
    mut commands: Commands,
    view: DropView,
    camera: Single<&Transform, With<Player>>,
    mut cache: ResMut<DropMeshes>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<crate::weather_splash_view::SplashMaterial>>,
    mut entities: DropQuery,
) {
    let DropView {
        client,
        game,
        catalog,
        world,
        assets,
        time,
        fog,
    } = view;
    let mut existing = BTreeSet::new();
    let by_id: HashMap<_, _> = client.pickables.iter().map(|p| (p.id, p)).collect();
    for (entity, mut drop, mut t, mut visibility, mut shape) in &mut entities {
        let Some(item) = by_id
            .get(&drop.id)
            .copied()
            .filter(|p| p.value == drop.value)
        else {
            commands.entity(entity).despawn();
            continue;
        };
        existing.insert(item.id);
        let target = transform(item, game.elapsed, camera.translation);
        let smooth = (15. * time.delta_secs()).min(1.);
        t.translation = t.translation.lerp(target.translation, smooth);
        t.rotation = t.rotation.slerp(target.rotation, smooth);
        t.scale = target.scale;
        let delta = Vec3::from_array(item.position) - camera.translation;
        let distance = delta.length();
        let forward = camera.forward().dot(delta);
        *visibility = if (game.playing || game.page == crate::Page::Craft)
            && distance <= 48.
            && (-0.5..=48.).contains(&forward)
        {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if let Some(mut material) = materials.get_mut(&drop.material) {
            let position = sample_position(item, game.elapsed);
            drop.light = crate::item_lighting::fresh(
                &world,
                position,
                drop.light,
                item.stuck.is_none() && game.elapsed - item.creation_time < 0.5,
            );
            let p = Vec3::from_array(item.position).floor().as_ivec3();
            let color = world.tint_at(p, (item.value & 1023) as u16, true);
            *shape = Mesh3d(lit_mesh(
                item.value,
                &catalog,
                &mut cache,
                &mut meshes,
                color,
                drop.light,
            ));
            let color = if crate::draw_models::model(item.value).is_some()
                || crate::leaves::supported(item.value)
            {
                [1.; 4]
            } else {
                color
            };
            let alpha = fog
                .active
                .as_ref()
                .and_then(|f| {
                    crate::world_fog::item_alpha(
                        f,
                        camera.translation,
                        Vec3::from_array(item.position),
                        *camera.forward(),
                        true,
                        64.,
                    )
                })
                .unwrap_or(0);
            let fade = Color::srgba_u8(alpha, alpha, alpha, alpha).to_linear();
            material.base.base_color = Color::linear_rgba(
                color[0] * fade.red,
                color[1] * fade.green,
                color[2] * fade.blue,
                fade.alpha,
            );
        }
    }
    for item in client
        .pickables
        .iter()
        .filter(|p| !existing.contains(&p.id))
    {
        let p = Vec3::from_array(item.position).floor().as_ivec3();
        let tint = world.tint_at(p, (item.value & 1023) as u16, true);
        let light = crate::item_lighting::fresh(
            &world,
            sample_position(item, game.elapsed),
            0,
            item.stuck.is_none() && game.elapsed - item.creation_time < 0.5,
        );
        let texture = crate::draw_models::model(item.value).map_or_else(
            || {
                if item.value & 1023 == 248 {
                    "Textures/Experience.png"
                } else {
                    "Textures/Blocks.png"
                }
            },
            |m| m.geometry(crate::draw_models::Mode::World).texture.as_str(),
        );
        let material = materials.add(crate::weather_splash_view::item_material(
            StandardMaterial {
                fog_enabled: false,
                base_color_texture: Some(assets.load(format!("imported/{texture}"))),
                unlit: true,
                cull_mode: Some(bevy::render::render_resource::Face::Back),
                alpha_mode: AlphaMode::Premultiplied,
                perceptual_roughness: 1.,
                ..default()
            },
        ));
        commands.spawn((
            Dropped {
                id: item.id,
                value: item.value,
                material: material.clone(),
                light,
            },
            Mesh3d(lit_mesh(
                item.value,
                &catalog,
                &mut cache,
                &mut meshes,
                tint,
                light,
            )),
            MeshMaterial3d(material),
            transform(item, game.elapsed, camera.translation),
            Visibility::Hidden,
        ));
    }
}
fn sample_position(item: &Pickable, time: f64) -> Vec3 {
    let mut p = Vec3::from_array(item.position);
    if item.stuck.is_none() {
        p.y += 0.25 * (3. * (time - item.creation_time) as f32).clamp(0., 1.);
    }
    p
}
