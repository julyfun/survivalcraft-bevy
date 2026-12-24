use sc_i18n::i18n::{I18n, Localized};
use sc_client::{
    Page,
    Session,
};
use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::{Activate, Button},
};
pub mod frontend;
pub mod layout_updates;
pub mod panel_motion;
pub mod pause;
pub mod text_effects;
pub mod touch_targets;

pub const APP_TITLE: &str = concat!("SurvivalcraftBevy ", env!("SC_APP_VERSION"));
pub const INVENTORY_PANEL: ZIndex = ZIndex(40);
pub const MESSAGE_OVERLAY: ZIndex = ZIndex(110);
// 72 px hotbar + 20 px vital row (bottom 76, height 16) + 4 px gap.
const BOTTOM_HUD_CLEARANCE: f32 = 96.;

/// Centers modal inventory/crafting panels in the viewport area above the hotbar and vital bars.
pub fn inventory_panel_root() -> Node {
    Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.),
        height: Val::Percent(100.),
        padding: UiRect::bottom(Val::Px(BOTTOM_HUD_CLEARANCE)),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    }
}

#[derive(Component)]
pub struct Menu;
#[derive(Component)]
pub struct PauseMenu;
#[derive(Component)]
pub struct Hud;
pub use sc_client::bridge::Crosshair;
#[derive(Component)]
pub struct MenuText;
#[derive(Component)]
pub struct ItemName;
#[derive(Component, Clone, Copy)]
pub enum Action {
    Play,
    Resume,
    Leave,
    Multiplayer,
    Settings,
    Help,
}

pub fn text(value: impl Into<String>, size: f32) -> (Text, TextFont) {
    (Text::new(value), TextFont::from_font_size(size))
}

pub fn widen_word_spaces(text: String, locale: &I18n) -> String {
    if locale.code() == "en-US" {
        text.replace(' ', "  ")
    } else {
        text
    }
}

pub fn centered_text(value: &str, size: f32, height: f32) -> impl Bundle {
    (
        text(value, size),
        TextLayout::justify(Justify::Center),
        bevy::text::LineHeight::Px(height),
    )
}

pub fn label(value: &str, size: f32) -> impl Bundle {
    (text(value, size), Pickable::IGNORE)
}

pub fn crosshair() -> impl Bundle {
    (Crosshair, label("+", 22.))
}

fn menu_button(p: &mut ChildSpawnerCommands, title: &'static str, action: Action) {
    p.spawn((
        Button,
        action,
        frontend::button(254., 54., frontend::ButtonStyle::Neutral),
    ))
    .with_children(|p| frontend::label(p, title, 24.))
    .observe(activate);
}
fn menu_info(p: &mut ChildSpawnerCommands) {
    p.spawn((
        MenuText,
        label("", 18.),
        TextLayout::justify(Justify::Center),
        TextShadow::default(),
        Node {
            max_width: Val::Percent(90.),
            margin: UiRect::top(Val::Px(10.)),
            ..default()
        },
    ));
}

fn screen_root() -> Node {
    Node {
        width: Val::Percent(100.),
        height: Val::Percent(100.),
        position_type: PositionType::Absolute,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        flex_direction: FlexDirection::Column,
        ..default()
    }
}

fn spawn_home(commands: &mut Commands, assets: &AssetServer) {
    commands
        .spawn((
            Node {
                padding: UiRect {
                    top: Val::Percent(3.),
                    bottom: Val::Px(8.),
                    left: Val::Percent(3.),
                    right: Val::Percent(3.),
                },
                ..screen_root()
            },
            Menu,
            GlobalZIndex(50),
        ))
        .with_children(|p| {
            p.spawn((
                frontend::Title,
                UiTransform::IDENTITY,
                Node {
                    width: Val::Px(760.),
                    max_width: Val::Percent(100.),
                    aspect_ratio: Some(8.),
                    flex_shrink: 0.,
                    ..default()
                },
                ImageNode::new(assets.load("imported/Textures/Gui/Logo.png")),
                Pickable::IGNORE,
            ));
            p.spawn((
                text(concat!("Version ", env!("SC_APP_VERSION")), 12.),
                TextColor(Color::srgb_u8(64, 192, 64)),
                frontend::shadow(),
                Pickable::IGNORE,
            ));
            p.spawn(Node {
                flex_grow: 2.5,
                ..default()
            });
            for row in [
                [
                    ("ui-menu-play", Action::Play),
                    ("ui-menu-multiplayer", Action::Multiplayer),
                ],
                [
                    ("ui-menu-settings", Action::Settings),
                    ("ui-menu-help", Action::Help),
                ],
            ] {
                p.spawn(Node {
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(20.),
                    margin: UiRect::vertical(Val::Px(4.)),
                    ..default()
                })
                .with_children(|p| {
                    for (title, action) in row {
                        menu_button(p, title, action);
                    }
                });
            }
            menu_info(p);
            p.spawn(Node {
                flex_grow: 1.,
                ..default()
            });
            p.spawn((
                label("", 12.),
                Localized("ui-home-credit"),
                TextColor(Color::srgb_u8(206, 199, 181)),
                frontend::shadow(),
                TextLayout::justify(Justify::Center),
            ));
        });
}

