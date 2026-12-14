use bevy::{
    math::Affine2,
    prelude::*,
    render::{Extract, ExtractSchedule, RenderApp},
    text::TextLayoutInfo,
    ui::{CalculatedClip, ComputedStackIndex, ComputedUiTargetCamera},
    ui_render::{
        ExtractedGlyph, ExtractedUiItem, ExtractedUiNode, ExtractedUiNodes, RenderUiSystems,
        UiCameraMap, stack_z_offsets,
    },
};

pub use sc_client::bridge::TextOutline;

pub fn install(app: &mut App) {
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(
            ExtractSchedule,
            extract_outline
                .after(RenderUiSystems::ExtractTextBackgrounds)
                .before(RenderUiSystems::ExtractTextShadows),
        );
    }
}

type OutlinedLabels<'w, 's> = Query<
    'w,
    's,
    (
        &'static ComputedNode,
        &'static ComputedStackIndex,
        &'static UiGlobalTransform,
        &'static ComputedUiTargetCamera,
        &'static InheritedVisibility,
        Option<&'static CalculatedClip>,
        &'static TextLayoutInfo,
        &'static TextColor,
    ),
    With<TextOutline>,
>;

fn extract_outline(
    mut commands: Commands,
    nodes: ResMut<ExtractedUiNodes>,
    labels: Extract<OutlinedLabels>,
    cameras: Extract<UiCameraMap>,
) {
    let nodes = nodes.into_inner();
    let mut cameras = cameras.get_mapper();
    for &entity in &nodes.changed {
        let Ok((node, stack, transform, camera, visible, clip, layout, color)) =
            labels.get(entity.entity())
        else {
            continue;
        };
        if !visible.get() || node.is_empty() || layout.glyphs.is_empty() || color.0.alpha() <= 0. {
            continue;
        }
        let Some(camera) = cameras.map(camera) else {
            continue;
        };
        let transform =
            Affine2::from(transform) * Affine2::from_translation(node.content_box().min);
        let tint = LinearRgba::new(0., 0., 0., color.0.alpha() * 0.85);
        let scale = node.inverse_scale_factor().recip();
        let (_, batch) = nodes
            .uinodes
            .entry(entity)
            .or_insert_with(|| (camera, Default::default()));
        // Reuse the laid-out glyph masks, including those from fallback fonts.
        // Decorations do not affect the label's wrapping or measurements.
        for run in layout
            .glyphs
            .chunk_by(|a, b| a.atlas_info.texture == b.atlas_info.texture)
        {
            let glyphs = run
                .iter()
                .flat_map(|glyph| {
                    TextOutline::OFFSETS.map(|offset| ExtractedGlyph {
                        color: tint,
                        translation: glyph.position + offset * scale,
                        rect: glyph.atlas_info.rect,
                    })
                })
                .collect();
            batch.insert(
                commands.spawn_empty().id(),
                ExtractedUiNode {
                    z_order: stack.0 as f32 + stack_z_offsets::TEXT - 0.001,
                    image: run[0].atlas_info.texture,
                    clip: clip.cloned(),
                    item: ExtractedUiItem::Glyphs { glyphs },
                    transform,
                },
            );
        }
    }
}
