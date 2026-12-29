//! Desktop HUD adapter. Slots and vital values are read from the server replica.
use crate::time_controls::MoreMenu;
use bevy::{
    prelude::*,
    ui_widgets::{Activate, Button},
};
use sc_client::{Page, Session, client::Client};
use sc_world::world_rules::Mode;

#[derive(Component)]
pub struct InventoryButton;
#[derive(Component)]
pub struct SelfViewButton;
#[derive(Component)]
pub struct ActionButton;
#[derive(Component)]
pub enum ControlLabel {
    Fixed(&'static str, &'static str),
    Action,
}

#[derive(Clone, Copy)]
enum Action {
    Edit,
    Crouch,
    Mount { mounted: bool },
}

fn action(editable: bool, client: Option<&Client>) -> Action {
    if editable {
        return Action::Edit;
    }
    match client {
        Some(c) if c.riding.is_some() || c.can_mount => Action::Mount {
            mounted: c.riding.is_some(),
        },
        _ => Action::Crouch,
    }
}

impl ControlLabel {
    fn key(&self, touch: bool, mode: Action) -> &'static str {
        let (mouse_key, touch_key) = match *self {
            Self::Fixed(mouse, touch) => (mouse, touch),
            Self::Action => match mode {
                Action::Edit => ("ui-action-edit", "ui-touch-action-edit"),
                Action::Mount { .. } => ("ui-action-mount", "ui-touch-action-mount"),
                Action::Crouch => ("ui-action-sneak", "ui-touch-action-sneak"),
            },
        };
        if touch { touch_key } else { mouse_key }
    }
}
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Back,
    Inventory,
    SelfView,
    More,
    Flight,
    Action,
}
#[derive(Component)]
pub struct InventoryIcon(pub Panel);
#[derive(Component)]
pub struct VitalHalf {
    food: bool,
    index: u8,
}
#[derive(Component)]
pub struct VitalRoot;
#[derive(Component)]
pub struct VitalRow;
#[derive(Component)]
pub struct LevelLabel;

fn ready(game: &Session) -> bool {
    game.started
        && game.health > 0.
        && game.intro.is_none()
        && !game
            .sleep
            .as_ref()
            .is_some_and(sc_world::sleep::View::blocked)
}

pub fn available(game: &Session) -> bool {
    ready(game) && (game.playing || game.page.inventory_open())
}

pub fn visible(game: &Session) -> bool {
    ready(game) && game.world_view_visible()
}

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub(crate) use crate::web_error_ui::blocks_input as input_blocked;
#[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
pub(crate) fn input_blocked() -> bool {
    false
}

/// Mouse release is shared by desktop HUD controls in every game mode.
pub fn pointer_requested(game: &Session, keys: &ButtonInput<KeyCode>) -> bool {
    input_blocked()
        || (available(game)
            && game.playing
            && (keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight)))
}

pub(crate) fn control_label(label: ControlLabel, justify: Justify, node: Node) -> impl Bundle {
    (
        Text::default(),
        sc_i18n::i18n::Localized(label.key(false, Action::Crouch)),
        label,
        TextFont {
            font_size: FontSize::Px(13.),
            ..default()
        },
        TextColor(Color::WHITE),
        crate::ui::text_effects::TextOutline,
        TextLayout::default().with_justify(justify),
        TextShadow {
            offset: Vec2::ONE,
            color: Color::BLACK,
        },
        node,
        Pickable::IGNORE,
    )
}

