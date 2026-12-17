use bevy::{
    ecs::system::SystemParam,
    prelude::*,
    ui_widgets::{Button, SliderValue},
};
use sc_client::Session;
use sc_i18n::i18n::Localized;
use sc_ui_hud::ui::{
    self,
    frontend::{self, ButtonStyle},
};

pub const HEIGHT: f32 = 60.;
pub const GAP: f32 = 6.;
pub const BUTTON_WIDTH: f32 = 310.;
pub const LABEL_SIZE: f32 = 18.;
pub const VALUE_SIZE: f32 = 24.;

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

pub fn value() -> impl Bundle {
    frontend::button_text("", VALUE_SIZE)
}

#[derive(SystemParam)]
pub struct SliderFeedback<'w, 's> {
    pub game: Res<'w, Session>,
    assets: Res<'w, AssetServer>,
    commands: Commands<'w, 's>,
}

impl SliderFeedback<'_, '_> {
    pub fn set(&mut self, source: Entity, displayed: f32, value: f32) -> bool {
        if displayed == value {
            return false;
        }
        self.commands.entity(source).insert(SliderValue(value));
        if self.game.sound {
            frontend::click(&mut self.commands, &self.assets);
        }
        true
    }
}

pub fn slider<'a>(
    p: &'a mut ChildSpawnerCommands,
    controls: impl Bundle,
    track: impl Bundle,
    thumb: impl Bundle,
) -> EntityCommands<'a> {
    let mut slider = p.spawn((
        Node {
            flex_grow: 1.,
            flex_basis: Val::Px(0.),
            min_width: Val::Px(40.),
            height: Val::Px(HEIGHT),
            align_items: AlignItems::Center,
            ..default()
        },
        controls,
        bevy::input_focus::tab_navigation::TabIndex(0),
    ));
    slider.with_children(|p| {
        p.spawn((track, Pickable::IGNORE));
        p.spawn((
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(frontend::SLIDER_THUMB_SIZE.x),
                left: Val::Px(0.),
                top: Val::Px(0.),
                bottom: Val::Px(0.),
                align_items: AlignItems::Center,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_child((bevy::ui_widgets::SliderThumb, thumb));
    });
    slider
}
