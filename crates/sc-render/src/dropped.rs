//! Presentation of server-owned pickables; physics and collection stay on the server.
use sc_client::{
    Player,
    Session,
    client::Client,
};
use sc_world::{
    catalog::Catalog,
    pickables::Pickable,
    terrain::Terrain,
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
    pub id: u64,
    value: u32,
    material: Handle<crate::weather_splash_view::SplashMaterial>,
    light: u8,
}
#[derive(Resource, Default)]
pub struct DropMeshes {
    brightness: u32,
    meshes: HashMap<(u32, [u32; 3], u8), Handle<Mesh>>,
}
#[derive(SystemParam)]
pub struct DropView<'w> {
    client: Res<'w, Client>,
    game: Res<'w, Session>,
    catalog: Res<'w, Catalog>,
    world: Res<'w, Terrain>,
    assets: Res<'w, AssetServer>,
    time: Res<'w, Time>,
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
pub fn flat(value: u32) -> bool {
    if let Some(model) = crate::draw_models::model(value) {
        return model.billboard;
    }
    sc_world::raycast::cross((value & 1023) as u16) || matches!(value & 1023, 232 | 233 | 248)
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
                sc_world::fluids::atlas_uv(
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
pub fn mesh(
    value: u32,
    catalog: &Catalog,
    cache: &mut DropMeshes,
    meshes: &mut Assets<Mesh>,
    tint: [f32; 4],
) -> Handle<Mesh> {
    lit_mesh(value, catalog, cache, meshes, tint, 15)
}
pub fn lit_mesh(
    value: u32,
    catalog: &Catalog,
    cache: &mut DropMeshes,
    meshes: &mut Assets<Mesh>,
    tint: [f32; 4],
    light: u8,
) -> Handle<Mesh> {
    let tint = if crate::leaves::supported(value) {
        let climate = if tint == [1.; 4] {
            sc_world::terrain::tint_color((value & 1023) as u16, 8, 15, 64, true)
        } else {
            tint
        };
        crate::leaves::color(value, climate, None)
    } else {
        tint
    };
    let brightness = crate::render::dark_area_brightness().to_bits();
    if cache.brightness != brightness {
        cache.meshes.clear();
        cache.brightness = brightness;
    }
    cache
        .meshes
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
                crate::first_person::held_mesh(value, crate::draw_models::Mode::World, catalog)
            };
            if value & 1023 != 248 || mesh.attribute(Mesh::ATTRIBUTE_COLOR).is_some() {
                let canonical = crate::draw_models::model(value).map_or(value, |m| m.value);
                crate::item_lighting::shade(&mut mesh, canonical, light);
            }
            meshes.add(mesh)
        })
        .clone()
}
pub fn material(texture: Handle<Image>) -> crate::weather_splash_view::SplashMaterial {
    let mut m = crate::weather_splash_view::particle_material(StandardMaterial {
        base_color_texture: Some(texture),
        unlit: true,
        alpha_mode: AlphaMode::Premultiplied,
        perceptual_roughness: 1.,
        ..default()
    });
    m.extension.model = true;
    m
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
        let age = game.elapsed - item.creation_time;
        t.scale = target.scale * (4. * age as f32).clamp(0., 1.);
        let delta = Vec3::from_array(item.position) - camera.translation;
        let distance = delta.length();
        let forward = camera.forward().dot(delta);
        visibility.set_if_neq(
            if (game.playing || game.page == sc_client::Page::Craft)
                && distance <= 48.
                && (-0.5..=48.).contains(&forward)
            {
                Visibility::Visible
            } else {
                Visibility::Hidden
            },
        );
        if let Some(current) = materials.get(&drop.material) {
            let position = sample_position(item, game.elapsed);
            drop.light = crate::item_lighting::fresh(
                &world,
                position,
                drop.light,
                item.stuck.is_none() && age < 0.5,
            );
            let p = Vec3::from_array(item.position).floor().as_ivec3();
            let color = world.tint_at(p, (item.value & 1023) as u16, true);
            shape.set_if_neq(Mesh3d(lit_mesh(
                item.value,
                &catalog,
                &mut cache,
                &mut meshes,
                color,
                drop.light,
            )));
            let color = if crate::draw_models::model(item.value).is_some()
                || crate::leaves::supported(item.value)
            {
                [1.; 4]
            } else {
                color
            };
            let fade = (0.25 * (48. - distance)).clamp(0., 1.);
            let color = Color::linear_rgba(
                color[0] * fade,
                color[1] * fade,
                color[2] * fade,
                fade,
            );
            if current.base.base_color != color
                && let Some(mut material) = materials.get_mut(&drop.material)
            {
                material.base.base_color = color;
            }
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
            |m| m.texture(crate::draw_models::Mode::World),
        );
        let material = materials.add(material(assets.load(format!("imported/{texture}"))));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::air_fog_view::Uniform;

    #[test]
    fn dropped_material_uses_model_fog_blending() {
        let m = material(Handle::default());
        assert!(m.base.fog_enabled);
        assert_eq!(m.base.alpha_mode, AlphaMode::Premultiplied);
        assert_eq!(Uniform::from(&m.extension).layer.w, 1.);
    }
}
