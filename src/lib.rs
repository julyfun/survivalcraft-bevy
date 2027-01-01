//! Shared game runtime and client entry points.
#![cfg_attr(
    not(feature = "client"),
    allow(dead_code, reason = "Shared authority types also serve the client")
)]

#[allow(unused_imports)]
use sc_core::*;
#[allow(unused_imports)]
use sc_world::*;
#[allow(unused_imports)]
use sc_sim::*;
#[allow(unused_imports)]
use sc_server::*;
#[cfg(feature = "client")]
#[allow(unused_imports)]
use sc_audio::*;
#[cfg(feature = "client")]
#[allow(unused_imports)]
use sc_i18n::*;
#[cfg(feature = "client")]
#[allow(unused_imports)]
use sc_client::*;
#[cfg(feature = "client")]
#[allow(unused_imports)]
use sc_render::*;
#[cfg(feature = "client")]
#[allow(unused_imports)]
use sc_ui_hud::*;
#[cfg(feature = "client")]
#[allow(unused_imports)]
use sc_ui_menu::*;
#[cfg(any(feature = "validation", all(test, feature = "client")))]
#[allow(unused_imports)]
use sc_validation::*;

#[cfg(feature = "client")]
mod client_presentation;
mod plugins;
#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
mod web_preview;
#[cfg(feature = "server")]
pub fn run_server() -> Result<(), Box<dyn std::error::Error>> {
    plugins::register();
    dedicated::run_cli()
}
#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub use render::web_mesh::build as build_terrain_mesh;
#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub use sc_transport::web_socket::receive_pong as receive_web_pong;
#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub use web_preview::{
    cycle_local, local_input, local_save, local_tick_ms, start as start_web_preview, start_local,
};
#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub use world_menu::web::{
    describe as describe_web_world, prepare as prepare_web_world_edit,
    properties as web_world_properties,
};

// Keep test markers separate so Clippy recognizes the test-only lint exceptions.
#[cfg(test)]
#[cfg(feature = "client")]
mod acceptance;
#[cfg(test)]
#[cfg(feature = "client")]
mod integration_tests;
#[cfg(all(feature = "client", feature = "validation"))]
mod validation_runner;
#[cfg(all(target_os = "android", feature = "android-profile"))]
mod android_profile;
#[cfg(feature = "client")]
mod world_session;

#[cfg(all(
    feature = "client",
    not(all(target_arch = "wasm32", feature = "web-preview"))
))]
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
#[cfg(feature = "client")]
use bevy::{
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    prelude::*,
};
#[cfg(feature = "client")]
mod client_args;



#[cfg(all(feature = "client", target_os = "android"))]
#[bevy::prelude::bevy_main]
fn main() {
    if let Err(error) = run_client() {
        panic!("Android client startup failed: {error}");
    }
}

#[cfg(feature = "client")]
pub(crate) const PRESENT_MODE_VALUES: &str = "auto|auto-vsync|auto-no-vsync|fifo|mailbox|immediate";

#[cfg(feature = "client")]
pub(crate) fn parse_present_mode(raw: &str) -> Result<bevy::window::PresentMode, String> {
    use bevy::window::PresentMode;
    match raw.to_ascii_lowercase().as_str() {
        "auto" | "auto-vsync" => Ok(PresentMode::AutoVsync),
        "auto-no-vsync" => Ok(PresentMode::AutoNoVsync),
        "fifo" => Ok(PresentMode::Fifo),
        "mailbox" => Ok(PresentMode::Mailbox),
        "immediate" => Ok(PresentMode::Immediate),
        other => Err(format!(
            "Unknown present mode '{other}' (expected {PRESENT_MODE_VALUES})"
        )),
    }
}

#[cfg(feature = "client")]
fn validate_presentation() -> Result<(), &'static str> {
    crafting_ui::validate_metadata()?;
    item_lighting::validate_metadata()?;
    item_models::validate_metadata()?;
    vertex_light::validate_metadata()
}

