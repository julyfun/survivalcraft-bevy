//! Client-only dynamic gauges. Their integer readings always come from server snapshots.
use sc_client::{
    Session,
    client::Client,
};
use sc_world::{
    terrain::Terrain,
    thermometer,
};
use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*};
use std::collections::{BTreeMap, HashMap};
#[derive(Resource, Default)]
pub struct Presentation {
    entities: BTreeMap<[i32; 3], (Entity, u32, i32)>,
    meshes: HashMap<(u32, i32), Handle<Mesh>>,
    material: Option<Handle<crate::air_fog_view::FogMaterial>>,
}
pub fn mesh(g: &thermometer::Gauge) -> Mesh {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uv = Vec::new();
    let mut colors = Vec::new();
    for tri in g.indices.chunks_exact(3) {
        // Original clockwise fronts become Bevy's counterclockwise fronts. In
        // particular the fluid's geometric normal must face out from the wall.
        let tri = [tri[0], tri[2], tri[1]];
        let p = [tri[0], tri[1], tri[2]].map(|i| {
            let v = g.vertices[i as usize];
            Vec3::new(v[0] - 8., v[1] - 65., v[2] - 8.)
        });
        let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        for (&index, point) in tri.iter().zip(p) {
            let v = g.vertices[index as usize];
            positions.push(point.to_array());
            normals.push(normal.to_array());
            uv.push([v[3] / 32767., v[4] / 32767.]);
            let c = Color::srgba(v[5] / 255., v[6] / 255., v[7] / 255., v[8] / 255.).to_linear();
            colors.push([c.red, c.green, c.blue, c.alpha]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    world: Res<'w, Terrain>,
    client: Res<'w, Client>,
    game: Res<'w, Session>,
    assets: Res<'w, AssetServer>,
    display: ResMut<'w, Presentation>,
}
pub fn update(
    mut commands: Commands,
    view: View,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<crate::air_fog_view::FogMaterial>>,
) {
    let View {
        world,
        client,
        game,
        assets,
        mut display,
    } = view;
    if display.material.is_none() {
        display.material = Some(
            materials.add(crate::air_fog_view::material(StandardMaterial {
                base_color_texture: Some(assets.load("imported/Textures/Blocks.png")),
                perceptual_roughness: 1.,
                reflectance: 0.,
                // The original case already contains both triangle sides; culling
                // keeps its coincident back face from supplying the wrong PBR normal.
                ..default()
            })),
        );
    }
    let Some(particle_material) = display.material.clone() else {
        return;
    };
    let desired: BTreeMap<_, _> = client
        .thermometers
        .iter()
        .filter_map(|m| {
            let value = world.value(IVec3::from_array(m.cell));
            (game.playing && value & 1023 == 120)
                .then_some((m.cell, (value >> 14, m.reading.clamp(0, 20))))
        })
        .collect();
    display.entities.retain(|p, (e, data, reading)| {
        let keep = desired.get(p) == Some(&(*data, *reading));
        if !keep {
            commands.entity(*e).despawn();
        }
        keep
    });
    for (point, (data, reading)) in desired {
        if display.entities.contains_key(&point) {
            continue;
        }
        let Some(g) = thermometer::gauge(data, reading) else {
            continue;
        };
        debug_assert_eq!((g.data, g.reading), (data, reading));
        let handle = display
            .meshes
            .entry((data, reading))
            .or_insert_with(|| meshes.add(mesh(g)))
            .clone();
        let e = commands
            .spawn((
                Mesh3d(handle),
                MeshMaterial3d(particle_material.clone()),
                Transform::from_translation(IVec3::from_array(point).as_vec3()),
            ))
            .id();
        display.entities.insert(point, (e, data, reading));
    }
}

/// End the view lifetime before a different world can reuse its IDs.
pub fn clear(world: &mut World) {
    let old = world.remove_resource::<Presentation>().unwrap_or_default();
    for entity in old.entities.into_values().map(|(entity, _, _)| entity) {
        world.despawn(entity);
    }
    world.insert_resource(Presentation::default());
}
