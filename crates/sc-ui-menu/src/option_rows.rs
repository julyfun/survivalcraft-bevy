use bevy::{prelude::*, ui_widgets::Button};
use sc_i18n::i18n::Localized;
use sc_ui_hud::ui::{
    self,
    frontend::{self, ButtonStyle},
};

pub const HEIGHT: f32 = 60.;
pub const GAP: f32 = 6.;
pub const BUTTON_WIDTH: f32 = 310.;
pub const LABEL_SIZE: f32 = 18.;
pub const VALUE_SIZE: f32 = 33.;
pub const LONG_VALUE_SIZE: f32 = 28.;

pub fn row(
    parent: &mut ChildSpawnerCommands,
    name: &'static str,
    color: Color,
    controls: impl FnOnce(&mut ChildSpawnerCommands),
) {
    parent
        .spawn(Node {
            display: Display::Grid,
            grid_template_columns: vec![RepeatedGridTrack::flex(2, 1.)],
            width: Val::Percent(100.),
            max_width: Val::Px(960.),
            min_height: Val::Px(HEIGHT),
            align_self: AlignSelf::Center,
            align_items: AlignItems::Center,
            column_gap: Val::Px(40.),
            flex_shrink: 0.,
            ..default()
        })
        .with_children(|p| {
            p.spawn((
                ui::label("", LABEL_SIZE),
                Localized(name),
                TextColor(color),
                TextLayout::justify(Justify::Right),
            ));
            p.spawn(Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(12.),
                ..default()
            })
            .with_children(controls);
        });
}

pub fn button() -> impl Bundle {
    (
        Button,
        frontend::button(BUTTON_WIDTH, HEIGHT, ButtonStyle::Neutral),
    )
}

pub fn value(size: f32) -> impl Bundle {
    (ui::label("", size), TextLayout::no_wrap())
}