#[cfg(feature = "client")]
fn init_task_pools() -> bevy::app::TaskPoolPlugin {
    let mut task_pools = bevy::app::TaskPoolPlugin::default();
    if cfg!(target_os = "android") {
        // Transform propagation can run inline with one compute worker.
        task_pools.task_pool_options.compute.max_threads = 1;
    } else if !cfg!(target_arch = "wasm32") {
        // Keep multi-core headroom for simulation while avoiding 60+ idle threads.
        task_pools.task_pool_options.compute.max_threads = 4;
        task_pools.task_pool_options.async_compute.max_threads = 2;
        task_pools.task_pool_options.io.max_threads = 2;
    }
    task_pools.task_pool_options.create_default_pools();
    task_pools
}

#[cfg(feature = "client")]
pub fn run_client() -> Result<(), Box<dyn std::error::Error>> {
    plugins::register();
    sc_world::validate_authority()?;
    validate_presentation()?;
    #[cfg(feature = "validation")]
    if !std::env::args().any(|arg| arg == "--protocol") {
        return validation_runner::run_game();
    }
    run_game()
}

#[cfg(feature = "client")]
fn run_game() -> Result<(), Box<dyn std::error::Error>> {
    let mut cli = client_args::ClientArgs::new();
    let mut protocol_demo = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if cli.consume(&arg, &mut args)? {
            continue;
        }
        match arg.as_str() {
            "--protocol" => protocol_demo = true,
            "--help" | "-h" => {
                println!(
                    "survivalcraft-bevy [--play] [--protocol] [--creative] [--flat] [--seed UINT] [--mode MODE] [--world DIRECTORY] [--load-save FILE] [--save-dir DIRECTORY] [--assets DIRECTORY] [--asset-pack DIRECTORY] [--locale CODE] [--ui-scale SCALE] [--present-mode {PRESENT_MODE_VALUES}]\n  --world-name NAME  --adventure-respawn true|false  --survival-mechanics true|false  --friendly-fire true|false\n  --server ADDRESS [--admin-password PW | --admin-password-file PATH] | --host ADDRESS | --connect ADDRESS [--name NAME] [--server-ticks N]\n  --no-natural-spawns  --precache-item-icons"
                );
                return Ok(());
            }
            other => return Err(format!("Unknown argument: {other}").into()),
        }
    }
    #[cfg(all(target_os = "android", feature = "android-profile"))]
    let profile = {
        let profile = android_profile::Settings::load()?;
        cli.load_save = Some(profile.save.clone());
        cli.play = true;
        profile
    };
    let range_dir = if protocol_demo {
        if cli.source.is_some()
            || cli.load_save.is_some()
            || cli.connect_address.is_some()
            || cli.creative
            || cli.rules.mode.is_some()
        {
            return Err("--protocol requires a fresh survival world".into());
        }
        cli.flat = true;
        cli.play = true;
        cli.disable_natural_spawning = true;
        Some(tempfile::tempdir()?)
    } else {
        None
    };
    cli.validate()?;
    #[cfg(not(target_arch = "wasm32"))]
    let server_address = std::mem::take(&mut cli.admin).for_server(cli.server_address)?;
    let assets = cli.assets()?;
    let (config_root, save_root) = cli.directories()?;
    let mut catalog = catalog::Catalog::load(&assets)?;
    let client_options = cli.options(&config_root)?;
    let ui_scale = cli.ui_scale.unwrap_or_else(|| client_options.ui_scale());
    let make_core = || -> Result<_, String> {
        let root = range_dir.as_ref().map_or(save_root.as_path(), |dir| dir.path());
        let (mut core, lease) = cli.open_world(&assets, root, None)?;
        if protocol_demo {
            core.start_protocol_range()?;
        }
        Ok((core, lease))
    };
    #[cfg(not(target_arch = "wasm32"))]
    if let Some((address, admin)) = server_address {
        if cli.lobby() {
            let save = save_root.join("dedicated.server.json");
            dedicated::run_lobby(
                save,
                address,
                catalog,
                !cli.disable_natural_spawning,
                cli.server_ticks,
                admin,
            )?;
            return Ok(());
        }
        let (core, lease) = make_core()?;
        dedicated::run_world(core, lease, address, cli.server_ticks, admin)?;
        return Ok(());
    }
    clothing_view::geometry()?;
    hit_particles::font()?;
    vitals_ui::temperature_regions()?;
    let blast_sounds = blast_view::SoundChoices::load(&assets)?;
    let task_pools = init_task_pools();
    let (connection, welcome) = if cli.connect_address.is_some() {
        (client::Client::dormant(), client::Welcome::menu())
    } else if cli.play || cli.source.is_some() || cli.load_save.is_some() || cli.host_address.is_some() {
        let (core, lease) = make_core()?;
        let (host, io, resume, local_mods) =
            sc_server::server::start_local_with_lock(core, cli.host_address, lease, &Default::default())?;
        client::Client::connect_local(host, io, None, resume, local_mods)?
    } else {
        (client::Client::dormant(), client::Welcome::menu())
    };
    let language_preference = config_root.join("client-settings.json");
    let mut locale = crate::plugins::locale(cli.locale.as_deref(), Some(&language_preference))?;
    let mod_assets = asset_pack::ModAssetRoots::default();
    if connection.connected {
        world_session::apply_welcome_mods(
            &mut catalog,
            Some(&mod_assets),
            Some(&mut locale),
            &welcome,
        )?;
    }
    let mut game = Session::from_welcome(&welcome);
    game.allow_intro = !protocol_demo
        && connection.connected
        && cli.connect_address.is_none()
        && cli.source.is_none();
    #[cfg(all(target_os = "android", feature = "android-profile"))]
    {
        game.sound = false;
        game.allow_intro = false;
    }
    let world = welcome.replica(&catalog);
    let player = Player {
        yaw: welcome.you.yaw,
        pitch: welcome.you.pitch,
        ..default()
    };
    let position = Vec3::from_array(welcome.you.position);
    if cli.play && connection.connected {
        game.resume();
    }
    let resource_packs =
        asset_pack::ResourcePacks::discover(&assets, cli.presentation_pack, &save_root, &client_options)?;
    let mut browser = world_menu::Browser::new(save_root, cli.host_address);
    if let Some(address) = cli.connect_address {
        game.page = Page::Worlds;
        browser.connect(address, cli.player_name)?;
    }
    if connection.connected {
        browser.begin_entry(&mut game);
    }
    let resolution: bevy::window::WindowResolution = (1180, 720).into();
    let mut app = App::new();
    #[cfg(not(target_arch = "wasm32"))]
    asset_pack::install_with_mods(
        &mut app,
        assets.clone(),
        resource_packs.active.clone(),
        mod_assets.clone(),
    )?;
    app.insert_resource(resource_packs)
        .insert_resource(mod_assets)
        .insert_resource(world_ready::Diagnostics(false))
        .insert_resource(locale)
        .insert_resource(ui_layout::Settings::new(ui_scale))
        .insert_resource(browser)
        .insert_resource(connection)
        .insert_resource(game)
        .insert_resource(item_icons::Precache(cli.precache_icons))
        .insert_resource(world)
        .insert_resource(catalog)
        .insert_resource(blast_sounds)
        .insert_resource(InitialView(position, Some(player)))
        .add_plugins(
            DefaultPlugins
                .set(task_pools)
                .set(AssetPlugin {
                    file_path: assets.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: ui::APP_TITLE.into(),
                        resolution,
                        #[cfg(all(target_os = "android", feature = "android-profile"))]
                        present_mode: cli.present_mode.unwrap_or(profile.present),
                        #[cfg(not(all(target_os = "android", feature = "android-profile")))]
                        present_mode: cli.present_mode
                            .unwrap_or_else(|| client_options.present_mode()),
                        #[cfg(all(target_os = "android", feature = "android-profile"))]
                        desired_maximum_frame_latency: Some(profile.latency),
                        ..default()
                    }),
                    ..default()
                })
                .set(client_presentation::render_plugin())
                .set(ImagePlugin::default_nearest()),
        )
        .insert_resource(client_options);
    client_presentation::install(
        &mut app,
        false,
        sc_client::chat::ChatLog::with_storage(config_root.join("chat")),
    )?;
    #[cfg(all(target_os = "android", feature = "android-profile"))]
    profile.install(&mut app);
    #[cfg(target_os = "android")]
    {
        use bevy::ecs::schedule::{Schedules, SingleThreadedExecutor};
        for sub_app in app.sub_apps_mut().iter_mut() {
            for (_, schedule) in sub_app.world_mut().resource_mut::<Schedules>().iter_mut() {
                schedule.set_executor(SingleThreadedExecutor::new());
            }
        }
    }
    app.run();
    Ok(())
}
// Acceptance courses may issue one ordinary use input once replicated terrain is ready.
// This still goes through ClientIo, observed targets and the production authority raycast.
#[cfg(feature = "client")]
fn course_interaction(
    mut course: ResMut<CourseInteraction>,
    game: Res<Session>,
    mut client: ResMut<client::Client>,
) {
    if course.pending
        && game.playing
        && (if course.body_fire {
            client.input.target.is_none() && client.creatures.iter().any(|c| c.id == 900)
        } else {
            client.input.target.as_ref().is_some_and(|t| {
                if course.campfire {
                    t.value & 1023 == 209
                } else if course.fire {
                    t.value & 1023 == 9
                } else {
                    matches!(t.value & 1023, 45 | 27 | 64 | 65)
                }
            })
        })
    {
        client.input.use_item = true;
        course.pending = false;
    }
}

