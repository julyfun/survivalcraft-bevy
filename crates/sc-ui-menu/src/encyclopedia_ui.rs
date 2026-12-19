//! Shared compact UI widgets for Recipaedia and Bestiary screens.
use bevy::{
    ecs::hierarchy::ChildSpawnerCommands,
    input_focus::tab_navigation::TabIndex,
    prelude::*,
    text::TextLayoutInfo,
    ui_widgets::{Button, ScrollArea},
};
use sc_i18n::i18n::{I18n, Localized};
use sc_ui_hud::{
    inventory_ui::ItemIcon,
    ui::frontend::{self, ButtonStyle},
};

pub const SELECTION_COLOR: Color = Color::srgba(10. / 255., 70. / 255., 0., 90. / 255.);
pub const AREA_BG: Color = Color::srgba(0., 0., 0., 192. / 255.);
pub const AREA_BORDER: Color = Color::srgb_u8(100, 104, 100);
pub const BESTIARY_BG: Color = Color::srgba(0., 0., 0., 64. / 255.);
pub const BESTIARY_BORDER: Color = Color::srgba(128. / 255., 128. / 255., 128. / 255., 128. / 255.);
pub const MUTED_TEXT: Color = Color::srgb_u8(128, 128, 128);

/// Scrollable list container with explicit colors (avoids duplicate Bevy components).
pub fn list_panel(bg: Color, border: Color, padding: UiRect) -> impl Bundle {
    (
        Node {
            width: Val::Percent(100.),
            flex_grow: 1.,
            flex_basis: Val::Px(0.),
            flex_direction: FlexDirection::Column,
            overflow: Overflow::scroll_y(),
            border: UiRect::all(Val::Px(2.)),
            padding,
            ..default()
        },
        BackgroundColor(bg),
        BorderColor::all(border),
        ScrollArea,
    )
}

/// 70x60 bevelled arrow button with 32x32 atlas icon (matches original XML).
pub fn arrow_button(
    parent: &mut ChildSpawnerCommands,
    assets: &AssetServer,
    rect: Rect,
    marker: impl Bundle,
    enabled: bool,
) -> Entity {
    let mut e = parent.spawn((
        Button,
        TabIndex(0),
        frontend::button(70., 60., ButtonStyle::Neutral),
        marker,
    ));
    if !enabled {
        e.insert(bevy::ui::InteractionDisabled);
    }
    e.with_children(|p| {
        p.spawn(frontend::arrow_sized(assets, rect, 32.));
    });
    e.id()
}

/// Spawns a fresh ItemIcon node (rebuilding avoids stale Added<ItemIcon> icons).
pub fn spawn_item_icon(parent: &mut ChildSpawnerCommands, value: u32, size: f32) {
    parent.spawn((
        ItemIcon(value),
        ImageNode::default(),
        Node {
            width: Val::Px(size),
            height: Val::Px(size),
            flex_shrink: 0.,
            ..default()
        },
        Pickable::IGNORE,
    ));
}

/// Property value rendered in the two-column table (static string or localized key).
pub enum PropValue {
    Text(String),
    Key(&'static str),
}

/// Two-column property table matching PropertyNames1/Values1 + gap + PropertyNames2/Values2.
pub fn spawn_properties(
    parent: &mut ChildSpawnerCommands,
    locale: &I18n,
    col1: &[(&'static str, PropValue)],
    col2: &[(&'static str, PropValue)],
    column_gap: f32,
) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Start,
            column_gap: Val::Px(column_gap),
            flex_shrink: 0.,
            ..default()
        })
        .with_children(|p| {
            for col in [col1, col2] {
                if col.is_empty() {
                    continue;
                }
                p.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(10.),
                    ..default()
                })
                .with_children(|p| {
                    p.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(3.),
                        ..default()
                    })
                    .with_children(|p| {
                        for &(key, _) in col {
                            p.spawn((
                                sc_ui_hud::ui::label(&locale.text(key), 18.),
                                Localized(key),
                                TextColor(MUTED_TEXT),
                            ));
                        }
                    });
                    p.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(3.),
                        ..default()
                    })
                    .with_children(|p| {
                        for (_, val) in col {
                            match val {
                                PropValue::Text(s) => {
                                    p.spawn((sc_ui_hud::ui::label(s, 18.), TextColor(Color::WHITE)));
                                }
                                PropValue::Key(k) => {
                                    p.spawn((
                                        sc_ui_hud::ui::label(&locale.text(k), 18.),
                                        Localized(k),
                                        TextColor(Color::WHITE),
                                    ));
                                }
                            }
                        }
                    });
                });
            }
        });
}

/// Format float compactly (no trailing `.0`).
pub fn fmt_num(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => {
            if let Some(f) = n.as_f64() {
                if (f.fract()).abs() < 1e-6 {
                    format!("{}", f.round() as i64)
                } else {
                    format!("{f}")
                }
            } else {
                n.to_string()
            }
        }
        _ => String::new(),
    }
}

