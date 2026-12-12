use super::panel_motion::{Backdrop, Motion};
use super::{Action, Menu, PauseMenu, activate, frontend, label, screen_root};
use sc_client::{
    Page,
    Session,
    client::Client,
};
use sc_i18n::i18n::{I18n, Localized};
use sc_world::terrain::Terrain;
use bevy::{prelude::*, ui_widgets::Button};

pub fn install(app: &mut App) {
    app.add_systems(Update, update.after(super::refresh));
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Stat {
    Mode,
    Terrain,
    Seed,
    Version,
    Age,
    Name,
    Level,
    Location,
    RangedAttacks,
    RangedHits,
}

#[derive(Component)]
struct Combat;

#[derive(Component)]
struct ConnectionStatus;

const WORLD: &[(Stat, &str)] = &[
    (Stat::Mode, "ui-pause-stat-mode"),
    (Stat::Terrain, "ui-pause-stat-terrain"),
    (Stat::Seed, "ui-pause-stat-seed"),
    (Stat::Version, "ui-pause-stat-version"),
    (Stat::Age, "ui-pause-stat-age"),
];
const PLAYER: &[(Stat, &str)] = &[
    (Stat::Name, "ui-pause-stat-name"),
    (Stat::Level, "ui-pause-stat-level"),
    (Stat::Location, "ui-pause-stat-location"),
];
const COMBAT: &[(Stat, &str)] = &[
    (Stat::RangedAttacks, "ui-pause-stat-ranged-attacks"),
    (Stat::RangedHits, "ui-pause-stat-ranged-hits"),
];

fn section(p: &mut ChildSpawnerCommands, heading: &'static str, rows: &[(Stat, &'static str)]) {
    p.spawn((
        label("", 23.),
        Localized(heading),
        TextLayout::justify(Justify::Center),
    ));
    for &(stat, key) in rows {
        p.spawn((
            StatRow,
            Node {
                width: Val::Percent(100.),
                column_gap: Val::Px(14.),
                ..default()
            },
        ))
        .with_children(|p| {
            p.spawn((
                label("", 17.),
                Localized(key),
                TextLayout::justify(Justify::Right),
                TextColor(Color::srgb_u8(191, 189, 179)),
                Node {
                    width: Val::Percent(49.),
                    ..default()
                },
            ));
            p.spawn((
                stat,
                label("", 17.),
                Node {
                    min_width: Val::Px(0.),
                    flex_grow: 1.,
                    ..default()
                },
            ));
        });
    }
}

#[derive(Component)]
struct StatRow;

pub(super) fn setup(commands: &mut Commands) {
    let menu = commands
        .spawn((
            Menu,
            PauseMenu,
            Motion::dialog(),
            GlobalZIndex(50),
            Visibility::Hidden,
            screen_root(),
        ))
        .with_children(|p| {
            p.spawn(Node {
                width: Val::Percent(84.),
                height: Val::Percent(100.),
                padding: UiRect::vertical(Val::Px(10.)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(9.),
                ..default()
            })
            .with_children(|p| {
                p.spawn((
                    Node {
                        flex_grow: 1.,
                        flex_basis: Val::Px(0.),
                        min_height: Val::Px(0.),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        padding: UiRect::axes(Val::Px(14.), Val::Px(10.)),
                        border: UiRect::all(Val::Px(3.)),
                        border_radius: BorderRadius::all(Val::Px(8.)),
                        overflow: Overflow::scroll_y(),
                        row_gap: Val::Px(3.),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.025, 0.025, 0.023, 0.90)),
                    BorderColor::all(Color::srgb_u8(133, 133, 127)),
                    PauseScroll,
                    ScrollPosition::default(),
                ))
                .with_children(|p| {
                    section(p, "ui-pause-game-statistics", WORLD);
                    section(p, "ui-pause-player-statistics", PLAYER);
                    p.spawn((
                        Combat,
                        Node {
                            width: Val::Percent(100.),
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            row_gap: Val::Px(3.),
                            ..default()
                        },
                    ))
                    .with_children(|p| section(p, "ui-pause-combat-statistics", COMBAT));
                });
                p.spawn((
                    ConnectionStatus,
                    label("", 14.),
                    TextLayout::justify(Justify::Center),
                    Node {
                        display: Display::None,
                        ..default()
                    },
                ));
                p.spawn(Node {
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(16.),
                    ..default()
                })
                .with_children(|p| {
                    for (key, action) in [
                        ("ui-menu-resume", Action::Resume),
                        ("ui-world-leave", Action::Leave),
                        ("ui-menu-settings", Action::Settings),
                    ] {
                        p.spawn((
                            Button,
                            action,
                            frontend::button(160., 54., frontend::ButtonStyle::Neutral),
                        ))
                        .with_children(|p| frontend::label(p, key, 24.))
                        .observe(activate);
                    }
                });
            });
        })
        .id();
    commands.spawn((
        Backdrop(menu),
        screen_root(),
        GlobalZIndex(49),
        BackgroundColor(Color::NONE),
        Pickable::IGNORE,
    ));
}