#[cfg(feature = "client")]
#[derive(Component)]
pub(crate) struct UiCamera;

#[cfg(feature = "client")]
pub(crate) fn spawn_world_camera(commands: &mut Commands, position: Vec3, body: Player) {
    let rotation = Quat::from_euler(EulerRot::YXZ, body.yaw, body.pitch, 0.);
    commands.spawn((
        body,
        Camera3d::default(),
        Camera {
            output_mode: bevy::camera::CameraOutputMode::Skip,
            ..default()
        },
        Msaa::Off,
        bevy::light::cluster::ClusterConfig::Single,
        Visibility::Visible,
        Tonemapping::None,
        DebandDither::Disabled,
        first_person::world_projection(),
        Transform::from_translation(position).with_rotation(rotation),
        bevy::camera::visibility::RenderLayers::layer(0).with(sc_render::reflection::WATER_LAYER),
        DistanceFog {
            color: Color::srgb(0.46, 0.68, 0.91),
            falloff: FogFalloff::Linear {
                start: 41.,
                end: 67.,
            },
            ..default()
        },
    ));
    commands.spawn((
        Sun,
        DirectionalLight {
            illuminance: 8000.,
            shadow_maps_enabled: false,
            shadow_depth_bias: 0.04,
            shadow_normal_bias: 1.4,
            ..default()
        },
        bevy::light::CascadeShadowConfigBuilder {
            num_cascades: 2,
            minimum_distance: 0.2,
            first_cascade_far_bound: 18.0,
            maximum_distance: 72.0,
            overlap_proportion: 0.2,
        }
        .build(),
        bevy::camera::visibility::RenderLayers::layer(0)
            .with(sc_render::first_person::LAYER),
        Transform::default(),
    ));
}

