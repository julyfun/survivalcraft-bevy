use bevy::{
    ecs::system::SystemParam,
    picking::{
        events::{PointerDrag, PointerDragEnd},
        hover::PointerCaptureMap,
    },
    prelude::*,
    ui::{ComputedUiRenderTargetInfo, InteractionDisabled},
    ui_widgets::{
        Button, Slider, SliderDragState, SliderRange, SliderStep, SliderThumb, SliderValue,
        ValueChange,
    },
};
use sc_client::Session;
use sc_i18n::i18n::{I18n, Localized};
use sc_ui_hud::ui::{
    self,
    frontend::{self, ButtonStyle},
};
use sc_world::horizon::{HorizonSettings, VertexQuality};

pub const HEIGHT: f32 = 60.;
pub const GAP: f32 = 6.;
pub const BUTTON_WIDTH: f32 = 310.;
pub const LABEL_SIZE: f32 = 18.;
pub const VALUE_SIZE: f32 = 24.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HorizonField {
    Distance,
    Quality,
}

impl HorizonField {
    pub fn title(self) -> &'static str {
        match self {
            Self::Distance => "ui-select-horizon-distance",
            Self::Quality => "ui-select-horizon-quality",
        }
    }

    pub fn choices<D: Copy>(
        self,
        locale: &I18n,
        current: HorizonSettings<D>,
        distances: [D; 4],
        meters: impl Fn(D) -> i32,
    ) -> [(String, HorizonSettings<D>); 4] {
        use VertexQuality::*;
        match self {
            Self::Distance => distances.map(|distance| {
                (
                    distance_label(locale, meters(distance)),
                    HorizonSettings {
                        distance,
                        ..current
                    },
                )
            }),
            Self::Quality => [Low, Medium, High, Ultra].map(|quality| {
                (
                    locale.text(quality_key(quality)),
                    HorizonSettings { quality, ..current },
                )
            }),
        }
    }
}

pub fn distance_label(locale: &I18n, meters: i32) -> String {
    let mut args = fluent_bundle::FluentArgs::new();
    args.set("meters", meters);
    locale.format("ui-setting-distance-value", Some(&args))
}

pub fn quality_key(quality: VertexQuality) -> &'static str {
    match quality {
        VertexQuality::Low => "ui-horizon-low",
        VertexQuality::Medium => "ui-horizon-medium",
        VertexQuality::High => "ui-horizon-high",
        VertexQuality::Ultra => "ui-horizon-ultra",
    }
}

pub fn selection_dialog(
    commands: &mut Commands,
    title: &'static str,
    items: impl FnOnce(&mut ChildSpawnerCommands),
) -> frontend::ModalDialog {
    frontend::modal_list_dialog(
        commands,
        (Text::new(""), Localized(title)),
        620.,
        420.,
        items,
    )
}

pub fn description(p: &mut ChildSpawnerCommands, locale: &I18n, value: String) {
    p.spawn((
        ui::label(&ui::widen_word_spaces(value, locale), LABEL_SIZE),
        TextColor(Color::srgb_u8(144, 144, 144)),
        TextLayout::justify(Justify::Center),
    ));
}

pub fn selection_row<'a>(
    p: &'a mut ChildSpawnerCommands,
    locale: &I18n,
    name: &str,
    details: String,
    action: impl Component,
    disabled: bool,
) -> EntityCommands<'a> {
    let node = Node {
        width: Val::Percent(100.),
        padding: UiRect::axes(px(14.), px(12.)),
        flex_shrink: 0.,
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        row_gap: px(4.),
        ..default()
    };
    let mut button = p.spawn((Button, action, node, BackgroundColor(Color::NONE)));
    button.with_child((
        ui::label(name, 30.),
        TextColor(if disabled {
            frontend::DISABLED_TEXT
        } else {
            Color::WHITE
        }),
        TextLayout::justify(Justify::Center),
    ));
    if disabled {
        button.insert(InteractionDisabled);
    }
    if !details.is_empty() {
        button.with_children(|p| description(p, locale, details));
    }
    button
}

