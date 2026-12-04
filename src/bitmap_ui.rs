//! Original UI bitmap font metrics, snapping, glyph geometry and decoded alpha.
use crate::hit_values::Font;
use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use serde::Deserialize;
use std::sync::OnceLock;
#[derive(Deserialize)]
pub struct Face {
    #[serde(default)]
    pub underlined: bool,
    pub size: u8,
    pub font: Font,
    pub alpha_rle: Vec<[u32; 2]>,
}
fn faces() -> Result<&'static [Face], &'static String> {
    static DATA: OnceLock<Result<Vec<Face>, String>> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut faces = Vec::new();
        for (name, source) in [
            ("UI", include_str!("data/ui-fonts24.json")),
            ("sleep", include_str!("data/sleep-fonts24.json")),
            ("vital stats", include_str!("data/vital-stats-fonts24.json")),
            ("debug", include_str!("data/debug-font24.json")),
        ] {
            let decoded: Vec<Face> = serde_json::from_str(source)
                .map_err(|error| format!("Cannot load {name} bitmap fonts: {error}"))?;
            for face in &decoded {
                let size = u64::from(face.font.texture_width) * u64::from(face.font.texture_height);
                if size == 0
                    || size > u64::from(u32::MAX / 4)
                    || face.alpha_rle.iter().any(|&[_, alpha]| alpha > 255)
                    || face
                        .alpha_rle
                        .iter()
                        .map(|&[count, _]| u64::from(count))
                        .sum::<u64>()
                        != size
                {
                    return Err(format!("Invalid bitmap font atlas for {name}"));
                }
            }
            faces.extend(decoded);
        }
        if faces.len() < 2 {
            return Err("Missing fallback bitmap font".into());
        }
        Ok(faces)
    })
    .as_deref()
}

#[cfg(test)]
pub fn face(size: u8) -> &'static Face {
    face_for(size, false).unwrap()
}