pub fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    spawn_home(&mut commands, &assets);
}

pub fn setup_world(mut commands: Commands) {
    pause::setup(&mut commands);
    commands
        .spawn((sc_client::bridge::WorldScoped, screen_root(), Hud, Visibility::Hidden, Pickable::IGNORE))
        .with_children(|p| {
            p.spawn(crosshair());
            p.spawn(Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(0.),
                ..default()
            })
            .with_children(|p| {
                for i in 0..10 {
                    crate::inventory_ui::cell(p, i, 72.);
                }
            });
        });
}

type UnstyledHover = (Changed<Hovered>, Without<frontend::ButtonStyle>);

pub fn buttons(mut buttons: Query<(&Hovered, &mut BackgroundColor), UnstyledHover>) {
    for (hovered, mut bg) in &mut buttons {
        bg.0 = if hovered.get() {
            Color::srgb(0.34, 0.36, 0.34)
        } else {
            Color::srgb(0.18, 0.19, 0.18)
        };
    }
}
#[allow(clippy::too_many_arguments)] // Bevy system parameters.
pub fn activate(
    event: On<Activate>,
    actions: Query<&Action>,
    mut commands: Commands,
    assets: Option<Res<AssetServer>>,
    mut game: ResMut<Session>,
    client: Res<sc_client::client::Client>,
    editor: Option<Res<crate::edit_ui::State>>,
    chat: Option<Res<sc_client::bridge::ChatInputState>>,
) {
    if editor.as_ref().is_some_and(|v| v.blocks()) || chat.as_ref().is_some_and(|c| c.blocks()) {
        return;
    }
    if game.playing || frontend::transitioning(&game) {
        return;
    }
    let Ok(action) = actions.get(event.entity) else {
        return;
    };
    if game.page == Page::Pause
        && !matches!(action, Action::Settings)
        && game.sound
        && let Some(assets) = assets
    {
        frontend::click(&mut commands, &assets);
    }
    match action {
        Action::Resume if client.connected && game.page == Page::Pause => game.resume_pause(),
        Action::Play if !game.started => {
            commands.trigger(sc_client::bridge::WorldMenuActionEvent(
                sc_client::bridge::WorldMenuRequest::Open,
            ));
        }
        Action::Leave if game.started => {
            commands.trigger(sc_client::bridge::WorldMenuActionEvent(
                sc_client::bridge::WorldMenuRequest::QuitToHome,
            ));
        }
        Action::Help => frontend::navigate(&mut game, Page::Help),
        Action::Multiplayer => frontend::navigate(&mut game, Page::Multiplayer),
        Action::Settings => frontend::navigate(&mut game, Page::Settings),
        _ => {}
    }
}
type MenuVisibility<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Visibility,
        Option<&'static mut panel_motion::Motion>,
        Has<PauseMenu>,
    ),
    (With<Menu>, Without<Hud>),
>;
pub fn refresh(
    game: Res<Session>,
    mut menus: MenuVisibility,
    mut hud: Query<&mut Visibility, (With<Hud>, Without<Menu>)>,
    mut info: Query<&mut Text, (With<MenuText>, Without<ItemName>)>,
) {
    for (mut visibility, motion, pause) in &mut menus {
        if let Some(mut motion) = motion {
            if game.started {
                if matches!(game.page, Page::Settings | Page::Help)
                    || game.page.encyclopedia_open()
                {
                    motion.hide();
                } else if game.page == Page::Pause && frontend::transitioning(&game) {
                    motion.show();
                } else {
                    motion.open = game.page == Page::Pause;
                }
            } else {
                motion.hide();
            }
        } else {
            visibility.set_if_neq(
                if (pause && game.started && game.page == Page::Pause)
                    || (!pause && !game.started && game.page == Page::Home)
                {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
            );
        }
    }
    for mut v in &mut hud {
        v.set_if_neq(if crate::survival_hud::visible(&game) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for mut t in &mut info {
        let s = if game.page == Page::Home {
            game.notice.as_str()
        } else {
            ""
        };
        sc_i18n::native_fonts::set_text(&mut t, s);
    }
}

/// Consume only menu navigation before the gameplay Escape handler runs.
pub fn navigation(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut game: ResMut<Session>,
    client: Res<sc_client::client::Client>,
) {
    if game.playing || !keys.just_pressed(KeyCode::Escape) {
        return;
    }
    if frontend::transitioning(&game) {
        keys.clear_just_pressed(KeyCode::Escape);
        return;
    }
    match game.page {
        Page::Settings | Page::Help => {
            let to = if game.started {
                Page::Pause
            } else {
                Page::Home
            };
            frontend::navigate_quietly(&mut game, to);
        }
        page if let Some(parent) = page.encyclopedia_parent() => {
            frontend::navigate_quietly(&mut game, parent);
        }
        Page::Pause if client.connected => {
            game.resume_pause();
        }
        Page::Home if !game.started => {}
        _ => return,
    }
    keys.clear_just_pressed(KeyCode::Escape);
}