#[test]
fn backdrop_fades_at_full_size_through_both_pause_transitions() {
    use super::panel_motion::{self, BACKDROP_ALPHA, fade_backdrop};
    use std::time::Duration;

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            Duration::from_millis(20),
        ))
        .add_systems(Startup, |mut commands: Commands| setup(&mut commands))
        .add_systems(PostUpdate, (panel_motion::advance, fade_backdrop).chain());
    app.update();
    let world = app.world_mut();
    let (backdrop, menu) = world
        .query::<(Entity, &Backdrop)>()
        .single(world)
        .map(|(backdrop, menu)| (backdrop, menu.0))
        .unwrap();
    let alpha = |app: &App| {
        app.world()
            .get::<BackgroundColor>(backdrop)
            .unwrap()
            .0
            .alpha()
    };
    assert_eq!(alpha(&app), 0.);
    app.world_mut().get_mut::<Motion>(menu).unwrap().open = true;
    app.update();
    assert!((0. ..BACKDROP_ALPHA).contains(&alpha(&app)) && alpha(&app) > 0.);
    assert!(app.world().get::<UiTransform>(menu).unwrap().scale.x < 1.);
    for _ in 0..9 {
        app.update();
    }
    assert_eq!(alpha(&app), BACKDROP_ALPHA);
    app.world_mut().get_mut::<Motion>(menu).unwrap().open = false;
    app.update();
    assert!((0. ..BACKDROP_ALPHA).contains(&alpha(&app)) && alpha(&app) > 0.);
    assert_eq!(
        app.world().get::<UiTransform>(backdrop).unwrap().scale,
        Vec2::ONE
    );
    let node = app.world().get::<Node>(backdrop).unwrap();
    assert_eq!(
        (node.width, node.height),
        (Val::Percent(100.), Val::Percent(100.))
    );
    for _ in 0..9 {
        app.update();
    }
    assert_eq!(alpha(&app), 0.);
}

#[derive(Component)]
struct PauseScroll;

pub fn age(game: &Session, locale: &I18n) -> String {
    let mut args = fluent_bundle::FluentArgs::new();
    args.set("days", format!("{:.1}", (game.elapsed / 1200.).max(0.)));
    locale.format("ui-pause-days", Some(&args))
}

type ConnectionStatusFilter = (
    With<ConnectionStatus>,
    Without<Stat>,
    Without<StatRow>,
    Without<Combat>,
);

#[expect(
    clippy::too_many_arguments,
    reason = "statistics data, scroll input and independent UI nodes"
)]
fn update(
    game: Res<Session>,
    locale: Res<I18n>,
    world: Res<Terrain>,
    client: Res<Client>,
    wheel: Res<bevy::input::mouse::AccumulatedMouseScroll>,
    mut labels: Query<(&Stat, &mut Text, &ChildOf)>,
    mut rows: Query<&mut Node, With<StatRow>>,
    mut combat: Query<&mut Node, (With<Combat>, Without<StatRow>)>,
    mut scroll: Query<&mut ScrollPosition, With<PauseScroll>>,
    mut status: Single<(&mut Text, &mut Node), ConnectionStatusFilter>,
) {
    if game.page != Page::Pause {
        return;
    }
    let (text, node) = &mut *status;
    let disconnected = !client.connected && !game.notice.is_empty();
    node.reborrow()
        .map_unchanged(|node| &mut node.display)
        .set_if_neq(if disconnected {
            Display::Flex
        } else {
            Display::None
        });
    if disconnected {
        sc_i18n::native_fonts::set_text(text, &game.notice);
    }
    for mut node in &mut combat {
        node.reborrow()
            .map_unchanged(|n| &mut n.display)
            .set_if_neq(if client.ranged.is_some() {
                Display::Flex
            } else {
                Display::None
            });
    }
    for mut scroll in &mut scroll {
        scroll.y = (scroll.y - 40. * wheel.delta.y).max(0.);
    }
    for (stat, mut text, parent) in &mut labels {
        let value = match stat {
            Stat::Mode => locale.mode_name(game.rules.mode),
            Stat::Terrain => locale.text(if world.flat {
                "ui-pause-terrain-flat"
            } else {
                "ui-pause-terrain-standard"
            }),
            Stat::Seed => {
                if game.seed_text.is_empty() {
                    locale.text("ui-pause-stat-seed-none")
                } else {
                    game.seed_text.clone()
                }
            }
            Stat::Version => game.rules.original_serialization_version.clone(),
            Stat::Age => age(&game, &locale),
            Stat::Name => game.player_name.clone(),
            Stat::Level => (game.personal_crafting.level.floor() as u32).to_string(),
            Stat::Location => client
                .avatar
                .filter(|_| game.rules.mode != sc_world::world_rules::Mode::Cruel)
                .map_or_else(String::new, |avatar| {
                    format!(
                        "{:.0}, {:.0}, {:.0}",
                        avatar.eye.x,
                        avatar.eye.y - sc_world::locomotion::EYE,
                        avatar.eye.z
                    )
                }),
            Stat::RangedAttacks => client
                .ranged
                .as_ref()
                .map_or_else(String::new, |v| v.attacks.to_string()),
            Stat::RangedHits => client
                .ranged
                .as_ref()
                .map_or_else(String::new, |v| v.hits.to_string()),
        };
        if let Ok(mut row) = rows.get_mut(parent.parent()) {
            row.reborrow()
                .map_unchanged(|n| &mut n.display)
                .set_if_neq(if value.is_empty() {
                    Display::None
                } else {
                    Display::Flex
                });
        }
        sc_i18n::native_fonts::set_text(&mut text, &value);
    }
}