pub fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    let atlas = assets.load("imported/Atlases/AtlasTexture.png");
    for panel in [
        Panel::Back,
        Panel::SelfView,
        Panel::Inventory,
        Panel::More,
        Panel::Flight,
        Panel::Action,
    ] {
        let right = matches!(panel, Panel::More | Panel::Flight | Panel::Action);
        let mut button = commands.spawn((
            sc_client::bridge::WorldScoped,
            panel,
            Button,
            Node {
                position_type: PositionType::Absolute,
                left: if right { Val::Auto } else { Val::Px(0.) },
                right: if right { Val::Px(0.) } else { Val::Auto },
                top: Val::Px(match panel {
                    Panel::Back | Panel::More => 8.,
                    Panel::SelfView | Panel::Flight => 78.,
                    _ => 148.,
                }),
                width: Val::Px(64.),
                height: Val::Px(64.),
                display: Display::None,
                ..default()
            },
            ZIndex(30),
        ));
        match panel {
            Panel::SelfView => {
                button.insert(SelfViewButton);
            }
            Panel::Inventory => {
                button.insert(InventoryButton);
            }
            Panel::Action => {
                button.insert(ActionButton);
            }
            Panel::More => {
                button.insert(Name::new("More actions"));
            }
            Panel::Flight => {
                button.insert(Name::new("Creative flight"));
            }
            Panel::Back => {}
        }
        button
            .with_children(|p| {
                p.spawn((
                    InventoryIcon(panel),
                    ImageNode {
                        image: atlas.clone(),
                        rect: Some(icon_rect(panel, false, Action::Crouch)),
                        ..default()
                    },
                    Node {
                        width: Val::Percent(100.),
                        height: Val::Percent(100.),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                let label = match panel {
                    Panel::Back => ControlLabel::Fixed("ui-hud-escape", "ui-touch-hud-escape"),
                    Panel::SelfView => {
                        ControlLabel::Fixed("ui-self-view-entry", "ui-touch-self-view-entry")
                    }
                    Panel::Inventory => {
                        ControlLabel::Fixed("ui-inventory-entry", "ui-touch-inventory-entry")
                    }
                    Panel::Flight => {
                        ControlLabel::Fixed("ui-action-flight", "ui-touch-action-flight")
                    }
                    Panel::Action => ControlLabel::Action,
                    Panel::More => return,
                };
                p.spawn(control_label(
                    label,
                    if right { Justify::Right } else { Justify::Left },
                    Node {
                        position_type: PositionType::Absolute,
                        top: Val::Px(16.),
                        left: if right { Val::Auto } else { Val::Px(72.) },
                        right: if right { Val::Px(72.) } else { Val::Auto },
                        width: Val::Px(240.),
                        ..default()
                    },
                ));
            })
            .observe(activate);
    }
    // Original centered StackPanel: health, temperature, level, food. Margins
    // belong to each widget; the complete measured row is centered together.
    let row = commands
        .spawn((
            sc_client::bridge::WorldScoped,
            VitalRow,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(50.),
                bottom: Val::Px(76.),
                height: Val::Px(16.),
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            UiTransform::from_translation(Val2::percent(-50., 0.)),
            ZIndex(15),
            Pickable::IGNORE,
        ))
        .id();
    for food in [false, true] {
        let root = commands
            .spawn((
                VitalRoot,
                Node {
                    width: Val::Px(if food { 135. } else { 140. }),
                    height: Val::Px(16.),
                    margin: UiRect::horizontal(Val::Px(8.)),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|p| {
                for index in 0..10 {
                    let x = index as f32 * if food { 13.5 } else { 14. }
                        + if food { -0.75 } else { -0.5 };
                    let tx = 567.;
                    let ty = if food { 183. } else { 201. };
                    p.spawn((
                        ImageNode {
                            image: atlas.clone(),
                            rect: Some(Rect::new(tx, ty, tx + 15., ty + 16.)),
                            color: Color::srgb_u8(64, 64, 64),
                            ..default()
                        },
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(x),
                            width: Val::Px(15.),
                            height: Val::Px(16.),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|icon| {
                        // A complete background covers the center even when the
                        // half-filled overlay is clipped at a fractional DPI pixel.
                        // Two separately rounded 7.5px image nodes leave a seam.
                        icon.spawn((
                            VitalHalf { food, index },
                            Node {
                                position_type: PositionType::Absolute,
                                width: Val::Px(15.),
                                height: Val::Px(16.),
                                overflow: Overflow::clip(),
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_children(|fill| {
                            fill.spawn((
                                ImageNode {
                                    image: atlas.clone(),
                                    rect: Some(Rect::new(tx, ty, tx + 15., ty + 16.)),
                                    color: if food {
                                        Color::srgb_u8(150, 170, 190)
                                    } else {
                                        Color::srgb_u8(224, 24, 0)
                                    },
                                    ..default()
                                },
                                Node {
                                    min_width: Val::Px(15.),
                                    width: Val::Px(15.),
                                    height: Val::Px(16.),
                                    ..default()
                                },
                                Pickable::IGNORE,
                            ));
                        });
                    });
                }
            })
            .id();
        commands.entity(row).add_child(root);
        if !food {
            let level = commands
                .spawn((
                    LevelLabel,
                    crate::ui::text("", 12.),
                    TextColor(Color::WHITE),
                    crate::ui::text_effects::TextOutline::with_shadow(),
                    Node {
                        margin: UiRect::horizontal(Val::Px(8.)),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .id();
            commands.entity(row).add_child(level);
        }
    }
}

#[expect(clippy::too_many_arguments, reason = "HUD input and UI audio")]
pub fn activate(
    event: On<Activate>,
    buttons: Query<&Panel>,
    mut game: ResMut<Session>,
    mut client: ResMut<Client>,
    mut commands: Commands,
    assets: Option<Res<AssetServer>>,
    editor: Option<ResMut<crate::edit_ui::State>>,
    stats: Option<Res<crate::vital_stats_ui::DialogState>>,
    category: Option<Res<crate::creative_ui::CategoryDialog>>,
    more: Option<ResMut<MoreMenu>>,
) {
    let Ok(&panel) = buttons.get(event.entity) else {
        return;
    };
    if (!available(&game) && !matches!(panel, Panel::More))
        || (matches!(panel, Panel::More) && !crate::time_controls::more_visible(&game))
        || editor.as_deref().is_some_and(crate::edit_ui::State::blocks)
        || stats.is_some_and(|s| s.open())
        || category.is_some_and(|d| d.open)
    {
        return;
    }
    match panel {
        Panel::More => {
            if let Some(mut more) = more
                && crate::time_controls::more_visible(&game)
            {
                more.open = !more.open;
            }
        }
        Panel::Flight => {
            client.input.toggle_flight |= game.playing && game.rules.mode == Mode::Creative;
        }
        Panel::Back => {
            if game.map_open {
                game.map_open = false;
            } else if game.page.inventory_open() {
                game.close_crafting(&mut client);
            } else {
                game.pause_world();
            }
        }
        Panel::Action => match action(editor.as_deref().is_some_and(|e| e.editable), Some(&client))
        {
            Action::Edit => {
                if let Some(mut editor) = editor {
                    editor.request();
                }
            }
            Action::Mount { .. } => client.input.toggle_mount |= game.playing,
            Action::Crouch => client.input.toggle_crouch |= game.playing,
        },
        Panel::Inventory | Panel::SelfView => {
            game.inventory_panel(&mut client, panel == Panel::SelfView);
        }
    }
    if game.sound
        && let Some(assets) = assets
    {
        crate::ui::frontend::click(&mut commands, &assets);
    }
}

type VitalRows<'w, 's> =
    Query<'w, 's, &'static mut Node, (With<VitalRow>, Without<Panel>, Without<VitalHalf>)>;
#[expect(
    clippy::too_many_arguments,
    reason = "replicated HUD controls and the original four-widget status row"
)]
pub fn update(
    game: Res<Session>,
    mut buttons: Query<(&Panel, &mut Node, Has<bevy::ui::Pressed>)>,
    mut images: Query<(&InventoryIcon, &mut ImageNode), Without<VitalHalf>>,
    mut bars: Query<(&VitalHalf, &mut Node), Without<Panel>>,
    mut labels: Query<(&ControlLabel, &mut sc_i18n::i18n::Localized)>,
    mut row: VitalRows,
    mut level: Query<&mut Text, With<LevelLabel>>,
    locale: Res<sc_i18n::i18n::I18n>,
    client: Option<Res<Client>>,
    editor: Option<Res<crate::edit_ui::State>>,
    options: Option<Res<sc_client::options::Options>>,
    more: Option<Res<MoreMenu>>,
) {
    let ui_page = game.world_ui_page();
    let show_hud = visible(&game);
    let creative = game.rules.mode == Mode::Creative;
    // Reconciliation can roll a predicted toggle back while the input is in flight.
    let (flying, crouching) = client.as_ref().map_or((false, false), |client| {
        client.prediction.confirmed_stance()
    });
    for mut node in &mut row {
        node.reborrow()
            .map_unchanged(|node| &mut node.display)
            .set_if_neq(if show_hud && game.survival {
                Display::Flex
            } else {
                Display::None
            });
    }
    for mut label in &mut level {
        let mut args = fluent_bundle::FluentArgs::new();
        args.set("level", game.personal_crafting.level.floor() as u32);
        let value = locale.format("ui-hud-level", Some(&args));
        sc_i18n::native_fonts::set_text(&mut label, &value);
    }
    let mode = action(editor.is_some_and(|s| s.editable), client.as_deref());
    let touch =
        options.is_some_and(|options| options.controls == sc_client::options::Controls::Touch);
    for (kind, mut label) in &mut labels {
        let key = kind.key(touch, mode);
        if label.0 != key {
            label.0 = key;
        }
    }
    for (panel, mut node, pressed) in &mut buttons {
        if matches!(panel, Panel::Action) {
            let top = 78. + if creative { 70. } else { 0. };
            node.reborrow()
                .map_unchanged(|node| &mut node.top)
                .set_if_neq(Val::Px(top));
        }
        let show = match panel {
            Panel::More => crate::time_controls::more_visible(&game),
            Panel::Flight => show_hud && creative,
            _ => show_hud,
        };
        node.reborrow()
            .map_unchanged(|node| &mut node.display)
            .set_if_neq(if show { Display::Flex } else { Display::None });
        for (icon, mut image) in &mut images {
            if icon.0 == *panel {
                let checked = match panel {
                    Panel::SelfView => ui_page == Page::Craft && game.clothing_open,
                    Panel::Inventory => ui_page == Page::Craft && !game.clothing_open,
                    Panel::More => more.as_deref().is_some_and(|more| more.open),
                    Panel::Flight => flying,
                    Panel::Action => match mode {
                        Action::Edit => false,
                        Action::Mount { mounted } => mounted,
                        Action::Crouch => crouching,
                    },
                    Panel::Back => false,
                };
                let rect = icon_rect(*panel, pressed, mode);
                image
                    .reborrow()
                    .map_unchanged(|image| &mut image.color)
                    .set_if_neq(control_tint(checked));
                image
                    .reborrow()
                    .map_unchanged(|image| &mut image.rect)
                    .set_if_neq(Some(rect));
            }
        }
    }
    for (half, mut node) in &mut bars {
        let value = if half.food { game.food } else { game.health };
        let remaining = value.clamp(0., 1.) * 10. - half.index as f32;
        node.reborrow()
            .map_unchanged(|node| &mut node.width)
            .set_if_neq(Val::Px(if remaining > 0.5 {
                15.
            } else if remaining > 0. {
                7.5
            } else {
                0.
            }));
    }
}
// A toggled mode stays highlighted without keeping the button depressed.
pub(crate) fn control_tint(selected: bool) -> Color {
    if selected {
        Color::srgb(0.6, 0.85, 1.)
    } else {
        Color::WHITE
    }
}

fn icon_rect(panel: Panel, pressed: bool, mode: Action) -> Rect {
    match (panel, pressed) {
        (Panel::Back, false) => Rect::new(199., 491., 263., 555.),
        (Panel::Back, true) => Rect::new(265., 491., 329., 555.),
        (Panel::Inventory, false) => Rect::new(1., 587., 65., 651.),
        (Panel::Inventory, true) => Rect::new(133., 491., 197., 555.),
        (Panel::SelfView, false) => Rect::new(67., 521., 131., 585.),
        (Panel::SelfView, true) => Rect::new(331., 529., 395., 593.),
        (Panel::More, false) => Rect::new(339., 463., 403., 527.),
        (Panel::More, true) => Rect::new(67., 455., 131., 519.),
        (Panel::Flight, false) => Rect::new(397., 529., 461., 593.),
        (Panel::Flight, true) => Rect::new(463., 529., 527., 593.),
        (Panel::Action, false) if matches!(mode, Action::Edit) => Rect::new(199., 557., 263., 621.),
        (Panel::Action, true) if matches!(mode, Action::Edit) => Rect::new(133., 557., 197., 621.),
        (Panel::Action, false) if matches!(mode, Action::Mount { .. }) => {
            Rect::new(1., 455., 65., 519.)
        }
        (Panel::Action, true) if matches!(mode, Action::Mount { .. }) => {
            Rect::new(207., 425., 271., 489.)
        }
        (Panel::Action, false) => Rect::new(273., 425., 337., 489.),
        (Panel::Action, true) => Rect::new(529., 529., 593., 593.),
    }
}