pub fn row(
    parent: &mut ChildSpawnerCommands,
    name: &'static str,
    color: Color,
    controls: impl FnOnce(&mut ChildSpawnerCommands),
) -> Entity {
    let mut label = Entity::PLACEHOLDER;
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
            label = p
                .spawn((
                    ui::label("", LABEL_SIZE),
                    Localized(name),
                    TextColor(color),
                    TextLayout::justify(Justify::Right),
                ))
                .id();
            p.spawn(Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(12.),
                ..default()
            })
            .with_children(controls);
        });
    label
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
        let changed = self.set_silently(source, displayed, value);
        if changed && self.game.sound {
            frontend::click(&mut self.commands, &self.assets);
        }
        changed
    }

    pub fn set_silently(&mut self, source: Entity, displayed: f32, value: f32) -> bool {
        if displayed == value {
            return false;
        }
        self.commands.entity(source).insert(SliderValue(value));
        true
    }
}

pub const TRACK_COLOR: Color = Color::srgb_u8(24, 112, 0);

pub fn slider<'a>(
    p: &'a mut ChildSpawnerCommands,
    controls: impl Bundle,
    track: impl Bundle,
    enabled: bool,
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
        Slider::default(),
        Pickable::IGNORE,
        bevy::input_focus::tab_navigation::TabIndex(0),
    ));
    slider.with_children(|p| {
        p.spawn((
            Node {
                width: percent(100.),
                height: px(6.),
                ..default()
            },
            track,
            Pickable::IGNORE,
        ));
        let mut thumb = p.spawn((SliderThumb, frontend::slider_thumb()));
        if enabled {
            thumb
                .insert(Pickable::default())
                .observe(drag_thumb)
                .observe(finish_drag);
        }
    });
    if !enabled {
        slider.insert(InteractionDisabled);
    }
    slider
}

pub(super) fn position_thumbs(
    sliders: Query<(&SliderRange, &SliderValue), Changed<SliderValue>>,
    mut thumbs: Query<(&ChildOf, &mut Node, &mut UiTransform), With<SliderThumb>>,
) {
    for (parent, mut node, mut transform) in &mut thumbs {
        if let Ok((range, value)) = sliders.get(parent.parent()) {
            // Left is relative to the track, translation to the thumb itself.
            let x = 100. * range.thumb_position(value.0);
            node.left = percent(x);
            transform.translation.x = percent(-x);
        }
    }
}

// Use the thumb's travel area for absolute positioning. Bevy handles drag start,
// pointer capture and keyboard input on the parent slider.
fn drag_thumb(
    mut event: On<PointerDrag>,
    mut commands: Commands,
    scale: Res<UiScale>,
    thumbs: Query<(&ChildOf, &ComputedNode)>,
    sliders: Query<(
        &ComputedNode,
        &UiGlobalTransform,
        &ComputedUiRenderTargetInfo,
        &SliderRange,
        &SliderStep,
    )>,
) {
    event.propagate(false);
    let Ok((parent, thumb)) = thumbs.get(event.entity) else {
        return;
    };
    let source = parent.parent();
    let Ok((node, transform, target, range, step)) = sliders.get(source) else {
        return;
    };
    let point = event.pointer.position * target.scale_factor() / scale.0;
    let Some(local) = node.normalize_point(*transform, point) else {
        return;
    };
    let travel = node.size().x - thumb.size().x;
    if travel <= 0. {
        return;
    }
    let fraction = 0.5 + local.x * node.size().x / travel;
    let value = range.start() + (fraction * range.span() / step.0).round() * step.0;
    commands.trigger(ValueChange {
        source,
        value: range.clamp(value),
        is_final: false,
    });
}

fn finish_drag(
    mut event: On<PointerDragEnd>,
    mut commands: Commands,
    thumbs: Query<&ChildOf>,
    mut sliders: Query<(&SliderValue, &mut SliderDragState)>,
    mut captures: ResMut<PointerCaptureMap>,
) {
    event.propagate(false);
    if let Ok(parent) = thumbs.get(event.entity)
        && let Ok((value, mut drag)) = sliders.get_mut(parent.parent())
        && drag.dragging
    {
        drag.dragging = false;
        captures.release(event.pointer.id);
        commands.trigger(ValueChange {
            source: parent.parent(),
            value: value.0,
            is_final: true,
        });
    }
}
