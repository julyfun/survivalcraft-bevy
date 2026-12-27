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
    chat::ChatLog,
    client::{Client, PlayerAvatar},
};
use sc_i18n::native_fonts::Fonts;
use sc_world::{
    chat::{DISPLAY_DURATION, FADE_SECS},
    locomotion::HEIGHT,
};

const FONT_PX: f32 = 48.;
const EM_METERS: f32 = 0.24;
const ANCHOR: Vec3 = Vec3::new(0., HEIGHT * 1.02, 0.);
const CHAT_ANCHOR: Vec3 = Vec3::new(0., HEIGHT * 1.02 + 0.30, 0.);

#[derive(Component)]
pub struct Label {
    name: String,
    parts: Vec<Entity>,
}

#[derive(Component)]
pub struct Speech {
    text: String,
    start: f64,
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
    pub(crate) fn layout(
        &mut self,
        entity: Entity,
        text: &str,
        justify: Justify,
    ) -> Result<TextLayoutInfo, TextError> {
        // A font list can silently use a partial fallback while assets are loading.
        if let bevy::text::FontSource::List(sources) = &self.family.0
            && sources.iter().any(|s| matches!(s, bevy::text::FontSource::Handle(h) if !self.fonts.contains(h)))
        {
            return Err(TextError::NoSuchFont);
        }
        let font = TextFont { font: self.family.0.clone(), ..TextFont::from_font_size(FONT_PX) };
        let span = TextElement::Text {
            text,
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
            justify,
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
            justify,
            FontHinting::default(),
        )?;
        Ok(layout)
    }

    fn meshes(&mut self, entity: Entity, name: &str) -> Result<Vec<(Handle<Image>, Mesh)>, TextError> {
        let layout = self.layout(entity, name, Justify::Left)?;
        // Keep the whole line centered, even when fallback glyphs use another texture.
        let bottom =
            layout.glyphs.iter().map(|g| g.position.y + g.atlas_info.rect.height() * 0.5).fold(0., f32::max);
        let origin = Vec2::new(layout.size.x * 0.5, bottom);
        self.runs(layout, origin, |_| [255; 3])
    }