pub fn face_for(size: u8, underlined: bool) -> Option<&'static Face> {
    let faces = faces().ok()?;
    faces
        .iter()
        .find(|f| f.size == size && f.underlined == underlined)
        .or(faces.get(1))
}
pub fn measure(font: &Font, text: &str, scale: f32, spacing: Vec2) -> Vec2 {
    let chars: Vec<_> = text.chars().collect();
    let spacing = spacing + Vec2::from_array(font.spacing);
    let line = font.height + spacing.y;
    let mut p = Vec2::new(0., line);
    let mut maximum = p;
    for (i, &c) in chars.iter().enumerate() {
        match c {
            '\n' => {
                p.x = 0.;
                p.y += line;
                maximum.y = maximum.y.max(p.y);
            }
            '\r' | '\u{200b}' => {}
            _ => {
                let c = if c == '\u{a0}' { ' ' } else { c };
                let Some(glyph) = font.glyph(c) else { continue };
                p.x += glyph.width - font.kerning(c, chars.get(i + 1).copied()) + spacing.x;
                maximum.x = maximum.x.max(p.x);
            }
        }
    }
    maximum * (scale * font.scale)
}
#[derive(Clone, Debug)]
pub struct Quad {
    pub position: Vec2,
    pub size: Vec2,
    pub uv: Rect,
}
pub fn quads(
    font: &Font,
    text: &str,
    origin: Vec2,
    scale: f32,
    spacing: Vec2,
    anchor: u8,
) -> Vec<Quad> {
    let spacing = spacing + Vec2::from_array(font.spacing);
    let s = scale * font.scale;
    let full = measure(font, text, scale, spacing - Vec2::from_array(font.spacing));
    let y = if anchor & 2 != 0 {
        -full.y / 2.
    } else if anchor & 8 != 0 {
        -full.y
    } else {
        0.
    };
    let base = origin + Vec2::Y * y + 0.5 * s * spacing;
    let chars: Vec<_> = text.chars().collect();
    let mut start = 0;
    let mut line = 0;
    let mut out = Vec::new();
    for end in 0..=chars.len() {
        if end == chars.len() || chars[end] == '\n' {
            let segment: String = chars[start..end].iter().collect();
            let width = measure(
                font,
                &segment,
                scale,
                spacing - Vec2::from_array(font.spacing),
            )
            .x;
            let x = if anchor & 1 != 0 {
                -width / 2.
            } else if anchor & 4 != 0 {
                -width
            } else {
                0.
            };
            let mut cursor = base + Vec2::new(x, line as f32 * (font.height + spacing.y) * s);
            if anchor & 16 == 0 {
                cursor = Vec2::new(cursor.x.round_ties_even(), cursor.y.round_ties_even());
            }
            for i in start..end {
                let c = chars[i];
                if c == '\r' || c == '\u{200b}' {
                    continue;
                }
                let c = if c == '\u{a0}' { ' ' } else { c };
                let Some(g) = font.glyph(c) else { continue };
                if g.uv1 != g.uv2 {
                    let size = Vec2::new(
                        (s * (g.uv2[0] - g.uv1[0])) * font.texture_width as f32,
                        (s * (g.uv2[1] - g.uv1[1])) * font.texture_height as f32,
                    );
                    out.push(Quad {
                        position: cursor + s * Vec2::from_array(g.offset),
                        size,
                        uv: Rect::from_corners(Vec2::from_array(g.uv1), Vec2::from_array(g.uv2)),
                    });
                }
                cursor.x += s * (g.width - font.kerning(c, chars.get(i + 1).copied()) + spacing.x);
            }
            line += 1;
            start = end + 1;
        }
    }
    out
}
pub fn atlas(face: &Face) -> Image {
    let f = &face.font;
    let mut rgba = Vec::with_capacity((f.texture_width * f.texture_height * 4) as usize);
    // The source atlas is premultiplied white. Bevy UI multiplies alpha itself.
    for &[count, alpha] in &face.alpha_rle {
        for _ in 0..count {
            rgba.extend_from_slice(&[255, 255, 255, alpha as u8]);
        }
    }
    assert_eq!(
        rgba.len(),
        (f.texture_width * f.texture_height * 4) as usize
    );
    let mut image = Image::new(
        Extent3d {
            width: f.texture_width,
            height: f.texture_height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = if face.size == 0 {
        ImageSampler::nearest()
    } else {
        ImageSampler::linear()
    };
    image
}
pub fn wrap_ascii(font: &Font, text: &str, width: f32, scale: f32, spacing: Vec2) -> String {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut remaining = paragraph.trim_end().to_owned();
        if remaining.is_empty() {
            lines.push(String::new());
            continue;
        }
        while !remaining.is_empty() {
            let chars: Vec<_> = remaining.chars().collect();
            let mut used = 0.;
            let mut fit = chars.len();
            for (i, &c) in chars.iter().enumerate() {
                if matches!(c, '\r' | '\u{200b}') {
                    continue;
                }
                let c = if c == '\u{a0}' { ' ' } else { c };
                let kern = chars
                    .get(i + 1)
                    .map_or(0., |next| font.kerning(c, Some(*next)));
                let Some(glyph) = font.glyph(c) else { continue };
                used += (glyph.width - kern + font.spacing[0] + spacing.x) * scale * font.scale;
                if used > width + 0.1 {
                    fit = i;
                    break;
                }
            }
            fit = fit.max(1);
            if fit < chars.len() {
                let mut at = fit as isize - 2;
                while at >= 0
                    && !chars[at as usize].is_whitespace()
                    && !(chars[at as usize].is_ascii_punctuation()
                        && !matches!(
                            chars[at as usize],
                            '$' | '+' | '<' | '=' | '>' | '^' | '`' | '|' | '~'
                        ))
                {
                    at -= 1;
                }
                if at < 0 {
                    at = fit as isize - 1;
                }
                fit = at as usize + 1;
            }
            let line: String = chars[..fit].iter().collect();
            lines.push(if fit == chars.len() {
                line
            } else {
                line.trim_end().to_owned()
            });
            remaining = chars[fit..]
                .iter()
                .collect::<String>()
                .trim_start()
                .to_owned();
        }
    }
    lines.join("\n")
}

/// LabelWidget sums each complete line, with no trailing vertical spacing.
/// Keep that accumulation order; scaling a large total changes Single rounding.
pub fn wrapped_size(font: &Font, text: &str, scale: f32, spacing: Vec2) -> Vec2 {
    let lines: Vec<_> = text.split('\n').collect();
    let mut size = Vec2::ZERO;
    for (i, line) in lines.iter().enumerate() {
        size.x = size.x.max(measure(font, line, scale, spacing).x);
        size.y += if i + 1 < lines.len() {
            (font.height + font.spacing[1] + spacing.y) * scale * font.scale
        } else {
            font.height * scale * font.scale
        };
    }
    size
}
#[derive(Component, Clone, Debug, PartialEq)]
#[require(Node, TextColor)]
pub struct BitmapText {
    pub wrap_width: Option<f32>,
    pub underlined: bool,
    pub value: String,
    pub font: u8,
    pub anchor: Vec2,
    pub spacing: Vec2,
    pub scale: f32,
    pub autosize: bool,
}
impl BitmapText {
    pub fn new(text: impl Into<String>, font: u8) -> Self {
        Self {
            wrap_width: None,
            underlined: false,
            value: text.into(),
            font,
            anchor: Vec2::ZERO,
            spacing: Vec2::ZERO,
            scale: 1.,
            autosize: true,
        }
    }
    pub fn centered(text: impl Into<String>, font: u8) -> Self {
        Self {
            anchor: Vec2::splat(0.5),
            autosize: false,
            ..Self::new(text, font)
        }
    }
}
#[derive(Resource, Default)]
pub struct Atlases(std::collections::BTreeMap<(u8, bool), Handle<Image>>);
pub fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut exit: MessageWriter<AppExit>,
) {
    let faces = match faces() {
        Ok(faces) => faces,
        Err(error) => {
            commands.init_resource::<Atlases>();
            crate::capture_output::fail(&mut exit, error);
            return;
        }
    };
    commands.insert_resource(Atlases(
        faces
            .iter()
            .map(|f| ((f.size, f.underlined), images.add(atlas(f))))
            .collect(),
    ));
}
#[derive(Component)]
pub struct GlyphNode;
type Labels<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static BitmapText,
        &'static TextColor,
        Option<&'static TextShadow>,
        &'static mut Node,
        Option<&'static Children>,
    ),
    (
        Or<(Changed<BitmapText>, Changed<TextColor>, Changed<TextShadow>)>,
        Without<GlyphNode>,
    ),
