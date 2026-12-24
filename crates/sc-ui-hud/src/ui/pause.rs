use super::panel_motion::{Backdrop, Motion};
use super::{Action, Menu, PauseMenu, activate, frontend, label, screen_root};
use bevy::{
    prelude::*,
    ui_widgets::{Button, ScrollArea},
};
use fluent_bundle::FluentArgs;
use sc_client::{Page, Session, client::Client};
use sc_i18n::i18n::I18n;
use sc_world::{
    player_statistics::{Death, Summary},
    world_rules::Mode,
};

pub fn install(app: &mut App) {
    app.add_systems(
        Update,
        update
            .after(super::refresh)
            .run_if(sc_client::bridge::world_active),
    );
}

#[derive(Component)]
struct PauseScroll;

#[derive(Component)]
struct ConnectionStatus;

const LABEL_COLOR: Color = Color::srgb_u8(128, 128, 128);

fn heading(p: &mut ChildSpawnerCommands, name: &str) {
    p.spawn((
        label(name, 23.),
        TextLayout::justify(Justify::Center),
        Node {
            margin: UiRect::vertical(Val::Px(10.)),
            flex_shrink: 0.,
            ..default()
        },
    ));
}

fn row(p: &mut ChildSpawnerCommands, locale: &I18n, name: &str, value: &str) {
    p.spawn(Node {
        display: Display::Grid,
        grid_template_columns: vec![RepeatedGridTrack::flex(2, 1.)],
        column_gap: Val::Px(10.),
        margin: UiRect::vertical(Val::Px(1.)),
        flex_shrink: 0.,
        ..default()
    })
    .with_children(|p| {
        p.spawn((
            label(&message(locale, "ui-pause-stat-label", name.to_owned()), 17.),
            TextLayout::justify(Justify::Right),
            TextColor(LABEL_COLOR),
            Node {
                min_width: Val::Px(0.),
                ..default()
            },
        ));
        p.spawn((
            label(value, 17.),
            Node {
                min_width: Val::Px(0.),
                ..default()
            },
        ));
    });
}

