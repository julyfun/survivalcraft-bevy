//! Text is a child mesh of the sign's front face and shares world depth and fog.
use crate::{
    air_fog_view::{self, FogMaterial},
    item_lighting::ModelLight,
    player_names::Glyphs,
};
use bevy::{light::NotShadowCaster, prelude::*};
use sc_client::{bridge::WorldScoped, client::Client};
use sc_world::{sign::SignData, terrain::Terrain};

#[derive(Component)]
pub struct Surface {
    cell: [i32; 3],
    data: SignData,
    placement: u32,
    light: ModelLight,
    materials: Vec<Handle<FogMaterial>>,
}

fn face(value: u32) -> Transform {
    let data = value >> 14;
    // Both boards are 1 x 7/16 blocks, with a 1/16 thick plank.
    let (turns, height, depth) = if matches!(value & 1023, 98 | 211) {
        ((data & 3) * 2, 15. / 32., -7. / 16.)
    } else {
        (
            data & 7,
            if data & 8 == 0 { 25. / 32. } else { 7. / 32. },
            1. / 32.,
        )
    };
    let rotation = Quat::from_rotation_y(turns as f32 * std::f32::consts::FRAC_PI_4);
    let front = rotation * Vec3::Z;
    Transform::from_translation(Vec3::new(0.5, height, 0.5) + front * (depth + 0.002))
        .with_rotation(rotation)
}

const LINK: [u8; 3] = [0, 0, 64];
type Lettering = Vec<(Option<Handle<Image>>, Mesh)>;

fn lettering(
    glyphs: &mut Glyphs,
    entity: Entity,
    data: &SignData,
    transform: &mut Transform,
) -> Result<Lettering, TextError> {
    let mut text = String::new();
    let mut colors = [[0; 3]; 4];
    let linked = !data.url.is_empty();
    for (i, (line, color)) in data
        .lines
        .iter()
        .zip(data.colors)
        .filter(|(line, _)| !line.trim().is_empty())
        .enumerate()
    {
        if i > 0 {
            text.push('\n');
        }
        text.push_str(line);
        colors[i] = if linked { LINK } else { color };
    }
    let layout = glyphs.layout(entity, &text, Justify::Center)?;
    // Measure the ink, including bearings and glyphs from the Chinese fallback atlas.
    let mut lines = [Rect::EMPTY; 4];
    for glyph in &layout.glyphs {
        let line = &mut lines[glyph.line_index as usize];
        *line = line.union(Rect::from_center_size(
            glyph.position,
            glyph.atlas_info.rect.size(),
        ));
    }
    if layout.glyphs.is_empty() {
        return Ok(Vec::new());
    }
    let mut bounds = lines.iter().fold(Rect::EMPTY, |all, line| all.union(*line));
    if linked {
        bounds.max.y += 4.;
    }
    let scale = (Vec2::new(0.92, 0.375) / bounds.size().max(Vec2::ONE)).min_element();
    transform.scale = Vec3::splat(scale);
    let origin = bounds.center();
    let mut runs: Lettering = glyphs
        .runs(layout, origin, |line| colors[line])?
        .into_iter()
        .map(|(texture, mesh)| (Some(texture), mesh))
        .collect();
    if linked {
        let mut bars = Vec::new();
        for line in lines.into_iter().filter(|line| !line.is_empty()) {
            for corner in [Vec2::ZERO, Vec2::Y, Vec2::ONE, Vec2::X] {
                let p = Vec2::new(line.min.x, line.max.y + 2.)
                    + corner * Vec2::new(line.width(), 2.)
                    - origin;
                bars.push(sc_core::Vertex {
                    p: [p.x, -p.y, 0.],
                    uv: [0.; 2],
                    color: [LINK[0], LINK[1], LINK[2], 255],
                });
            }
        }
        runs.push((
            None,
            crate::block_debris_view::vertices_mesh(&bars, Vec3::NEG_Z),
        ));
    }
    Ok(runs)
}

pub fn update(
    mut commands: Commands,
    client: Res<Client>,
    terrain: Res<Terrain>,
    time: Res<Time<Real>>,
    mut surfaces: Query<(Entity, &mut Surface, &Transform)>,
    mut glyphs: Glyphs,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<FogMaterial>>),
) {
    let now = time.elapsed_secs_f64();
    let mut pending: Vec<_> = client
        .signs
        .iter()
        .filter_map(|(cell, data)| {
            let value = terrain.value(IVec3::from_array(*cell));
            (sc_world::electric_parameter::sign(value)
                && data.lines.iter().any(|s| !s.trim().is_empty()))
            .then_some((*cell, value & (1023 | (15 << 14)), data))
        })
        .collect();
    for (entity, mut surface, transform) in &mut surfaces {
        let Some(index) = pending.iter().position(|&(cell, placement, data)| {
            cell == surface.cell && placement == surface.placement && data == &surface.data
        }) else {
            commands.entity(entity).despawn();
            continue;
        };
        pending.swap_remove(index);
        if surface.light.update(&terrain, transform.translation, now) {
            for handle in &surface.materials {
                if let Some(mut material) = materials.get_mut(handle) {
                    material.base.base_color = surface.light.tint.into();
                }
            }
        }
    }
    for (cell, placement, data) in pending {
        let mut transform = face(placement);
        transform.translation += IVec3::from_array(cell).as_vec3();
        let mut root = commands.spawn_empty();
        let runs = match lettering(&mut glyphs, root.id(), data, &mut transform) {
            Ok(runs) => runs,
            Err(error) => {
                if !matches!(error, TextError::NoSuchFont) {
                    warn_once!("Cannot lay out sign: {error}");
                }
                root.despawn();
                continue;
            }
        };
        let light = ModelLight::new(&terrain, transform.translation, now);
        let mut handles = Vec::with_capacity(runs.len());
        root.with_children(|parent| {
            for (texture, mesh) in runs {
                let material = materials.add(air_fog_view::material(StandardMaterial {
                    base_color: light.tint.into(),
                    base_color_texture: texture,
                    alpha_mode: AlphaMode::Blend,
                    unlit: true,
                    ..default()
                }));
                parent.spawn((
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(material.clone()),
                    NotShadowCaster,
                ));
                handles.push(material);
            }
        });
        root.insert((
            WorldScoped,
            transform,
            Visibility::Inherited,
            Surface {
                cell,
                placement,
                data: data.clone(),
                light,
                materials: handles,
            },
        ));
    }
}