>;
type UnicodeLabels<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Text,
        &'static mut TextColor,
        &'static mut TextFont,
        &'static mut TextLayout,
        &'static mut Node,
    ),
    With<GlyphNode>,
>;
pub fn update(
    mut commands: Commands,
    atlases: Res<Atlases>,
    assets: Res<AssetServer>,
    locale: Res<crate::i18n::I18n>,
    mut labels: Labels,
    glyphs: Query<(), With<GlyphNode>>,
    mut unicode: UnicodeLabels,
) {
    'labels: for (entity, label, color, shadow, mut node, children) in &mut labels {
        let Some(face) = face_for(label.font, label.underlined) else {
            continue;
        };
        let f = &face.font;
        if crate::i18n::needs_unicode(&label.value) {
            if label.autosize {
                node.width = label.wrap_width.map_or(Val::Auto, Val::Px);
                node.height = Val::Auto;
            }
            let height = f.height * label.scale * f.scale;
            let justify = if label.anchor.x == 0.5 {
                Justify::Center
            } else if label.anchor.x == 1. {
                Justify::Right
            } else {
                Justify::Left
            };
            let child = if label.autosize {
                Node {
                    max_width: label.wrap_width.map_or(Val::Auto, Val::Px),
                    ..default()
                }
            } else {
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.),
                    top: if let Val::Px(h) = node.height {
                        Val::Px((h - height) * label.anchor.y)
                    } else {
                        Val::Px(0.)
                    },
                    ..default()
                }
            };
            let font = TextFont {
                font: assets
                    .load::<bevy::text::Font>(locale.unicode_font().to_owned())
                    .into(),
                font_size: FontSize::Px(label.font as f32 * label.scale),
                ..default()
            };
            // Preserve Unicode text entities during fades. Recreating them each
            // frame prevents Bevy's text layout from reaching the renderer.
            if let Some(children) = children {
                for c in children.iter() {
                    if let Ok((mut text, mut tint, mut old_font, mut layout, mut old_node)) =
                        unicode.get_mut(c)
                    {
                        if text.0 != label.value {
                            text.0.clone_from(&label.value);
                        }
                        if label.underlined {
                            commands.entity(c).insert(bevy::text::Underline);
                        } else {
                            commands.entity(c).remove::<bevy::text::Underline>();
                        }
                        tint.set_if_neq(*color);
                        old_font.set_if_neq(font);
                        *layout = TextLayout::justify(justify);
                        *old_node = child;
                        if let Some(shadow) = shadow {
                            commands.entity(c).insert(*shadow);
                        }
                        continue 'labels;
                    }
                }
            }
            if let Some(children) = children {
                for c in children.iter() {
                    if glyphs.contains(c) {
                        commands.entity(c).despawn();
                    }
                }
            }
            let mut child_entity = commands.spawn((
                GlyphNode,
                Pickable::IGNORE,
                Text::new(&label.value),
                font,
                TextLayout::justify(justify),
                *color,
                child,
            ));
            if label.underlined {
                child_entity.insert(bevy::text::Underline);
            }
            let child_id = child_entity.id();
            if let Some(shadow) = shadow {
                commands.entity(child_id).insert(*shadow);
            }
            commands.entity(entity).add_child(child_id);
            continue;
        }
        if let Some(children) = children {
            for child in children.iter() {
                if glyphs.contains(child) {
                    commands.entity(child).despawn();
                }
            }
        }
        let raw = crate::i18n::without_isolation(&label.value);
        let value = label.wrap_width.map_or_else(
            || raw.clone(),
            |width| wrap_ascii(f, &raw, width, label.scale, label.spacing),
        );
        let measured = if label.wrap_width.is_some() {
            wrapped_size(f, &value, label.scale, label.spacing)
        } else {
            measure(f, &value, label.scale, label.spacing)
        };
        if label.autosize {
            node.width = Val::Px(label.wrap_width.unwrap_or(measured.x));
            node.height = Val::Px(measured.y);
        }
        let size = Vec2::new(
            if let Val::Px(v) = node.width {
                v
            } else {
                measured.x
            },
            if let Val::Px(v) = node.height {
                v
            } else {
                measured.y
            },
        );
        let origin = label.anchor * size;
        let mut anchor = 0;
        if label.anchor.x == 0.5 {
            anchor |= 1;
        } else if label.anchor.x == 1. {
            anchor |= 4;
        }
        if label.anchor.y == 0.5 {
            anchor |= 2;
        } else if label.anchor.y == 1. {
            anchor |= 8;
        }
        let Some(atlas) = atlases.0.get(&(face.size, face.underlined)) else {
            continue;
        };
        commands.entity(entity).with_children(|p| {
            let quads = quads(f, &value, origin, label.scale, label.spacing, anchor);
            for (offset, tint) in shadow
                .map(|s| {
                    (
                        s.offset,
                        s.color.with_alpha(s.color.alpha() * color.0.alpha()),
                    )
                })
                .into_iter()
                .chain(std::iter::once((Vec2::ZERO, color.0)))
            {
                for q in &quads {
                    let extent = Vec2::new(f.texture_width as f32, f.texture_height as f32);
                    let mut rect = Rect::from_corners(q.uv.min * extent, q.uv.max * extent);
                    if face.size == 0 {
                        // DebugFont regions are exact texels. Float UV roundoff
                        // (e.g. T's width 7.999996) otherwise truncates Bevy's
                        // natural image size and letterboxes/shrinks the glyph.
                        rect.min = rect.min.round();
                        rect.max = rect.max.round();
                    }
                    p.spawn((
                        GlyphNode,
                        Pickable::IGNORE,
                        ImageNode {
                            image: atlas.clone(),
                            rect: Some(rect),
                            color: tint,
                            ..default()
                        },
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(q.position.x + offset.x * label.scale),
                            top: Val::Px(q.position.y + offset.y * label.scale),
                            width: Val::Px(q.size.x),
                            height: Val::Px(q.size.y),
                            ..default()
                        },
                    ));
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_text_entity_survives_fades_and_language_updates() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<bevy::text::Font>()
            .insert_resource(Atlases(Default::default()))
            .insert_resource(crate::i18n::I18n::new(Some("zh-CN"), None).unwrap())
            .add_systems(Update, update);
        let label = app.world_mut().spawn(BitmapText::new("睡眠", 18)).id();
        app.update();
        let child = app.world().get::<Children>(label).unwrap()[0];
        for frame in 0..30 {
            app.world_mut().get_mut::<TextColor>(label).unwrap().0 =
                Color::srgba(1., 1., 1., frame as f32 / 30.);
            app.update();
            assert_eq!(app.world().get::<Children>(label).unwrap()[0], child);
        }
        app.world_mut().get_mut::<BitmapText>(label).unwrap().value = "醒来".into();
        app.update();
        assert_eq!(app.world().get::<Children>(label).unwrap()[0], child);
        assert_eq!(app.world().get::<Text>(child).unwrap().0, "醒来");
    }
}
