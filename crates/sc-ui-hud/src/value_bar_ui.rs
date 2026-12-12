//! Value bar presentation: atlas squares and per-square blending.
use bevy::prelude::*;

#[derive(Component)]
pub struct Bar {
    pub value: f32,
    pub vertical: bool,
}
#[derive(Component)]
pub struct Square(usize);
#[derive(Component)]
pub struct BusyBar;

pub fn spawn(p: &mut ChildSpawnerCommands, marker: impl Bundle, vertical: bool) {
    let mut bar = p.spawn((
        marker,
        Bar {
            value: 0.,
            vertical,
        },
        Pickable::IGNORE,
        Node {
            display: if vertical {
                Display::None
            } else {
                Display::Flex
            },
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
    ));
    if !vertical {
        bar.with_children(|p| {
            for i in 0..5 {
                p.spawn(square(i, false));
            }
        });
    }
}

fn square(i: usize, vertical: bool) -> (Square, Pickable, ImageNode, Node) {
    (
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
    )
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
const BUSY_STEP_SECONDS: f32 = 1. / 6.;

pub fn busy_color(elapsed: f32, i: usize) -> Color {
    let lit = (elapsed.max(0.) / BUSY_STEP_SECONDS) as usize % 5;
    if i == lit {
        Color::WHITE
    } else {
        Color::srgba_u8(64, 64, 64, 64)
    }
}
pub fn update(
    mut commands: Commands,
    assets: Res<AssetServer>,
    time: Res<Time<Real>>,
    bars: Query<&Bar>,
    busy: Query<(), With<BusyBar>>,
    changed: Query<(Entity, &Bar, &Node, Option<&Children>), Changed<Node>>,
    mut squares: Query<(&Square, &ChildOf, &mut ImageNode)>,
) {
    let atlas = assets.load("imported/Atlases/AtlasTexture.png");
    for (entity, bar, node, children) in &changed {
        if !bar.vertical {
            continue;
        }
        if node.display == Display::None {
            if children.is_some() {
                commands.entity(entity).despawn_children();
            }
        } else if children.is_none() {
            commands.entity(entity).with_children(|p| {
                for i in 0..3 {
                    let (square, pickable, mut image, node) = square(i, true);
                    image.image = atlas.clone();
                    image.color = color(bar.value, i, true);
                    p.spawn((square, pickable, image, node));
                }
            });
        }
    }
    for (square, parent, mut image) in &mut squares {
        if let Ok(bar) = bars.get(parent.parent()) {
            if image.image != atlas {
                image.image = atlas.clone();
            }
            let tint = if busy.contains(parent.parent()) {
                busy_color(time.elapsed_secs(), square.0)
            } else {
                color(bar.value, square.0, bar.vertical)
            };
            if image.color != tint {
                image.color = tint;
            }
        }
    }
}
