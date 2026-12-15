//! Upright world-space labels. Meshes belong to the avatar and survive camera movement.
use bevy::{
    ecs::system::SystemParam,
    light::NotShadowCaster,
    prelude::*,
    text::{
        ComputedTextBlock, FontAtlasSet, FontCx, LayoutCx, RemSize, ScaleCx, TextBounds, TextElement,
        TextLayoutInfo, TextPipeline,
    },
};
use sc_client::{
    Player,
    client::{Client, PlayerAvatar},
};
use sc_i18n::native_fonts::Fonts;
use sc_world::locomotion::HEIGHT;

const FONT_PX: f32 = 48.;
const EM_METERS: f32 = 0.24;
const ANCHOR: Vec3 = Vec3::new(0., HEIGHT * 1.02, 0.);

#[derive(Component)]
pub struct Label {
    name: String,
    parts: Vec<Entity>,
}

#[derive(SystemParam)]
pub struct Glyphs<'w> {
    family: Res<'w, Fonts>,
    fonts: Res<'w, Assets<Font>>,
    pipeline: ResMut<'w, TextPipeline>,
    font_cx: ResMut<'w, FontCx>,
    layout_cx: ResMut<'w, LayoutCx>,
    scale_cx: ResMut<'w, ScaleCx>,
    atlases: ResMut<'w, FontAtlasSet>,
    images: ResMut<'w, Assets<Image>>,
}

impl Glyphs<'_> {
    fn meshes(&mut self, entity: Entity, name: &str) -> Result<Vec<(Handle<Image>, Mesh)>, TextError> {
        let font = TextFont { font: self.family.0.clone(), ..TextFont::from_font_size(FONT_PX) };
        let span = TextElement::Text {
            text: name,
            font: &font,
            color: Color::WHITE,
            line_height: default(),
            letter_spacing: default(),
        };
        let mut block = ComputedTextBlock::default();
        self.pipeline.update_buffer(
            &self.fonts,
            std::iter::once((entity, 0, span)),
            LineBreak::NoWrap,
            Justify::Left,
            TextBounds::UNBOUNDED,
            1.,
            &mut block,
            &mut self.font_cx,
            &mut self.layout_cx,
            Vec2::ZERO,
            RemSize::default(),
        )?;
        let mut layout = TextLayoutInfo::default();
        self.pipeline.update_text_layout_info(
            &mut layout,
            &mut self.atlases,
            &mut self.images,
            &mut block,
            &mut self.scale_cx,
            TextBounds::UNBOUNDED,
            Justify::Left,
            FontHinting::default(),
        )?;
        // Keep the whole line centered, even when fallback glyphs use another texture.
        let bottom =
            layout.glyphs.iter().map(|g| g.position.y + g.atlas_info.rect.height() * 0.5).fold(0., f32::max);
        let origin = Vec2::new(layout.size.x * 0.5, bottom);
        layout.glyphs.sort_unstable_by_key(|g| g.atlas_info.texture);
        let mut parts = Vec::new();
        for run in layout.glyphs.chunk_by(|a, b| a.atlas_info.texture == b.atlas_info.texture) {
            let atlas = run[0].atlas_info.texture;
            let texture = self.images.get_strong_handle(atlas).ok_or(TextError::MissingAtlasTexture)?;
            let size = self.images.get(atlas).ok_or(TextError::MissingAtlasTexture)?.size_f32();
            let mut vertices = Vec::with_capacity(run.len() * 4);
            for glyph in run {
                let rect = glyph.atlas_info.rect;
                for corner in [Vec2::ZERO, Vec2::Y, Vec2::ONE, Vec2::X] {
                    let offset = corner * rect.size();
                    let p = glyph.position + offset - rect.size() * 0.5 - origin;
                    vertices.push(sc_core::Vertex {
                        p: [p.x, -p.y, 0.],
                        uv: ((rect.min + offset) / size).to_array(),
                        color: [255; 4],
                    });
                }
            }
            parts.push((texture, crate::block_debris_view::vertices_mesh(&vertices, Vec3::NEG_Z)));
        }
        Ok(parts)
    }
}

type Parts<'w, 's> = Query<
    'w,
    's,
    (&'static mut Transform, &'static mut Visibility, &'static MeshMaterial3d<StandardMaterial>),
    (Without<Player>, Without<PlayerAvatar>),
>;

pub fn update(
    mut commands: Commands,
    client: Res<Client>,
    camera: Single<&Transform, With<Player>>,
    avatars: Query<(Entity, &PlayerAvatar, &Transform, Option<&Label>)>,
    mut parts: Parts,
    mut glyphs: Glyphs,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
) {
    for (entity, avatar, body, label) in &avatars {
        let name = client
            .others
            .iter()
            .find(|p| p.id == avatar.0 && p.health > 0.)
            .filter(|p| client.connected && p.id != client.id)
            .map(|p| p.name.as_str());
        let delta = camera.translation - body.transform_point(ANCHOR);
        let alpha = ((12.0 - delta.length()) / 2.0).clamp(0.0, 1.0);
        let facing = Transform {
            translation: ANCHOR,
            rotation: body.rotation.inverse() * Quat::from_rotation_y(delta.x.atan2(delta.z)),
            scale: Vec3::splat(EM_METERS / FONT_PX) / body.scale,
        };
        if let Some(label) = label
            && name == Some(label.name.as_str())
        {
            for &part in &label.parts {
                let Ok((mut transform, mut visible, material)) = parts.get_mut(part) else { continue };
                visible.set_if_neq(if alpha > 0. { Visibility::Inherited } else { Visibility::Hidden });
                if alpha == 0. {
                    continue;
                }
                transform.set_if_neq(facing);
                if let Some(mut mat) = materials.get_mut(material)
                    && mat.base_color.alpha() != alpha
                {
                    mat.base_color.set_alpha(alpha);
                }
            }
            continue;
        }
        if let Some(label) = label {
            for &part in &label.parts {
                commands.entity(part).despawn();
            }
            commands.entity(entity).remove::<Label>();
        }
        let Some(name) = name.filter(|_| alpha > 0.) else { continue };
        let runs = match glyphs.meshes(entity, name) {
            Ok(runs) => runs,
            Err(TextError::NoSuchFont) => continue,
            Err(error) => {
                warn_once!("Cannot lay out player name: {error}");
                continue;
            }
        };
        let mut parts = Vec::new();
        for (texture, mesh) in runs {
            // Standard alpha blending tests world depth without writing it. Hit values bypass it.
            let material = materials.add(StandardMaterial {
                base_color: Color::WHITE.with_alpha(alpha),
                base_color_texture: Some(texture),
                alpha_mode: AlphaMode::Blend,
                cull_mode: None,
                unlit: true,
                fog_enabled: false,
                ..default()
            });
            parts.push(
                commands
                    .spawn((
                        ChildOf(entity),
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(material),
                        facing,
                        NotShadowCaster,
                    ))
                    .id(),
            );
        }
        commands.entity(entity).insert(Label { name: name.to_owned(), parts });
    }
}