#[test]
fn latin_and_chinese_ink_keep_line_colors_and_fit_the_board() {
    use bevy::{
        ecs::system::RunSystemOnce,
        mesh::VertexAttributeValues,
        text::{FontAtlasSet, FontCx, FontSource, LayoutCx, ScaleCx, TextPipeline},
    };
    let mut app = App::new();
    app.init_resource::<Assets<Font>>()
        .init_resource::<Assets<Image>>()
        .init_resource::<FontCx>()
        .init_resource::<LayoutCx>()
        .init_resource::<ScaleCx>()
        .init_resource::<TextPipeline>()
        .init_resource::<FontAtlasSet>()
        .add_systems(Update, bevy::text::load_font_assets_into_font_collection);
    let handles = [
        sc_i18n::native_fonts::PERICLES,
        "fonts/Xiaolai/Xiaolai-Regular.ttf",
    ]
    .map(|file| {
        let path = sc_core::test_fixtures::workspace_path(format!("assets/{file}"));
        let bytes = std::fs::read(path).unwrap();
        app.world_mut()
            .resource_mut::<Assets<Font>>()
            .add(Font::from_bytes(bytes))
    });
    app.insert_resource(sc_i18n::native_fonts::Fonts(FontSource::list(handles)));
    app.update();
    app.world_mut()
        .run_system_once(|mut glyphs: Glyphs| {
            let data = SignData {
                lines: ["ABC", "", "中文", ""].map(String::from),
                colors: [[255, 0, 0], [0; 3], [0, 255, 0], [0; 3]],
                ..default()
            };
            let mut transform = Transform::IDENTITY;
            let runs = lettering(&mut glyphs, Entity::PLACEHOLDER, &data, &mut transform).unwrap();
            assert!(runs.len() >= 2);
            let mut totals = [0; 2];
            for (_, mesh) in runs {
                let Some(VertexAttributeValues::Float32x3(points)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!()
                };
                let Some(VertexAttributeValues::Float32x4(colors)) =
                    mesh.attribute(Mesh::ATTRIBUTE_COLOR)
                else {
                    panic!()
                };
                for (point, color) in points.iter().zip(colors) {
                    let p = transform.transform_point(Vec3::from_array(*point));
                    assert!(p.x.abs() < 0.47 && p.y.abs() < 0.19);
                    let index = usize::from(color[1] > 0.9);
                    assert!(color[index] > 0.9);
                    totals[index] += 1;
                }
            }
            assert_eq!(totals, [12, 8]);
            let linked = SignData {
                url: "https://example.org".into(),
                ..data
            };
            let runs =
                lettering(&mut glyphs, Entity::PLACEHOLDER, &linked, &mut transform).unwrap();
            let (texture, bars) = runs.last().unwrap();
            assert!(texture.is_none());
            assert_eq!(bars.count_vertices(), 8);
            for (_, mesh) in runs {
                let Some(VertexAttributeValues::Float32x4(colors)) =
                    mesh.attribute(Mesh::ATTRIBUTE_COLOR)
                else {
                    panic!()
                };
                assert!(colors.iter().all(|c| c[0] == 0. && c[1] == 0. && c[2] > 0.));
            }
        })
        .unwrap();
}

#[test]
fn text_plane_is_just_outside_every_sign_front() {
    for id in [97, 98, 210, 211] {
        let count = if matches!(id, 98 | 211) { 4 } else { 16 };
        for orientation in 0..count {
            let value = id | (orientation << 14);
            let transform = face(value);
            let mesh = sc_world::shapes::variant(value).unwrap();
            let mut min = Vec3::splat(f32::INFINITY);
            let mut max = Vec3::splat(f32::NEG_INFINITY);
            for v in &mesh.vertices[..24] {
                let offset = Vec3::new(v[0], v[1], v[2]) - transform.translation;
                let local = transform.rotation.inverse() * offset;
                min = min.min(local);
                max = max.max(local);
            }
            assert!((min.x + 0.5).abs() < 0.001 && (max.x - 0.5).abs() < 0.001);
            assert!((min.y + 7. / 32.).abs() < 0.001 && (max.y - 7. / 32.).abs() < 0.001);
            assert!((-0.003..-0.001).contains(&max.z), "{id}/{orientation}");
        }
    }
}
