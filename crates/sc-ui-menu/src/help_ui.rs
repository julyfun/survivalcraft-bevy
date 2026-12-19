//! Help Topics menu screen and topic detail modal dialog.
use bevy::{
    input_focus::tab_navigation::{TabGroup, TabIndex},
    prelude::*,
    ui_widgets::{Activate, Button, ScrollArea},
};
use sc_client::{Page, Session};
use sc_i18n::i18n::{I18n, Localized};
use sc_ui_hud::ui::{
    frontend::{self, ButtonStyle},
    panel_motion::{ActivePanel, Motion},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Topic {
    KeyboardControls,
}

const TOPICS: &[Topic] = &[Topic::KeyboardControls];

const KEYBOARD_ROWS: &[(&str, &str)] = &[
    ("ui-help-key-move", "ui-help-desc-move"),
    ("ui-help-key-look", "ui-help-desc-look"),
    ("ui-help-key-camera", "ui-help-desc-camera"),
    ("ui-help-key-jump", "ui-help-desc-jump"),
    ("ui-help-key-sneak", "ui-help-desc-sneak"),
    ("ui-help-key-mount", "ui-help-desc-mount"),
    ("ui-help-key-dig", "ui-help-desc-dig"),
    ("ui-help-key-place", "ui-help-desc-place"),
    ("ui-help-key-slot", "ui-help-desc-slot"),
    ("ui-help-key-inventory", "ui-help-desc-inventory"),
    ("ui-help-key-body", "ui-help-desc-body"),
    ("ui-help-key-edit", "ui-help-desc-edit"),
    ("ui-help-key-fly", "ui-help-desc-fly"),
    ("ui-help-key-perf", "ui-help-desc-perf"),
    ("ui-help-key-pause", "ui-help-desc-pause"),
    ("ui-help-key-crossbow", "ui-help-desc-crossbow"),
];

impl Topic {
    fn title_key(self) -> &'static str {
        match self {
            Self::KeyboardControls => "ui-help-keyboard-title",
        }
    }
}

#[derive(Resource, Default)]
struct State {
    open: Option<Topic>,
}

#[derive(Component)]
struct PageRoot;

#[derive(Component)]
struct HelpDialog(Topic);

#[derive(Component, Clone, Copy)]
enum Action {
    Back,
    Topic(Topic),
    Bestiary,
    Recipaedia,
    Close,
    Dismiss,
}

pub fn install(app: &mut App) {
    app.init_resource::<State>()
        .add_systems(Startup, setup)
        .add_systems(Update, escape.before(sc_ui_hud::ui::navigation))
        .add_systems(Update, sync.after(sc_ui_hud::ui::navigation))
        .add_systems(Update, crate::encyclopedia_ui::update_line_previews);
}

