//! ValueBarWidget presentation: source atlas squares and per-square blending.
use bevy::prelude::*;

#[derive(Component)]
pub struct Bar {
    pub value: f32,
    pub vertical: bool,
}
#[derive(Component)]
pub struct Square(usize);

pub fn spawn(p: &mut ChildSpawnerCommands, marker: impl Bundle, vertical: bool) {
    p.spawn((
        marker,
        Bar {
            value: 0.,
            vertical,
        },
        Pickable::IGNORE,
        Node {
            position_type: if vertical {
                PositionType::Absolute
            } else {
                PositionType::Relative
            },
            left: if vertical { Val::Px(4.) } else { Val::Auto },
            bottom: if vertical { Val::Px(4.) } else { Val::Auto },
            width: Val::Px(if vertical { 12. } else { 100. }),
            height: Val::Px(if vertical { 36. } else { 12. }),
            flex_shrink: 0.,
            ..default()
        },
    ))
    .with_children(|p| {
        for i in 0..if vertical { 3 } else { 5 } {
            p.spawn((
                Square(i),
                Pickable::IGNORE,
                ImageNode {
                    rect: Some(Rect::new(567., 111., 583., 127.)),
                    ..default()
                },
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(if vertical { 0. } else { i as f32 * 22. }),
                    top: Val::Px(if vertical { (2 - i) as f32 * 12. } else { 0. }),
                    width: Val::Px(12.),
                    height: Val::Px(12.),
                    ..default()
                },
            ));
        }
    });
}
pub fn color(value: f32, i: usize, vertical: bool) -> Color {
    let count = if vertical { 3. } else { 5. };
    let step = 1. / count;
    let blend = ((value.clamp(0., 1.) - i as f32 * step) / step).clamp(0., 1.);
    let (off, on) = if vertical {
        ([24., 24., 24., 64.], [32., 128., 0., 255.])
    } else {
        ([48., 48., 48., 255.], [16., 140., 0., 255.])
    };
    let rgba: [u8; 4] = std::array::from_fn(|k| (off[k] + (on[k] - off[k]) * blend) as u8);
    Color::srgba_u8(rgba[0], rgba[1], rgba[2], rgba[3])
}
pub fn update(
    assets: Res<AssetServer>,
    bars: Query<&Bar>,
    mut squares: Query<(&Square, &ChildOf, &mut ImageNode)>,
) {
    let atlas = assets.load("imported/Atlases/AtlasTexture.png");
    for (square, parent, mut image) in &mut squares {
        if let Ok(bar) = bars.get(parent.parent()) {
            if image.image != atlas {
                image.image = atlas.clone();
            }
            let tint = color(bar.value, square.0, bar.vertical);
            if image.color != tint {
                image.color = tint;
            }
        }
    }
}
