//! Replica-only moving geometry. Preserve valid lighting and bridge settling
//! until the replacement static mesh is ready, including at low render rates.
use crate::render::{BlockMesher, MeshLayout, NORMALS};
use bevy::{platform::time::Instant, prelude::*};
use sc_world::{
    moving_blocks::{Kind, Set},
    terrain::{Terrain, key},
};
use std::collections::{BTreeMap, HashMap};
#[derive(Component)]
pub struct Moving(pub u64);
struct View {
    entity: Entity,
    mesh: Handle<Mesh>,
    sample: Set,
    previous: Vec3,
    target: Vec3,
    received: Instant,
    geometry: (IVec3, usize),
    signature: Vec<(IVec2, u64)>,
}
#[derive(Default, Resource)]
pub struct Presentation {
    epoch: u32,
    items: BTreeMap<u64, View>,
    tick: Option<u64>,
    material: Option<Handle<crate::air_fog_view::FogMaterial>>,
}

pub fn mesh(world: &Terrain, set: &Set, anchor: IVec3) -> Option<Mesh> {
    let blocks: HashMap<_, _> = set
        .blocks
        .iter()
        .map(|b| (anchor + IVec3::from(b.offset), b.value))
        .collect();
    let read = |p| blocks.get(&p).copied().unwrap_or(0);
    let mut output = BlockMesher::new(world, MeshLayout::Unified);
    let mut known = true;
    for block in &set.blocks {
        let origin = IVec3::from(block.offset);
        let cell = anchor + origin;
        output.emit(
            cell,
            origin.as_vec3(),
            block.value,
            read,
            |face| read(cell + NORMALS[face]),
            |delta, face| {
                crate::vertex_light::corner(cell + delta, face, |q| {
                    if sc_core::is_valid_y(q.y)
                        && world.chunks.get(&key(q)).is_none_or(|c| c.light.is_none())
                    {
                        known = false;
                    }
                    let (scene, light) = world.display_sample(q);
                    let value = blocks.get(&q).copied().unwrap_or(scene);
                    (
                        light,
                        if value & 1023 == 0 {
                            0
                        } else {
                            crate::vertex_light::shadow(value)
                        },
                    )
                })
            },
        );
        if !known {
            return None;
        }
    }
    let mut mesh = output.unified();
    mesh.asset_usage |= bevy::asset::RenderAssetUsages::MAIN_WORLD;
    Some(mesh)
}

fn landed(world: &Terrain, set: &Set) -> bool {
    let origin = Vec3::from(set.position).round().as_ivec3();
    set.blocks.iter().all(|b| {
        let p = origin + IVec3::from(b.offset);
        if !sc_core::is_valid_y(p.y) {
            return true;
        }
        if world.mesh_pending(key(p)) {
            return false;
        }
        if let Kind::Piston { base, .. } = set.kind
            && b.value & 1023 == sc_core::piston::HEAD_BLOCK_ID
        {
            let value = world.value(base.into());
            if !sc_core::piston::valid(value)
                || sc_core::piston::face(value) != sc_core::piston::head_face(b.value)
            {
                return true;
            }
            if p.to_array() == base {
                return !sc_core::piston::is_extended(value);
            }
        }
        world.get(p) == (b.value & 1023) as u16
    })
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
        let mut position = item.previous.lerp(
            item.target,
            ((now - item.received).as_secs_f32() / sc_world::protocol::DT).min(1.),
        );
        let velocity = if let Some(set) = client.moving.iter().find(|s| s.id == id) {
            if new_tick {
                item.previous = position;
                item.target = Vec3::from_array(set.position);
                item.received = now;
            }
            set.velocity
        } else if let Some(set) = client.settled.iter().find(|s| s.id == id) {
            position = Vec3::from_array(set.position).round();
            let superseded = client.moving.iter().any(|s| {
                matches!(
                    (s.kind, set.kind),
                    (Kind::Piston { base: a, .. }, Kind::Piston { base: b, .. }) if a == b
                )
            });
            if superseded || landed(&world, set) {
                removed.push(id);
                continue;
            }
            set.velocity
        } else {
            removed.push(id);
            continue;
        };
        // A set keeps its payload for its lifetime. Only the trailing shaft changes.
        let set = &mut item.sample;
        set.position = position.to_array();
        set.velocity = velocity;
        set.update_shaft();
        let anchor = set.anchor();
        let key = (anchor, set.blocks.len());
        let sig = signature(&world, set);
        if (item.geometry != key || item.signature != sig)
            && let Some(geometry) = mesh(&world, set, anchor)
        {
            match meshes.insert(item.mesh.id(), geometry) {
                Ok(()) => {
                    commands
                        .entity(item.entity)
                        .remove::<bevy::camera::primitives::Aabb>();
                    item.geometry = key;
                    item.signature = sig;
                }
                Err(error) => warn!("Cannot replace moving block mesh: {error}"),
            }
        }
        if let Ok((mut t, mut visibility)) = transforms.get_mut(item.entity) {
            t.translation = position;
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
        let start = Vec3::from_array(set.start).round().as_ivec3();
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
                sample: set.clone(),
                previous: position,
                target: position,
                received: now,
                geometry: (anchor, set.blocks.len()),
                signature: signature(&world, set),
            },
        );
    }
}