    pub(crate) fn runs(
        &mut self,
        mut layout: TextLayoutInfo,
        origin: Vec2,
        line_color: impl Fn(usize) -> [u8; 3],
    ) -> Result<Vec<(Handle<Image>, Mesh)>, TextError> {
        layout.glyphs.sort_unstable_by_key(|g| g.atlas_info.texture);
        let mut parts = Vec::new();
        for run in layout.glyphs.chunk_by(|a, b| a.atlas_info.texture == b.atlas_info.texture) {
            let atlas = run[0].atlas_info.texture;
            let texture = self.images.get_strong_handle(atlas).ok_or(TextError::MissingAtlasTexture)?;
            let size = self.images.get(atlas).ok_or(TextError::MissingAtlasTexture)?.size_f32();
            let mut vertices = Vec::with_capacity(run.len() * 4);
            for glyph in run {
                let rect = glyph.atlas_info.rect;
                let [r, g, b] = line_color(glyph.line_index as usize);
                for corner in [Vec2::ZERO, Vec2::Y, Vec2::ONE, Vec2::X] {
                    let offset = corner * rect.size();
                    let p = glyph.position + offset - rect.size() * 0.5 - origin;
                    vertices.push(sc_core::Vertex {
                        p: [p.x, -p.y, 0.],
                        uv: ((rect.min + offset) / size).to_array(),
                        color: [r, g, b, 255],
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

type Avatars<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static PlayerAvatar, &'static Transform, Option<&'static Label>, Option<&'static Speech>),
>;

#[allow(clippy::too_many_arguments)]
pub fn update(
    mut commands: Commands,
    client: Res<Client>,
    chat_log: Option<Res<ChatLog>>,
    time: Res<Time<Real>>,
    camera: Single<&Transform, With<Player>>,
    avatars: Avatars,
    mut parts: Parts,
    mut glyphs: Glyphs,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
) {
    let now = time.elapsed_secs_f64();
    for (entity, avatar, body, label, speech) in &avatars {
        let name = client
            .others
            .iter()
            .find(|p| p.id == avatar.0 && p.health > 0.)
            .filter(|p| client.connected && p.id != client.id)
            .map(|p| p.name.as_str());
        let delta = camera.translation - body.transform_point(ANCHOR);
        let alpha = ((12.0 - delta.length()) / 2.0).clamp(0.0, 1.0);
        let facing = |anchor| Transform {
            translation: anchor,
            rotation: body.rotation.inverse() * Quat::from_rotation_y(delta.x.atan2(delta.z)),
            scale: Vec3::splat(EM_METERS / FONT_PX) / body.scale,
        };
        let label_parts = sync_text(
            &mut commands,
            entity,
            label.map(|l| (l.name.as_str(), l.parts.as_slice())),
            name,
            alpha,
            facing(ANCHOR),
            &mut parts,
            &mut glyphs,
            &mut meshes,
            &mut materials,
        );
        if let Some(parts) = label_parts {
            match name {
                Some(name) => {
                    commands
                        .entity(entity)
                        .insert(Label { name: name.to_owned(), parts });
                }
                None => {
                    commands.entity(entity).remove::<Label>();
                }
            }
        }
        let bubble = chat_log
            .as_deref()
            .and_then(|log| log.bubbles.get(&avatar.0))
            .filter(|_| name.is_some())
            .and_then(|(text, start)| {
                let remain = (*start + f64::from(DISPLAY_DURATION) - now) as f32;
                let fade = (remain / FADE_SECS).clamp(0., 1.);
                (fade > 0.).then_some((text.as_str(), *start, alpha * fade))
            });
        let desired_text = bubble.map(|(text, _, _)| text);
        let speech_alpha = bubble.map_or(0., |(_, _, a)| a);
        let same_speech = matches!(
            (speech, bubble),
            (Some(s), Some((text, start, _))) if s.text == text && s.start == start
        );
        let current = speech.filter(|_| same_speech).map(|s| (s.text.as_str(), s.parts.as_slice()));
        if !same_speech
            && let Some(old) = speech
        {
            for &part in &old.parts {
                commands.entity(part).despawn();
            }
            commands.entity(entity).remove::<Speech>();
        }
        let speech_parts = sync_text(
            &mut commands,
            entity,
            current,
            desired_text,
            speech_alpha,
            facing(CHAT_ANCHOR),
            &mut parts,
            &mut glyphs,
            &mut meshes,
            &mut materials,
        );
        if let Some(parts) = speech_parts {
            match bubble {
                Some((text, start, _)) => {
                    commands.entity(entity).insert(Speech {
                        text: text.to_owned(),
                        start,
                        parts,
                    });
                }
                None => {
                    commands.entity(entity).remove::<Speech>();
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn sync_text(
    commands: &mut Commands,
    entity: Entity,
    current: Option<(&str, &[Entity])>,
    desired: Option<&str>,
    alpha: f32,
    facing: Transform,
    parts: &mut Parts,
    glyphs: &mut Glyphs,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> Option<Vec<Entity>> {
    if let Some((text, existing)) = current
        && desired == Some(text)
    {
        for &part in existing {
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
        return None;
    }
    if let Some((_, existing)) = current {
        for &part in existing {
            commands.entity(part).despawn();
        }
    }
    let Some(text) = desired.filter(|_| alpha > 0.) else {
        return current.map(|_| Vec::new());
    };
    let runs = match glyphs.meshes(entity, text) {
        Ok(runs) => runs,
        Err(TextError::NoSuchFont) => return None,
        Err(error) => {
            warn_once!("Cannot lay out world label: {error}");
            return None;
        }
    };
    let mut created = Vec::new();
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
        created.push(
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
    Some(created)
}
