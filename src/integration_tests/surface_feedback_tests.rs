use bevy::prelude::*;
#[test]
fn original_water_and_magma_queues_match_all_layer_swaps_and_directional_uvs() {
    let source: serde_json::Value = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "surface-feedback24.json"
    ))
    .unwrap();
    let mut state = sc_render::animated_texture::Animation::default();
    for tick in 0..=240 {
        let quads = state.quads(tick as f64 / 60., if tick == 0 { 0. } else { 1. / 60. });
        if let Some(frame) = source["frames"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["tick"] == tick)
        {
            for (q, expected) in quads.iter().zip(frame["quads"].as_array().unwrap()) {
                let actual = [
                    q.slot[0] as f64 * 32.,
                    q.slot[1] as f64 * 32.,
                    (q.slot[0] + 1) as f64 * 32.,
                    (q.slot[1] + 1) as f64 * 32.,
                    q.min[0] as f64,
                    q.min[1] as f64,
                    q.max[0] as f64,
                    q.max[1] as f64,
                    q.alpha as f64,
                ];
                for (i, a) in actual.iter().enumerate() {
                    assert!(
                        (a - expected[i].as_f64().unwrap()).abs() < 0.000001,
                        "tick{tick} channel{i}: {a} != {}",
                        expected[i]
                    );
                }
            }
            assert_eq!(quads.len(), frame["quads"].as_array().unwrap().len());
        }
    }
}
#[test]
fn original_ivy_and_wild_rye_use_climate_while_cultivated_stages_use_their_own_tiles() {
    let source: serde_json::Value = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "surface-feedback24.json"
    ))
    .unwrap();
    for row in source["plants"].as_array().unwrap() {
        let value = row[0].as_u64().unwrap() as u32;
        let id = (value & 1023) as u16;
        let tint = sc_world::terrain::tint_color(
            if id == 174 && value >> 14 & 8 != 0 {
                19
            } else {
                id
            },
            row[1].as_u64().unwrap() as u8,
            row[2].as_u64().unwrap() as u8,
            64,
            true,
        );
        let c = Color::linear_rgba(tint[0], tint[1], tint[2], tint[3])
            .to_srgba()
            .to_u8_array();
        for i in 0..3 {
            assert_eq!(c[i] as u64, row[i + 3].as_u64().unwrap(), "{row}");
        }
        if id == 174 {
            assert_eq!(
                sc_render::render::rye_tile(value) as u64,
                row[6].as_u64().unwrap()
            );
        }
    }
}
#[test]
fn fresh_drops_bridge_a_cell_removal_and_never_mutate_authoritative_light() {
    let mut w = sc_world::terrain::Terrain::new(42, true);
    let mut chunk = sc_world::terrain::Chunk::empty();
    chunk.light = Some(sc_world::sections::LightSections::uniform(15));
    w.chunks.insert(IVec2::ZERO, chunk);
    let p = IVec3::new(8, 80, 8);
    w.edit(p, 3);
    let index = (80 + 256 * (8 + 16 * 8)) as usize;
    w.chunks
        .get_mut(&IVec2::ZERO)
        .unwrap()
        .light
        .as_mut()
        .unwrap()
        .set_index(index, 0);
    assert_eq!(
        sc_render::item_lighting::fresh(&w, p.as_vec3() + Vec3::splat(0.5), 0, true),
        14
    );
    assert_eq!(
        sc_render::item_lighting::fresh(&w, p.as_vec3() + Vec3::splat(0.5), 0, false),
        0
    );
    assert_eq!(w.light_at(p), 0);
    w.edit(p, 0);
    w.chunks
        .get_mut(&IVec2::ZERO)
        .unwrap()
        .light_preview
        .insert(index, 14);
    assert_eq!(sc_render::item_lighting::sample(&w, p.as_vec3(), 0), 14);
    assert_eq!(w.light_at(p), 0);
    w.chunks
        .get_mut(&IVec2::ZERO)
        .unwrap()
        .light
        .as_mut()
        .unwrap()
        .fill(0);
    w.chunks
        .get_mut(&IVec2::ZERO)
        .unwrap()
        .light_preview
        .clear();
    w.edit(p, 3);
    assert_eq!(sc_render::item_lighting::fresh(&w, p.as_vec3(), 0, true), 0);
}
#[test]
fn animation_modifies_only_the_fluid_tiles_and_keeps_source_and_other_mips_unchanged() {
    use bevy::{
        asset::RenderAssetUsages,
        render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    };
    let source: Vec<_> = (0..512 * 512)
        .flat_map(|i| {
            [
                (i % 251) as u8,
                ((i / 512) % 253) as u8,
                ((i * 7) % 255) as u8,
                255,
            ]
        })
        .collect();
    let mut image = Image::new(
        Extent3d {
            width: 512,
            height: 512,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        source.clone(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    sc_render::world_texture::prepare(&mut image).unwrap();
    let initial = image.data.clone().unwrap();
    let mut a = sc_render::animated_texture::Animation::default();
    let mut quads = Vec::new();
    for tick in 0..=90 {
        quads = a.quads(tick as f64 / 60., if tick == 0 { 0. } else { 1. / 60. });
    }
    sc_render::animated_texture::paint(&source, image.data.as_mut().unwrap(), 512, &quads, 5);
    let bytes = image.data.unwrap();
    let mut offset = 0;
    let mut width = 512;
    for _ in 0..5 {
        let tile = width / 16;
        for y in 0..width {
            for x in 0..width {
                let fluid = quads
                    .iter()
                    .any(|q| q.slot == [(x / tile) as i32, (y / tile) as i32]);
                let i = offset + (y * width + x) * 4;
                if !fluid {
                    assert_eq!(bytes[i..i + 4], initial[i..i + 4]);
                }
            }
        }
        offset += width * width * 4;
        width /= 2;
    }
    assert_ne!(bytes, initial);
}
#[test]
fn bulb_frame_uses_source_copper_or_paint_and_only_the_bulb_is_emissive() {
    for face in 0..6 {
        for intensity in [0, 1, 7, 15] {
            let value = 139 | ((face | (intensity << 3)) << 14);
            let (frame, emissive) = sc_world::electric_shapes::appearance(value, 0).unwrap();
            let frame = Color::linear_rgba(frame[0], frame[1], frame[2], frame[3]).to_srgba();
            assert!(frame.red > frame.green * 1.7 && frame.green > frame.blue * 1.5);
            assert!(!emissive);
            assert_eq!(
                sc_world::electric_shapes::appearance(value, 24).unwrap().1,
                intensity > 0
            );
            let paint = value | ((128 | (3 << 8)) << 14);
            assert_ne!(
                sc_world::electric_shapes::appearance(paint, 0).unwrap().0,
                sc_world::electric_shapes::appearance(value, 0).unwrap().0
            );
        }
    }
}