#[test]
fn moving_piston_rebuilds_geometry_at_a_fixed_anchor() {
    use sc_world::moving_blocks::Block;
    use sc_client::client::{Client, Welcome};
    use sc_core::piston::{PistonMode, head_value};
    let mut terrain = Terrain::new(42, true);
    let mut chunk = sc_world::terrain::Chunk::empty();
    chunk.light = Some(sc_world::sections::LightSections::uniform(15));
    terrain.chunks.insert(IVec2::ZERO, chunk);
    let head = head_value(PistonMode::Pushing, 1, false);
    let shaft = head_value(PistonMode::Pushing, 1, true);
    let mut client = Client::dormant();
    client.connected = true;
    let mut set = Set {
        id: 1,
        kind: Kind::Piston {
            base: [5, 70, 5],
            smoothness: [0., 0.5],
        },
        start: [5.01, 70., 5.],
        position: [6., 70., 5.],
        target: [8., 70., 5.],
        speed: 5.,
        acceleration: 0.,
        drag: 0.,
        velocity: [5., 0., 0.],
        blocks: vec![Block {
            offset: [0; 3],
            value: head,
        }],
    };
    let anchor = set.anchor();
    for value in [237, 48, 52, 98, 142, head, shaft] {
        set.blocks[0].value = value;
        let moving = mesh(&terrain, &set, anchor).unwrap();
        terrain.edit(anchor, value);
        let placed = crate::render::block_mesh(&terrain, anchor);
        assert!(moving.count_vertices() > 0);
        assert_eq!(moving.count_vertices(), placed.count_vertices());
        assert_eq!(
            moving.indices().unwrap().len(),
            placed.indices().unwrap().len()
        );
        if value == head || value == shaft {
            assert_ne!(moving.count_vertices(), 24);
        }
        terrain.edit(anchor, 0);
    }
    set.blocks[0].value = head;
    client.moving.push(set);
    let mut session = sc_client::Session::from_welcome(&Welcome::menu());
    session.started = true;
    let mut world = World::new();
    world.insert_resource(terrain);
    world.insert_resource(client);
    world.insert_resource(session);
    world.insert_resource(crate::world_texture::WorldAtlas {
        image: default(),
        source: default(),
        source_pixels: vec![],
        has_leaf_sprigs: false,
        pending_reload: false,
        reload_queued: false,
        averages: default(),
    });
    world.init_resource::<Presentation>();
    world.init_resource::<Assets<Mesh>>();
    world.init_resource::<Assets<crate::air_fog_view::FogMaterial>>();
    for (rods, visible) in [(0, 0), (1, 0), (0, 1), (0, 0)] {
        let mut client = world.resource_mut::<Client>();
        client.moving_tick += 1;
        let set = &mut client.moving[0];
        set.position[0] = 6. + rods as f32 * 0.1;
        set.blocks.resize(
            1 + rods,
            Block {
                offset: [-1, 0, 0],
                value: shaft,
            },
        );
        assert_eq!(set.anchor(), anchor);
        world.run_system_cached(update).unwrap();
        let view = &world.resource::<Presentation>().items[&1];
        let geometry = world.resource::<Assets<Mesh>>().get(&view.mesh).unwrap();
        let vertices = |v| sc_world::shapes::variant(v).unwrap().vertices.len();
        assert_eq!(
            geometry.count_vertices(),
            vertices(head) + visible * vertices(shaft)
        );
        let mut display = world.resource_mut::<Presentation>();
        display.items.get_mut(&1).unwrap().received -= std::time::Duration::from_secs(1);
    }

    let mut client = world.resource_mut::<Client>();
    client.settled = std::mem::take(&mut client.moving);
    world.resource_mut::<Terrain>().edit(anchor, head);
    world.run_system_cached(update).unwrap();
    assert!(world.resource::<Presentation>().items.contains_key(&1));
    world.resource_mut::<Terrain>().dirty.clear();
    world.run_system_cached(update).unwrap();
    assert!(world.resource::<Presentation>().items.is_empty());
}