#[cfg(feature = "client")]
fn setup(
    mut commands: Commands,
    mut view: ResMut<InitialView>,
    game: Option<Res<Session>>,
    mut exit: MessageWriter<AppExit>,
) {
    if view.1.is_none() {
        error!("Initial player view is missing");
        exit.write(AppExit::error());
        return;
    }
    let started = game.is_some_and(|game| game.started);
    commands.spawn((
        UiCamera,
        Camera2d,
        Camera {
            order: 2,
            clear_color: if started {
                ClearColorConfig::None
            } else {
                ClearColorConfig::Default
            },
            ..default()
        },
        Msaa::Off,
        bevy::camera::visibility::RenderLayers::none(),
        IsDefaultUiCamera,
    ));
    if started && let Some(body) = view.1.take() {
        spawn_world_camera(&mut commands, view.0, body);
    }
}
#[cfg(feature = "client")]
fn release_unfocused_controls(
    #[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))] window: Single<
        &Window,
        With<PrimaryWindow>,
    >,
    capture: Res<CaptureWindow>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut motion: ResMut<AccumulatedMouseMotion>,
    mut scroll: ResMut<AccumulatedMouseScroll>,
    mut client: ResMut<client::Client>,
) {
    #[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
    let focused = window.focused;
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    let focused = sc_transport::web_socket::canvas_focused();
    if focused || capture.0 {
        return;
    }
    keys.reset_all();
    mouse.reset_all();
    motion.delta = Vec2::ZERO;
    scroll.delta = Vec2::ZERO;
    client.dig_pressed = false;
    // On desktop keep the player active on the server; on mobile pause immediately.
    let input = &mut client.input;
    *input = protocol::Input {
        active: if cfg!(any(target_os = "android", target_os = "ios")) {
            false
        } else {
            input.active
        },
        yaw: input.yaw,
        pitch: input.pitch,
        selected: input.selected,
        prediction_frame: input.prediction_frame,
        cancel_aim: true,
        ..default()
    };
}