fn section(
    p: &mut ChildSpawnerCommands,
    locale: &I18n,
    title: &str,
    rows: impl IntoIterator<Item = (&'static str, String)>,
) {
    heading(p, &locale.text(title));
    for (key, value) in rows {
        row(p, locale, &locale.text(key), &value);
    }
}

fn count(value: u64) -> String {
    let mut digits = value.to_string();
    let mut index = digits.len();
    while index > 3 {
        index -= 3;
        digits.insert(index, ',');
    }
    digits
}

fn percent(part: f64, total: f64) -> f64 {
    if total > 0. { 100. * part / total } else { 0. }
}

fn distance(meters: f64) -> String {
    if meters < 1000. {
        format!("{meters:.0} m")
    } else {
        format!("{:.2} km", meters / 1000.)
    }
}

fn message(locale: &I18n, key: &str, value: String) -> String {
    let mut args = FluentArgs::new();
    args.set("value", value);
    locale.format(key, Some(&args))
}

pub const TERRAIN_KEYS: [&str; 4] = [
    "ui-pause-continent",
    "ui-pause-island",
    "ui-pause-flat-continent",
    "ui-pause-flat-island",
];

pub fn block_name(locale: &I18n, id: i32) -> String {
    match id {
        1 => locale.text("ui-option-bedrock"),
        18 => locale.text("ui-option-water"),
        92 => locale.text("ui-option-magma"),
        _ => locale.item_name(id as u32, ""),
    }
}

pub fn offset(locale: &I18n, value: f32) -> String {
    if value == 0. {
        locale.text("ui-pause-normal")
    } else {
        format!("{value:+}")
    }
}

pub fn season_name(locale: &I18n, year: f32, changing: bool) -> String {
    let (season, fraction) = sc_world::calendar::season_progress(year);
    let season = locale.text(
        [
            "ui-pause-summer",
            "ui-pause-autumn",
            "ui-pause-winter",
            "ui-pause-spring",
        ][season as usize],
    );
    if !changing {
        message(locale, "ui-pause-fixed-season", season)
    } else if fraction < 0.25 {
        message(locale, "ui-pause-early-season", season)
    } else if fraction >= 0.75 {
        message(locale, "ui-pause-late-season", season)
    } else {
        season
    }
}

fn statistics(
    p: &mut ChildSpawnerCommands,
    game: &Session,
    locale: &I18n,
    summary: &Summary,
    deaths: &[Death],
) {
    let s = &summary.lifetime;
    let world = &summary.world;
    let mode = game.rules.mode;
    let version = game.rules.original_serialization_version.as_str();
    let days = |seconds: f64| format!("{:.1}", (seconds / 1200.).max(0.));
    let elapsed = |since: Option<f64>, key| {
        since.map_or_else(
            || locale.text("ui-pause-unrecorded"),
            |time| message(locale, key, days(game.elapsed - time)),
        )
    };
    let season = season_name(locale, game.environment.year, world.changing_seasons);
    let environment = locale.text(if world.environment == 0 {
        "ui-pause-living"
    } else {
        "ui-pause-static"
    });
    let terrain = TERRAIN_KEYS
        .get(usize::from(world.terrain))
        .copied()
        .unwrap_or("ui-pause-unrecorded");
    let generation = game.rules.continent;
    section(
        p,
        locale,
        "ui-pause-game-statistics",
        [
            (
                "ui-pause-stat-mode",
                format!("{}, {environment}", locale.mode_name(mode)),
            ),
            ("ui-pause-stat-terrain", locale.text(terrain)),
            (
                "ui-pause-stat-seed",
                if game.seed_text.is_empty() {
                    locale.text("ui-pause-stat-seed-none")
                } else {
                    game.seed_text.clone()
                },
            ),
            ("ui-pause-stat-sea", offset(locale, world.sea_level as f32)),
            ("ui-pause-stat-temperature", offset(locale, world.temperature)),
            ("ui-pause-stat-humidity", offset(locale, world.humidity)),
        ]
        .into_iter()
        .chain((!generation.flat()).then(|| ("ui-pause-stat-biome", format!("{}×", world.biome))))
        .chain(
            generation
                .is_island()
                .then(|| {
                    [
                        ("ui-option-island-ew", generation.island[0].to_string()),
                        ("ui-option-island-ns", generation.island[1].to_string()),
                    ]
                })
                .into_iter()
                .flatten(),
        )
        .chain(
            generation
                .flat()
                .then(|| {
                    [
                        ("ui-option-level", generation.terrain_level.to_string()),
                        (
                            "ui-option-roughness",
                            format!("{:.0}%", generation.shore * 100.),
                        ),
                        (
                            "ui-option-surface",
                            block_name(locale, generation.terrain_block),
                        ),
                        (
                            "ui-option-ocean",
                            block_name(locale, generation.ocean_block),
                        ),
                    ]
                })
                .into_iter()
                .flatten(),
        )
        .chain(world.changing_seasons.then(|| {
            (
                "ui-pause-stat-year",
                message(locale, "ui-pause-days", world.year_days.to_string()),
            )
        }))
        .chain([
            ("ui-pause-stat-season", season),
            ("ui-pause-stat-designs", "0/1,024".into()),
            (
                "ui-pause-stat-version",
                if version.is_empty() {
                    locale.text("ui-pause-early-version")
                } else {
                    version.to_owned()
                },
            ),
        ]),
    );
    let location = if mode == Mode::Creative {
        summary.position.map_or_else(
            || locale.text("ui-pause-unrecorded"),
            |[x, y, z]| {
                let mut args = FluentArgs::new();
                args.set("horizontal", format!("{x:.0}, {z:.0}"));
                args.set("altitude", format!("{y:.0}"));
                locale.format("ui-pause-position", Some(&args))
            },
        )
    } else {
        message(
            locale,
            "ui-pause-position-unavailable",
            locale.mode_name(mode),
        )
    };
    let times = |value| message(locale, "ui-pause-times", count(value));
    section(
        p,
        locale,
        "ui-pause-player-statistics",
        [
            ("ui-pause-stat-name", game.player_name.clone()),
            (
                "ui-pause-stat-sex",
                locale.text(if game.player_female {
                    "ui-vitals-female"
                } else {
                    "ui-vitals-male"
                }),
            ),
            (
                "ui-pause-stat-first-spawn",
                elapsed(s.first_spawn, "ui-pause-days-ago"),
            ),
            (
                "ui-pause-stat-alive",
                elapsed(s.last_spawn, "ui-pause-days"),
            ),
            ("ui-pause-stat-respawns", times(s.respawns)),
            (
                "ui-pause-stat-level",
                message(locale, "ui-pause-level", count(s.highest_level as u64)),
            ),
            ("ui-pause-stat-location", location),
        ],
    );
    if version <= "1.29" {
        p.spawn((
            label(&locale.text("ui-pause-old-world"), 17.),
            TextLayout::justify(Justify::Center),
            TextColor(LABEL_COLOR),
            Node {
                flex_shrink: 0.,
                margin: UiRect::axes(Val::Px(20.), Val::Px(10.)),
                ..default()
            },
        ));
        return;
    }
    let hits = |hits, attacks| {
        format!(
            "{} ({:.0}%)",
            count(hits),
            percent(hits as f64, attacks as f64)
        )
    };
    section(
        p,
        locale,
        "ui-pause-combat-statistics",
        [
            ("ui-pause-stat-player-kills", count(s.player_kills)),
            ("ui-pause-stat-land-kills", count(s.land_kills)),
            ("ui-pause-stat-water-kills", count(s.water_kills)),
            ("ui-pause-stat-air-kills", count(s.air_kills)),
            ("ui-pause-stat-melee-attacks", count(summary.melee_attacks)),
            (
                "ui-pause-stat-melee-hits",
                hits(summary.melee_hits, summary.melee_attacks),
            ),
            (
                "ui-pause-stat-ranged-attacks",
                count(summary.ranged.attacks),
            ),
            (
                "ui-pause-stat-ranged-hits",
                hits(summary.ranged.hits, summary.ranged.attacks),
            ),
            ("ui-pause-stat-hits-received", count(s.hits_received)),
        ],
    );
    section(
        p,
        locale,
        "ui-pause-work-statistics",
        [
            ("ui-pause-stat-dug", count(s.blocks_dug)),
            ("ui-pause-stat-placed", count(s.blocks_placed)),
            ("ui-pause-stat-interacted", count(s.blocks_interacted)),
            ("ui-pause-stat-crafted", count(s.items_crafted)),
            ("ui-pause-stat-furniture", count(0)),
        ],
    );
    let traveled = |meters| format!("{} ({:.1}%)", distance(meters), percent(meters, s.distance));
    let altitude = |index: usize| {
        s.altitude.map_or_else(
            || locale.text("ui-pause-unrecorded"),
            |bounds| distance(f64::from(bounds[index])),
        )
    };
    section(
        p,
        locale,
        "ui-pause-movement-statistics",
        [
            ("ui-pause-stat-distance", distance(s.distance)),
            ("ui-pause-stat-walked", traveled(s.walked)),
            ("ui-pause-stat-fallen", traveled(s.fallen)),
            ("ui-pause-stat-climbed", traveled(s.climbed)),
            ("ui-pause-stat-flown", traveled(s.flown)),
            ("ui-pause-stat-swum", traveled(s.swum)),
            ("ui-pause-stat-ridden", traveled(s.ridden)),
            ("ui-pause-stat-lowest", altitude(0)),
            ("ui-pause-stat-highest", altitude(1)),
            ("ui-pause-stat-dive", format!("{:.1} m", s.deepest_dive)),
            ("ui-pause-stat-jumps", count(s.jumps)),
        ],
    );
    section(
        p,
        locale,
        "ui-pause-body-statistics",
        [
            (
                "ui-pause-stat-health-lost",
                format!("{}%", count((summary.health_lost * 100.).round() as u64)),
            ),
            (
                "ui-pause-stat-food",
                message(locale, "ui-pause-items", count(summary.food.eaten)),
            ),
            ("ui-pause-stat-sleeps", times(summary.sleep.went)),
            (
                "ui-pause-stat-time-slept",
                message(locale, "ui-pause-days", days(summary.sleep.slept)),
            ),
            ("ui-pause-stat-sickness", times(summary.food.sick)),
            ("ui-pause-stat-puke", times(summary.food.puked)),
            ("ui-pause-stat-flu", times(0)),
        ],
    );
    section(
        p,
        locale,
        "ui-pause-other-statistics",
        [
            ("ui-pause-stat-lightning", times(summary.lightning_strikes)),
            (
                "ui-pause-stat-easiest",
                locale.mode_name(s.easiest_mode.unwrap_or(mode)),
            ),
        ],
    );
    if !deaths.is_empty() {
        heading(p, &locale.text("ui-pause-deaths"));
        for death in deaths {
            row(
                p,
                locale,
                &message(
                    locale,
                    "ui-pause-death-day",
                    format!("{:.0}", death.day.floor() + 1.),
                ),
                &sc_i18n::i18n::death_cause(locale, &death.cause),
            );
        }
    }
}

pub(super) fn setup(commands: &mut Commands) {
    let menu = commands
        .spawn((
            sc_client::bridge::WorldScoped,
            Menu,
            PauseMenu,
            Motion::dialog(),
            GlobalZIndex(50),
            Visibility::Hidden,
            screen_root(),
        ))
        .with_children(|p| {
            p.spawn(Node {
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                padding: UiRect::axes(Val::Px(50.), Val::Px(10.)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(10.),
                ..default()
            })
            .with_children(|p| {
                p.spawn(frontend::dialog_frame(Node {
                    flex_grow: 1.,
                    flex_basis: Val::Px(0.),
                    min_height: Val::Px(0.),
                    ..default()
                }))
                .with_children(|p| {
                    let scroll = frontend::scroll_area_with_padding(
                        p,
                        UiRect::axes(Val::Px(9.), Val::Px(5.)),
                        |_| {},
                    );
                    p.commands()
                        .entity(scroll)
                        .insert((PauseScroll, ScrollArea));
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
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(16.),
                    row_gap: Val::Px(8.),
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
                            frontend::button(160., 60., frontend::ButtonStyle::Neutral),
                        ))
                        .with_children(|p| frontend::label(p, key, 24.))
                        .observe(activate);
                    }
                });
            });
        })
        .id();
    commands.spawn((
        sc_client::bridge::WorldScoped,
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

fn update(
    mut commands: Commands,
    game: Res<Session>,
    locale: Res<I18n>,
    mut client: ResMut<Client>,
    mut scroll: Single<(Entity, &mut ScrollPosition), With<PauseScroll>>,
    mut status: Single<(&mut Text, &mut Node), With<ConnectionStatus>>,
    mut previous: Local<Option<(Entity, bool, bool, usize)>>,
) {
    if !game.started || !matches!(game.page, Page::Pause | Page::Settings) {
        *previous = None;
        return;
    }
    if previous.is_none_or(|(entity, connected, _, _)| entity != scroll.0 || (!connected && client.connected)) {
        client.load_pause_statistics();
        scroll.1.y = 0.;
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
    let state = (
        scroll.0,
        client.connected,
        client.pause_statistics.is_some(),
        client.pause_deaths.len(),
    );
    if *previous == Some(state) && !locale.is_changed() {
        return;
    }
    *previous = Some(state);
    commands
        .entity(scroll.0)
        .despawn_children()
        .with_children(|p| {
            if let Some(summary) = &client.pause_statistics {
                statistics(p, &game, &locale, summary, &client.pause_deaths);
            } else {
                heading(
                    p,
                    &locale.text(if client.connected {
                        "ui-pause-loading"
                    } else {
                        "ui-pause-unavailable"
                    }),
                );
            }
        });
}