pub fn fmt_f32(f: f32) -> String {
    if f.is_infinite() {
        "Infinity".to_owned()
    } else if f.fract().abs() < 1e-4 {
        format!("{}", f.round() as i64)
    } else {
        format!("{f:.2}").trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

/// Read-only 72x72 recipe slot (BevelSize=-2, transparent fill, 64x64 icon, bottom-right count).
pub fn spawn_recipe_slot(
    parent: &mut ChildSpawnerCommands,
    value: Option<u32>,
    count: u32,
) {
    parent
        .spawn((
            Node {
                width: Val::Px(72.),
                height: Val::Px(72.),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(2.)),
                position_type: PositionType::Relative,
                ..default()
            },
            BackgroundColor(Color::NONE),
            BorderColor {
                top: Color::srgba(0., 0., 0., 0.55),
                left: Color::srgba(0., 0., 0., 0.45),
                right: Color::srgba(1., 1., 1., 0.25),
                bottom: Color::srgba(1., 1., 1., 0.35),
            },
        ))
        .with_children(|p| {
            if let Some(v) = value {
                spawn_item_icon(p, v, 64.);
                if count > 1 {
                    p.spawn((
                        sc_ui_hud::ui::label(&count.to_string(), 18.),
                        TextColor(Color::WHITE),
                        frontend::shadow(),
                        Node {
                            position_type: PositionType::Absolute,
                            right: Val::Px(6.),
                            bottom: Val::Px(2.),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                }
            }
        });
}

/// Simple right-pointing recipe arrow bar matching ArrowLineWidget.
pub fn spawn_recipe_arrow(parent: &mut ChildSpawnerCommands, width: f32) {
    parent
        .spawn(Node {
            width: Val::Px(width),
            height: Val::Px(24.),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            flex_shrink: 0.,
            ..default()
        })
        .with_children(|p| {
            p.spawn((
                Node {
                    width: Val::Px((width - 10.).max(8.)),
                    height: Val::Px(8.),
                    ..default()
                },
                BackgroundColor(Color::srgba(0., 0., 0., 96. / 255.)),
            ));
            p.spawn((
                sc_ui_hud::ui::label("▶", 22.),
                TextColor(Color::srgba(0., 0., 0., 96. / 255.)),
            ));
        });
}

/// Clamps a wrapped text node to at most `max_lines` rendered lines with `…` using actual layout output.
#[derive(Component)]
pub struct LinePreview {
    source: String,
    max_lines: u32,
    last_width: f32,
    lo: usize,
    hi: usize,
    settled: bool,
    current_chars: usize,
}

impl LinePreview {
    pub fn new(raw: &str, max_lines: u32) -> (Self, String) {
        let normalized = raw.replace(['\r', '\n'], " ");
        let total = normalized.chars().count();
        let preview = Self {
            source: normalized.clone(),
            max_lines,
            last_width: -1.,
            lo: 0,
            hi: total,
            settled: false,
            current_chars: total,
        };
        (preview, normalized)
    }

    pub fn reset(&mut self, raw: &str, text: &mut Mut<'_, Text>) {
        let normalized = raw.replace(['\r', '\n'], " ");
        let total = normalized.chars().count();
        self.source = normalized.clone();
        self.last_width = -1.;
        self.lo = 0;
        self.hi = total;
        self.settled = false;
        self.current_chars = total;
        sc_i18n::native_fonts::set_text(text, &normalized);
    }
}

fn line_count(info: &TextLayoutInfo) -> u32 {
    info.glyphs
        .iter()
        .map(|g| g.line_index + 1)
        .max()
        .unwrap_or(0)
}

fn truncated(source: &str, chars: usize) -> String {
    let total = source.chars().count();
    if chars >= total {
        return source.to_owned();
    }
    let mut out: String = source.chars().take(chars).collect();
    let trimmed = out.trim_end();
    out.truncate(trimmed.len());
    out.push('…');
    out
}

pub fn update_line_previews(
    mut q: Query<(&mut LinePreview, &mut Text, &TextLayoutInfo, &ComputedNode)>,
) {
    for (mut p, mut text, info, node) in &mut q {
        let width = node.size().x;
        if width <= 1. {
            continue;
        }
        if (width - p.last_width).abs() > 0.5 {
            p.last_width = width;
            p.lo = 0;
            p.hi = p.source.chars().count();
            p.settled = false;
            p.current_chars = p.hi;
            let full = p.source.clone();
            sc_i18n::native_fonts::set_text(&mut text, &full);
            continue;
        }
        if p.settled {
            continue;
        }
        let lines = line_count(info);
        if lines == 0 && !p.source.is_empty() {
            continue;
        }
        let total = p.source.chars().count();
        if lines <= p.max_lines && p.current_chars == total {
            p.settled = true;
            continue;
        }
        if lines > p.max_lines {
            p.hi = p.current_chars.saturating_sub(1);
        } else {
            p.lo = p.current_chars;
        }
        if p.lo >= p.hi {
            p.settled = true;
            let final_text = truncated(&p.source, p.lo);
            sc_i18n::native_fonts::set_text(&mut text, &final_text);
        } else {
            let mid = (p.lo + p.hi).div_ceil(2);
            p.current_chars = mid;
            let candidate = truncated(&p.source, mid);
            sc_i18n::native_fonts::set_text(&mut text, &candidate);
        }
    }
}