#[cfg(feature = "client")]
fn input(
    keys: Res<ButtonInput<KeyCode>>,
    options: Res<client_options::Options>,
    mut client: ResMut<client::Client>,
    mut game: ResMut<Session>,
    mut dialog: ResMut<creative_ui::CategoryDialog>,
    editor: Res<edit_ui::State>,
    chat: Res<sc_client::bridge::ChatInputState>,
) {
    let escape = keys.just_pressed(KeyCode::Escape);
    if editor.blocks() || chat.blocks() {
        return;
    }
    if game.page == Page::Stats {
        return;
    }
    if matches!(
        game.page,
        Page::Worlds
            | Page::NewWorld
            | Page::Properties
            | Page::WorldOptions
            | Page::BalanceWeapons
            | Page::CharacterManagement
            | Page::PlayerSetup
            | Page::Loading
    ) {
        return;
    }
    if dialog.open && escape {
        dialog.open = false;
        return;
    }
    let tapped = |action| options.keybindings.just_pressed(action, &keys);
    let equipment = tapped(keybindings::EQUIPMENT);
    if game.map_open && escape {
        game.map_open = false;
    } else if survival_hud::available(&game) && (equipment || tapped(keybindings::INVENTORY)) {
        game.inventory_panel(&mut client, equipment);
    } else if game.page == Page::Craft && escape {
        game.close_crafting(&mut client);
    } else if game.playing && escape {
        game.pause_world();
    } else if !game.playing
        && game.page == Page::Pause
        && client.connected
        && tapped(keybindings::RESUME)
    {
        game.resume_pause();
    }
}
#[cfg(all(
    feature = "client",
    not(all(target_arch = "wasm32", feature = "web-preview"))
))]
const GAMEPLAY_GRAB: CursorGrabMode = if cfg!(target_arch = "wasm32") {
    CursorGrabMode::None
} else if cfg!(target_os = "windows") {
    CursorGrabMode::Confined
} else {
    CursorGrabMode::Locked
};

