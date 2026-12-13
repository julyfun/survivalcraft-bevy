//! Replica-only moving geometry. Preserve valid lighting and bridge settling
//! until the replacement static mesh is ready, including at low render rates.
use sc_world::{
    moving_blocks::Set,
    terrain::Terrain,
};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    platform::time::Instant,
    prelude::*,
};
use std::collections::{BTreeMap, HashMap};
#[derive(Component)]
pub struct Moving(pub u64);
struct View {
    entity: Entity,
    mesh: Handle<Mesh>,
    set: Set,
    previous: Vec3,
    target: Vec3,
    received: Instant,
    anchor: IVec3,
    signature: Vec<(IVec2, u64)>,
    retired: u8,
}
#[derive(Default, Resource)]
pub struct Presentation {
    epoch: u64,
    items: BTreeMap<u64, View>,
    tick: Option<u64>,
    material: Option<Handle<crate::air_fog_view::FogMaterial>>,
}
const NORMALS: [IVec3; 6] = [
    IVec3::Z,
    IVec3::X,
    IVec3::NEG_Z,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
];
pub fn mesh(world: &Terrain, set: &Set, anchor: IVec3) -> Option<Mesh> {
    let blocks: HashMap<_, _> = set.blocks.iter().map(|b| (b.offset, b.value)).collect();
    let mut pos = Vec::new();
    let mut normals = Vec::new();
    let mut uv = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    for block in &set.blocks {
        let origin = IVec3::from_array(block.offset);
        let cell = anchor + origin;
        for face in 0..6 {
            if blocks
                .get(&(origin + NORMALS[face]).to_array())
                .is_some_and(|&v| {
                    crate::render::occludes(
                        v,
                        [2, 3, 0, 1, 5, 4][face],
                        (block.value & 1023) as u16,
                    )
                })
            {
                continue;
            }
            let base = pos.len() as u32;
            let tile = crate::render::tile((block.value & 1023) as u16, face);
            for (i, &corner) in crate::render::CORNERS[face].iter().enumerate() {
                let p = cell + IVec3::from_array(corner);
                let mut known = true;
                let light = crate::vertex_light::corner(p, face, |q| {
                    if (0..256).contains(&q.y)
                        && world
                            .chunks
                            .get(&sc_world::terrain::key(q))
                            .is_none_or(|c| c.light.is_none())
                    {
                        known = false;
                    }
                    let (scene, light) = world.display_sample(q);
                    // The source builds a ShadowBlock halo, then overlays the
                    // moving cells while retaining the scene's sampled light.
                    let value = blocks
                        .get(&(q - anchor).to_array())
                        .copied()
                        .unwrap_or(scene);
                    (
                        light,
                        if value & 1023 == 0 {
                            0
                        } else {
                            crate::vertex_light::shadow(value)
                        },
                    )
                });
                if !known {
                    return None;
                }
                pos.push((origin + IVec3::from_array(corner)).as_vec3().to_array());
                normals.push(NORMALS[face].as_vec3().to_array());
                uv.push(sc_world::fluids::atlas_uv(
                    tile,
                    if matches!(i, 0 | 3) { 0.01 } else { 0.99 },
                    if i < 2 { 0.99 } else { 0.01 },
                    false,
                ));
                colors.push(crate::render::lit_color(
                    [1.; 4],
                    crate::render::light_intensity(light)
                        * [0.84, 0.62, 0.84, 0.62, 1., 0.5][face],
                ));
            }
            let triangles = if matches!(face, 1 | 2 | 4) {
                sc_world::fluids::TOP_TRIANGLES
            } else {
                [0, 1, 2, 0, 2, 3]
            };
            indices.extend(triangles.map(|i| base + i));
        }
    }
    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices)),
    )
}
fn signature(world: &Terrain, set: &Set) -> Vec<(IVec2, u64)> {
    let (lo, hi) = set.bounds(false);
    let (lo, hi) = (
        sc_world::terrain::key(lo.floor().as_ivec3() - IVec3::ONE),
        sc_world::terrain::key(hi.ceil().as_ivec3() + IVec3::ONE),
    );
    let brightness = u64::from(crate::render::dark_area_brightness().to_bits());
    let mut keys = vec![(IVec2::splat(i32::MIN), brightness)];
    for x in lo.x..=hi.x {
        for z in lo.y..=hi.y {
            let k = IVec2::new(x, z);
            keys.push((k, world.lights.get(&k).map_or(0, |l| l.revision)));
        }
    }
    keys
}
#[expect(
    clippy::too_many_arguments,
    reason = "replica mesh lifecycle and renderer assets"
)]
pub fn update(
    mut commands: Commands,
    mut display: ResMut<Presentation>,
    client: Res<sc_client::client::Client>,
    world: Res<Terrain>,
    game: Res<sc_client::Session>,
    atlas: Res<crate::world_texture::WorldAtlas>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<crate::air_fog_view::FogMaterial>>,
    mut transforms: Query<(&mut Transform, &mut Visibility), With<Moving>>,
) {
    if !client.connected || !game.started || display.epoch != client.world_resets {
        for (_, item) in std::mem::take(&mut display.items) {
            commands.entity(item.entity).despawn();
            meshes.remove(item.mesh.id());
        }
        display.tick = None;
        display.epoch = client.world_resets;
        if !client.connected || !game.started {
            return;
        }
    }
    if display.material.is_none() {
        display.material = Some(
            materials.add(crate::air_fog_view::material(StandardMaterial {
                base_color_texture: Some(atlas.image.clone()),
                unlit: true,
                cull_mode: None,
                alpha_mode: AlphaMode::Mask(0.35),
                ..default()
            })),
        );
    }
    let Some(particle_material) = display.material.clone() else {
        return;
    };
    let now = Instant::now();
    let new_tick = display.tick != Some(client.moving_tick);
    display.tick = Some(client.moving_tick);
    let mut removed = Vec::new();
    for (&id, item) in &mut display.items {
        if let Some(set) = client.moving.iter().find(|s| s.id == id) {
            if new_tick {
                item.previous = item.previous.lerp(
                    item.target,
                    (item.received.elapsed().as_secs_f32() / sc_world::protocol::DT).min(1.),
                );
                item.target = Vec3::from_array(set.position);
                item.received = now;
                item.set = set.clone();
            }
        } else if let Some(set) = client.settled.iter().find(|s| s.id == id) {
            item.set = set.clone();
            item.previous = Vec3::from_array(set.position);
            item.target = item.previous;
            item.retired = item.retired.saturating_add(1);
            let base = Vec3::from_array(set.position).round().as_ivec3();
            let ready = set.blocks.iter().all(|b| {
                let p = base + IVec3::from_array(b.offset);
                !(0..256).contains(&p.y)
                    || (world.value(p) == b.value && !world.mesh_pending(sc_world::terrain::key(p)))
            });
            if item.retired >= 4 && ready {
                removed.push(id);
                continue;
            }
        } else {
            removed.push(id);
            continue;
        }
        let anchor = item.set.anchor();
        let sig = signature(&world, &item.set);
        if (anchor != item.anchor || sig != item.signature)
            && let Some(geometry) = mesh(&world, &item.set, anchor)
        {
            match meshes.insert(item.mesh.id(), geometry) {
                Ok(()) => {
                    item.anchor = anchor;
                    item.signature = sig;
                }
                Err(error) => warn!("Cannot replace moving block mesh: {error}"),
            }
        }
        if let Ok((mut t, mut visibility)) = transforms.get_mut(item.entity) {
            t.translation = item.previous.lerp(
                item.target,
                (item.received.elapsed().as_secs_f32() / sc_world::protocol::DT).min(1.),
            );
            *visibility = if game.world_view_visible() {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
        }
    }
    for id in removed {
        if let Some(item) = display.items.remove(&id) {
            commands.entity(item.entity).despawn();
            meshes.remove(item.mesh.id());
        }
    }
    for set in &client.moving {
        if display.items.contains_key(&set.id) {
            continue;
        }
        let start = Vec3::from_array(set.start).as_ivec3();
        if set
            .blocks
            .iter()
            .any(|b| world.value(start + IVec3::from_array(b.offset)) == b.value)
        {
            continue;
        }
        let anchor = set.anchor();
        let Some(geometry) = mesh(&world, set, anchor) else {
            continue;
        };
        let handle = meshes.add(geometry);
        let position = Vec3::from_array(set.position);
        let entity = commands
            .spawn((
                Moving(set.id),
                Mesh3d(handle.clone()),
                MeshMaterial3d(particle_material.clone()),
                Transform::from_translation(position),
                Visibility::Visible,
            ))
            .id();
        display.items.insert(
            set.id,
            View {
                entity,
                mesh: handle,
                set: set.clone(),
                previous: position,
                target: position,
                received: now,
                anchor,
                signature: signature(&world, set),
                retired: 0,
            },
        );
    }
}
