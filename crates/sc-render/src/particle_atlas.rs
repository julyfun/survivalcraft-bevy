use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

pub fn uv(grid: usize, slot: usize, flip_x: bool, flip_y: bool) -> [[f32; 2]; 4] {
    let (x, y) = ((slot % grid) as f32, (slot / grid) as f32);
    [[0., 1.], [1., 1.], [1., 0.], [0., 0.]].map(|[u, v]| {
        let u = if flip_x { 1. - u } else { u };
        let v = if flip_y { 1. - v } else { v };
        [(x + u) / grid as f32, (y + v) / grid as f32]
    })
}

pub fn quad(grid: usize, slot: usize, flip_x: bool, flip_y: bool) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![[-1., -1., 0.], [1., -1., 0.], [1., 1., 0.], [-1., 1., 0.]],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; 4])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv(grid, slot, flip_x, flip_y).to_vec())
    // White preserves the tint and matches the warmed debris pipeline's vertex layout.
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.; 4]; 4])
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}

/// Four variants per frame, with the low two bits selecting horizontal and vertical flips.
pub fn meshes(assets: &mut Assets<Mesh>, grid: usize) -> Vec<Handle<Mesh>> {
    (0..grid * grid * 4)
        .map(|i| assets.add(quad(grid, i / 4, i & 1 != 0, i & 2 != 0)))
        .collect()
}