fn setup(mut commands: Commands, assets: Res<AssetServer>, locale: Res<I18n>) {
    let atlas = assets.load("imported/Atlases/AtlasTexture.png");
    commands
        .spawn((
            PageRoot,
            frontend::screen(),
            GlobalZIndex(100),
            Visibility::Hidden,
            TabGroup::default(),
        ))
        .with_children(|p| {
            let back = frontend::sidebar(
                p,
                (Text::new(""), Localized("ui-help-topics")),
                locale.text("ui-world-back"),
                &assets,
            );
            p.commands()
                .entity(back)
                .insert((Action::Back, TabIndex(0)))
                .observe(activate);
            p.spawn(Node {
                flex_grow: 1.,
                flex_basis: Val::Px(0.),
                height: Val::Percent(100.),
                padding: UiRect::all(Val::Px(10.)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(10.),
                ..default()
            })
            .with_children(|p| {
                p.spawn((
                    Node {
                        width: Val::Percent(100.),
                        flex_grow: 1.,
                        flex_basis: Val::Px(0.),
                        flex_direction: FlexDirection::Column,
                        overflow: Overflow::scroll_y(),
                        border: UiRect::all(Val::Px(2.)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0., 0., 0., 192. / 255.)),
                    BorderColor::all(Color::srgb_u8(100, 104, 100)),
                    ScrollArea,
                ))
                .with_children(|p| {
                    for &topic in TOPICS {
                        p.spawn((
                            Button,
                            Action::Topic(topic),
                            TabIndex(0),
                            Node {
                                width: Val::Percent(100.),
                                height: Val::Px(56.),
                                flex_shrink: 0.,
                                padding: UiRect::horizontal(Val::Px(6.)),
                                column_gap: Val::Px(10.),
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            BackgroundColor(Color::NONE),
                        ))
                        .with_children(|p| {
                            p.spawn((
                                ImageNode {
                                    image: atlas.clone(),
                                    rect: Some(frontend::HELP_TOPIC_ICON),
                                    color: Color::srgb_u8(128, 128, 128),
                                    ..default()
                                },
                                Node {
                                    width: Val::Px(48.),
                                    height: Val::Px(48.),
                                    flex_shrink: 0.,
                                    ..default()
                                },
                                Pickable::IGNORE,
                            ));
                            p.spawn((
                                sc_ui_hud::ui::label("", 24.),
                                Localized(topic.title_key()),
                                TextColor(Color::WHITE),
                                frontend::shadow(),
                            ));
                        })
                        .observe(activate);
                    }
                });
                p.spawn(Node {
                    width: Val::Percent(100.),
                    flex_shrink: 0.,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(20.),
                    ..default()
                })
                .with_children(|p| {
                    p.spawn((
                        Button,
                        Action::Bestiary,
                        TabIndex(0),
                        frontend::button(310., 60., ButtonStyle::Brown),
                    ))
                    .with_children(|p| frontend::label(p, "ui-help-bestiary", 24.))
                    .observe(activate);
                    p.spawn((
                        Button,
                        Action::Recipaedia,
                        TabIndex(0),
                        frontend::button(310., 60., ButtonStyle::Green),
                    ))
                    .with_children(|p| frontend::label(p, "ui-help-recipaedia", 24.))
                    .observe(activate);
                });
            });
        });
}

fn activate(
    event: On<Activate>,
    actions: Query<&Action>,
    active_panels: ActivePanel,
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut game: ResMut<Session>,
    mut state: ResMut<State>,
) {
    if game.playing
        || game.page != Page::Help
        || frontend::transitioning(&game)
        || !active_panels.contains(event.entity)
    {
        return;
    }
    let Ok(&action) = actions.get(event.entity) else {
        return;
    };
    match action {
        Action::Back => {
            if state.open.is_some() {
                return;
            }
            let to = if game.started {
                Page::Pause
            } else {
                Page::Home
            };
            frontend::navigate_quietly(&mut game, to);
        }
        Action::Topic(topic) => {
            if state.open.is_some() {
                return;
            }
            state.open = Some(topic);
        }
        Action::Bestiary => {
            if state.open.is_some() {
                return;
            }
            frontend::navigate_quietly(&mut game, Page::Bestiary);
        }
        Action::Recipaedia => {
            if state.open.is_some() {
                return;
            }
            frontend::navigate_quietly(&mut game, Page::Recipaedia);
        }
        Action::Close | Action::Dismiss => {
            if state.open.take().is_none() {
                return;
            }
        }
    }
    if game.sound && !matches!(action, Action::Dismiss) {
        frontend::click(&mut commands, &assets);
    }
}

fn escape(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    game: Res<Session>,
    mut state: ResMut<State>,
) {
    if game.playing
        || game.page != Page::Help
        || frontend::transitioning(&game)
        || state.open.is_none()
        || !keys.just_pressed(KeyCode::Escape)
    {
        return;
    }
    state.open = None;
    keys.clear_just_pressed(KeyCode::Escape);
}

fn sync(
    mut commands: Commands,
    game: Res<Session>,
    mut state: ResMut<State>,
    mut root: Single<&mut Visibility, With<PageRoot>>,
    mut dialogs: Query<(&HelpDialog, &mut Motion)>,
) {
    let visible = game.page == Page::Help;
    root.set_if_neq(if visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    if !visible {
        state.open = None;
    }
    let desired = state.open;
    let mut matched = false;
    for (dialog, mut motion) in &mut dialogs {
        if Some(dialog.0) == desired && !matched {
            motion.open = true;
            matched = true;
        } else {
            motion.open = false;
        }
    }
    if matched {
        return;
    }
    let Some(topic) = desired else { return };
    let dialog = frontend::modal_dialog(
        &mut commands,
        frontend::dialog_frame(Node {
            width: Val::Px(640.),
            max_width: Val::Percent(94.),
            height: Val::Px(420.),
            max_height: Val::Percent(82.),
            padding: UiRect::all(Val::Px(16.)),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(12.),
            ..default()
        }),
        |p| {
            p.spawn((
                sc_ui_hud::ui::label("", 28.),
                Localized(topic.title_key()),
                TextColor(Color::WHITE),
                frontend::shadow(),
            ));
            p.spawn((
                Node {
                    width: Val::Percent(100.),
                    flex_grow: 1.,
                    flex_basis: Val::Px(0.),
                    min_height: Val::Px(0.),
                    border: UiRect::all(Val::Px(2.)),
                    position_type: PositionType::Relative,
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.06, 0.04, 0.9)),
                BorderColor::all(Color::srgb_u8(100, 104, 100)),
            ))
            .with_children(|p| {
                let scroll = frontend::scroll_area(p, |p| {
                    for &(key, desc) in KEYBOARD_ROWS {
                        p.spawn(Node {
                            width: Val::Percent(100.),
                            padding: UiRect::vertical(Val::Px(3.)),
                            column_gap: Val::Px(16.),
                            align_items: AlignItems::Center,
                            flex_shrink: 0.,
                            ..default()
                        })
                        .with_children(|p| {
                            p.spawn((
                                sc_ui_hud::ui::label("", 18.),
                                Localized(key),
                                TextColor(Color::WHITE),
                                TextLayout::justify(Justify::Center),
                                Node {
                                    width: Val::Px(220.),
                                    flex_shrink: 0.,
                                    ..default()
                                },
                            ));
                            p.spawn((
                                sc_ui_hud::ui::label("", 18.),
                                Localized(desc),
                                TextColor(Color::srgb_u8(160, 160, 160)),
                                Node {
                                    flex_grow: 1.,
                                    flex_basis: Val::Px(0.),
                                    ..default()
                                },
                            ));
                        });
                    }
                });
                p.commands().entity(scroll).insert(ScrollArea);
            });
            p.spawn((
                Button,
                Action::Close,
                TabIndex(0),
                frontend::button(160., 52., ButtonStyle::Neutral),
            ))
            .with_children(|p| frontend::label(p, "ui-help-ok", 22.))
            .observe(activate);
        },
    );
    commands
        .entity(dialog.backdrop)
        .insert((Button, Action::Dismiss))
        .observe(activate);
    commands.entity(dialog.panel).insert(HelpDialog(topic));
}