#[cfg(feature = "client")]
#[allow(clippy::too_many_arguments)]
fn cursor(
    editor: Res<edit_ui::State>,
    chat: Res<sc_client::bridge::ChatInputState>,
    mut game: ResMut<Session>,
    #[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))] mut window: Single<
        (&mut Window, &mut CursorOptions),
        With<PrimaryWindow>,
    >,
    capture: Res<CaptureWindow>,
    keys: Res<ButtonInput<KeyCode>>,
    options: Res<client_options::Options>,
    gesture: Res<inventory_ui::Gesture>,
) {
    #[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
    let focused = window.0.focused;
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    let focused = sc_transport::web_socket::canvas_focused();
    let playing = game.playing
        && !game.map_open
        && focused
        && !capture.0
        && !editor.open()
        && !chat.open
        && options.controls == client_options::Controls::Mouse
        && !survival_hud::pointer_requested(&game, &keys)
        && !gesture.mouse_active();
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    // Winit reapplies the grab mode on any CursorOptions change, including visibility.
    sc_transport::web_socket::request_pointer_capture(playing);
    #[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
    {
        let (window, cursor) = &mut *window;
        let lock = if playing {
            GAMEPLAY_GRAB
        } else {
            CursorGrabMode::None
        };
        if cursor.grab_mode != lock {
            if playing && cfg!(target_os = "windows") {
                let center = Vec2::new(window.width(), window.height()) * 0.5;
                window.set_cursor_position(Some(center));
            }
            cursor.grab_mode = lock;
        }
        if cursor.visible == playing {
            cursor.visible = !playing;
        }
    }
    game.just_entered = false;
}
#[cfg(feature = "client")]
fn sun(
    game: Res<Session>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut clear: ResMut<ClearColor>,
    mut fog: Single<&mut DistanceFog, With<Player>>,
) {
    if !game.started {
        clear.0 = client_presentation::MENU_CLEAR;
        return;
    }
    let day = game.environment.sky;
    ambient.brightness = 45. + 235. * day;
    let clear_sky = Vec3::new(0.035 + 0.425 * day, 0.05 + 0.63 * day, 0.105 + 0.805 * day);
    // Original overcast sky endpoint; the existing enhanced clear-sky palette
    // remains the baseline until the complete directional sky dome is implemented.
    let rgb = clear_sky.lerp(Vec3::new(0.65, 0.68, 0.7) * day, game.weather.precipitation);
    let sky = Color::srgb(rgb.x, rgb.y, rgb.z);
    clear.0 = sky;
    fog.color = sky;
}

#[cfg(test)]
#[cfg(feature = "client")]
#[test]
fn missing_initial_view_exits_before_spawning_a_partial_scene() {
    let mut app = App::new();
    app.insert_resource(InitialView(Vec3::ZERO, None))
        .add_systems(Startup, setup);
    app.update();
    assert!(matches!(app.should_exit(), Some(AppExit::Error(_))));
    assert_eq!(
        app.world_mut()
            .query::<&Camera3d>()
            .iter(app.world())
            .count(),
        0
    );
    assert_eq!(app.world_mut().query::<&Sun>().iter(app.world()).count(), 0);
}

#[cfg(test)]
#[cfg(feature = "client")]
#[test]
fn home_startup_spawns_only_2d_ui_camera_until_world_starts() {
    let mut app = App::new();
    app.insert_resource(InitialView(Vec3::ZERO, Some(Player::default())))
        .insert_resource(Session::from_welcome(&client::Welcome::menu()))
        .add_systems(Startup, setup);
    app.update();
    let world = app.world_mut();
    assert_eq!(world.query::<&UiCamera>().iter(world).count(), 1);
    assert_eq!(world.query::<&Camera3d>().iter(world).count(), 0);
    assert_eq!(world.query::<&Sun>().iter(world).count(), 0);
}
