//! Bevy presentation and input shared by the desktop and browser clients.
use super::*;
use bevy::ui_render::prelude::UiMaterialPlugin;

pub(super) const MENU_CLEAR: Color = Color::srgb_u8(24, 32, 42);

pub(super) fn render_plugin() -> bevy::render::RenderPlugin {
    use bevy::render::settings::{MemoryHints, WgpuSettings};
    bevy::render::RenderPlugin {
        render_creation: WgpuSettings {
            memory_hints: MemoryHints::MemoryUsage,
            ..default()
        }
        .into(),
        ..default()
    }
}

pub(crate) use sc_client::bridge::{PresentationStage, world_active};

fn needs_world_setup(game: Res<Session>, stage: Res<PresentationStage>) -> bool {
    game.started && !stage.world_ready
}

fn sync_world_menu_bridge(
    mut game: ResMut<Session>,
    mut browser: ResMut<world_menu::Browser>,
    mut pending: ResMut<bridge::PendingWorldMenuRequest>,
    mut portrait: ResMut<bridge::PortraitPreview>,
) {
    if let Some(req) = pending.0.take() {
        match req {
            bridge::WorldMenuRequest::Open => browser.open(&mut game),
            bridge::WorldMenuRequest::Refresh => browser.request = Some(world_menu::Request::Refresh),
            bridge::WorldMenuRequest::QuitToHome => browser.request = Some(world_menu::Request::QuitToHome),
        }
    }
    portrait.skin_open = browser
        .player_setup
        .as_ref()
        .is_some_and(|setup| setup.skin_open);
}

fn sync_resource_packs(
    options: Res<client_options::Options>,
    packs: Res<asset_pack::ResourcePacks>,
    assets: Res<AssetServer>,
    mut atlas: Option<ResMut<world_texture::WorldAtlas>>,
) {
    if !options.is_changed() && !packs.is_changed() {
        return;
    }
    if let Some(paths) = packs.sync(&options) {
        let mut defer_atlas = false;
        if paths.iter().any(|p| p == "imported/Textures/Blocks.png")
            && let Some(atlas) = atlas.as_mut()
        {
            // Keep WorldAtlas change detection tied to the loaded image, and serialize reloads.
            atlas.bypass_change_detection().request_reload(&assets);
            defer_atlas = true;
        }
        for path in paths {
            if defer_atlas && path == "imported/Textures/Blocks.png" {
                continue;
            }
            assets.reload(path);
        }
    }
}

fn sync_client_bridge(world: &mut World) {
    let reset = world
        .get_resource_mut::<bridge::DirtyLandscape>()
        .is_some_and(|mut dirty| std::mem::take(&mut dirty.reset));
    if reset && world.contains_resource::<render::Landscape>() {
        world.resource_scope(|world, mut landscape: Mut<render::Landscape>| {
            let mut commands = world.commands();
            landscape.reset(&mut commands);
        });
        world.flush();
    }
    let pending = world
        .get_resource_mut::<bridge::PendingReenter>()
        .and_then(|mut r| r.0.take());
    if let Some((new_client, welcome, resume_playing)) = pending {
        let resume_playing = resume_playing && world.resource::<Session>().page == Page::Pause;
        world_session::reenter(world, new_client, welcome, resume_playing);
    }
}

fn needs_inventory_setup(game: Res<Session>, stage: Res<PresentationStage>) -> bool {
    stage.world_ready && !stage.inventory_ready && (game.page.inventory_open() || game.clothing_open)
}

fn inventory_active(
    game: Res<Session>,
    stage: Res<PresentationStage>,
    player: Query<(), With<Player>>,
) -> bool {
    stage.inventory_ready && game.started && stage.world_ready && !player.is_empty()
}

fn mark_world_ready(mut stage: ResMut<PresentationStage>) {
    stage.world_ready = true;
}

fn mark_inventory_ready(mut stage: ResMut<PresentationStage>) {
    stage.inventory_ready = true;
}

#[allow(clippy::too_many_arguments)]
fn sync_world_camera(
    mut commands: Commands,
    game: Res<Session>,
    mut view: ResMut<InitialView>,
    mut clear: ResMut<ClearColor>,
    players: Query<Entity, With<Player>>,
    suns: Query<Entity, With<Sun>>,
    mut ui_cameras: Query<&mut Camera, With<UiCamera>>,
) {
    if game.started {
        if players.is_empty() {
            let body = view.1.take().unwrap_or_default();
            spawn_world_camera(&mut commands, view.0, body);
        }
        for mut camera in &mut ui_cameras {
            camera.clear_color = ClearColorConfig::None;
        }
    } else {
        for entity in &players {
            commands.entity(entity).despawn();
        }
        for entity in &suns {
            commands.entity(entity).despawn();
        }
        clear.0 = MENU_CLEAR;
        for mut camera in &mut ui_cameras {
            camera.clear_color = ClearColorConfig::Default;
        }
    }
}

fn clothing_view_active(
    game: Res<Session>,
    client: Res<client::Client>,
    display: Res<clothing_view::Presentation>,
) -> bool {
    game.started || client.connected || game.page == Page::PlayerSetup || display.is_open()
}

pub(super) fn install(
    app: &mut App,
    audits_enabled: bool,
    mut chat_log: sc_client::chat::ChatLog,
) -> Result<(), String> {
    let client = app.world().resource::<client::Client>();
    if client.connected {
        chat_log.bind(client.world_id, &client.chat_token);
    }
    app.insert_resource(chat_log);
    ui::layout_updates::install(app);
    #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
    {
        // Run short systems inline within each schedule. The render thread,
        // parallel queries and mesh jobs still run concurrently.
        use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel, Schedules, SingleThreadedExecutor};
        fn run_inline(world: &mut World, labels: impl IntoIterator<Item = InternedScheduleLabel>) {
            let mut schedules = world.resource_mut::<Schedules>();
            for label in labels {
                if let Some(schedule) = schedules.get_mut(label) {
                    schedule.set_executor(SingleThreadedExecutor::new());
                }
            }
        }
        run_inline(
            app.world_mut(),
            [PreUpdate.intern(), Update.intern(), PostUpdate.intern(), Last.intern()],
        );
        #[cfg(target_os = "windows")]
        if let Some(render) = app.get_sub_app_mut(bevy::render::RenderApp) {
            use bevy::core_pipeline::{Core2d, Core3d};
            use bevy::render::{Render, renderer::RenderGraph};
            run_inline(
                render.world_mut(),
                [Render.intern(), RenderGraph.intern(), Core2d.intern(), Core3d.intern()],
            );
        }
    }
    ui::frontend::install(app);
    ui::pause::install(app);
    ui::panel_motion::install(app);
    ui::touch_targets::install(app);
    ui::text_effects::install(app);
    app.insert_resource(bridge::WorldSessionHooks {
        enter: world_session::enter,
        clear: world_session::clear,
        reenter: world_session::reenter,
    })
    .init_resource::<bridge::DirtyLandscape>()
    .init_resource::<bridge::PendingReenter>()
    .init_resource::<bridge::PendingWorldMenuRequest>()
    .init_resource::<bridge::PortraitPreview>()
    .add_observer(world_menu::on_menu_action)
    .add_systems(Last, bridge::sleep_mix)
    .add_systems(
        Update,
        sync_world_menu_bridge.before(world_menu::lifecycle),
    )
    .add_systems(
        Update,
        sync_client_bridge.after(client::receive),
    );
    #[cfg(any(target_os = "android", target_os = "ios"))]
    app.init_resource::<MobileBackground>()
        .add_systems(Last, mobile_background_pause);
    #[cfg(any(target_os = "android", target_os = "ios", all(target_arch = "wasm32", feature = "web-preview")))]
    world_menu::text_dialog::install(app);
    app.add_systems(
        Update,
        (world_menu::lifecycle, world_menu::draw, world_menu::refresh)
            .chain()
            .before(client::receive)
            .before(input),
    )
    .add_systems(
        PostUpdate,
        (
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            world_menu::block_password_copy.before(bevy::text::apply_text_edits),
            messages_ui::apply_submit.after(bevy::text::apply_text_edits),
        ),
    )
    .add_systems(Last, messages_ui::clear_frame_flags)
    .add_systems(
        Update,
        (
            sync_resource_packs,
            item_icons::invalidate.run_if(|precache: Res<item_icons::Precache>| !precache.0),
        )
            .chain()
            .before(world_texture::loaded)
            .before(inventory_ui::menu_icons)
            .before(item_icons::request),
    )
    .add_systems(Update, world_menu::loading_progress.after(world_menu::draw))
    .add_systems(Update, inventory_ui::menu_icons.after(world_menu::draw));
    #[cfg(feature = "validation")]
    app.world_mut()
        .get_resource_or_insert_with(|| inventory_capture_ui::Recorder::new(false));
    app.world_mut()
        .get_resource_or_insert_with(|| block_debris_ui::Audit::new(false));
    app.world_mut()
        .get_resource_or_insert_with(|| miner_ui::Audit::new(false));
    app.world_mut()
        .get_resource_or_insert_with(|| material_audio_ui::Audit::new(false));
    app.world_mut()
        .get_resource_or_insert_with(|| footsteps_ui::Audit::new(false));
    app.world_mut()
        .get_resource_or_insert_with(|| ladder_ui::Audit::new(false));
    app.world_mut()
        .get_resource_or_insert_with(|| level_ui::Audit::new(false));
    app.world_mut()
        .get_resource_or_insert_with(|| behavior_ui::Audit::new(false));
    app.world_mut()
        .get_resource_or_insert_with(|| combat_ui::Audit::new(false));
    app.world_mut()
        .get_resource_or_insert_with(|| fear_ui::Audit::new(false));
    app.world_mut()
        .get_resource_or_insert_with(|| chase_ui::Audit::new(false));
    app.world_mut()
        .get_resource_or_insert_with(|| navigation_ui::Audit::new(false));
    app.world_mut()
        .get_resource_or_insert_with(|| quadruped_ui::Audit::new(false));
    app.world_mut()
        .get_resource_or_insert_with(|| death_ui::Audit::new(false));
    app.world_mut()
        .get_resource_or_insert_with(|| health_ui::Audit::new(false));
    app.world_mut()
        .get_resource_or_insert_with(|| metabolism_ui::Audit::new(false));
    app.world_mut()
        .get_resource_or_insert_with(|| vitals_ui::Audit::new(false));
    #[cfg(feature = "validation")]
    {
        app.world_mut()
            .get_resource_or_insert_with(|| calendar_ui::Audit::new(false));
        app.world_mut()
            .get_resource_or_insert_with(|| weather_ui::Audit::new(false, false));
    }
    app.world_mut()
        .get_resource_or_insert_with(|| weather_blend_ui::Audit::new(false));
    app.world_mut()
        .get_resource_or_insert_with(|| screen_overlays_ui::Audit::new(false, false));
    #[cfg(feature = "validation")]
    {
        app.world_mut()
            .get_resource_or_insert_with(|| world_fog_ui::Audit::new(false));
        app.world_mut()
            .get_resource_or_insert_with(|| air_fog_ui::Audit::new(false, false));
        app.world_mut()
            .get_resource_or_insert_with(|| liquid_fog_course::Audit::new(false));
    }
    app.world_mut()
        .get_resource_or_insert_with(|| water_view_ui::Audit::new(false, false, false));
    app.init_resource::<blast_view::SoundChoices>();
    animated_texture::install(app);
    performance_ui::gpu::install(app);
    item_icons::install(app);
    app.world_mut()
        .get_resource_or_insert_with(|| behavior_ui::CaptureInput(false));
    app.world_mut()
        .get_resource_or_insert_with(|| clothing_view::Presentation::audited(false));
    app.world_mut()
        .get_resource_or_insert_with(|| CaptureWindow(false));
    app.world_mut()
        .get_resource_or_insert_with(|| CourseInteraction {
            pending: false,
            fire: false,
            body_fire: false,
            campfire: false,
        });
    app.world_mut()
        .get_resource_or_insert_with(|| lightning_ui::Audit::new(false, false));
    app.world_mut()
        .get_resource_or_insert_with(|| sky_ui::Audit::new(false, false));
    app.world_mut()
        .get_resource_or_insert_with(|| stars_ui::Audit::new(false, false));
    app.insert_resource(throwable::Profiles::load()?)
        .insert_resource(projectiles::Profiles::load()?)
        .init_resource::<dropped::DropMeshes>()
        .init_resource::<blast_view::Presentation>()
        .init_resource::<burnt_view::Presentation>()
        .init_resource::<block_debris_view::Presentation>()
        .init_resource::<material_audio_view::Presentation>()
        .init_resource::<wildlife::Diagnostics>()
        .init_resource::<wildlife::AnimGraphs>()
        .init_resource::<kill_view::Presentation>()
        .init_resource::<shapeshift::Presentation>()
        .init_resource::<fireworks_view::Presentation>()
        .init_resource::<gun_smoke_view::Presentation>()
        .init_resource::<first_person::AimPose>()
        .init_resource::<vital_stats_ui::DialogState>()
        .init_resource::<health_view::DeathCamera>()
        .init_resource::<metabolism_view::Presentation>()
        .init_resource::<hit_value_view::Presentation>()
        .init_resource::<on_fire_view::Presentation>()
        .init_resource::<campfire_view::Presentation>()
        .init_resource::<moving_view::Presentation>()
        .init_resource::<thermometer_view::Presentation>()
        .init_resource::<weather_view::Presentation>()
        .init_resource::<weather_splash_view::Presentation>()
        .init_resource::<messages_ui::ChatComposer>()
        .init_resource::<bridge::ChatInputState>()
        .init_resource::<water_view_ui::Presentation>()
        .init_resource::<liquid_fog_ui::Presentation>()
        .init_resource::<air_fog_view::Presentation>()
        .init_resource::<creative_ui::CategoryDialog>()
        .init_resource::<world_fog_view::Models>()
        .insert_resource(ClearColor(MENU_CLEAR))
        .insert_resource(GlobalAmbientLight {
            color: Color::WHITE,
            brightness: 450.,
            ..default()
        })
        .add_plugins(bevy::input_focus::tab_navigation::TabNavigationPlugin)
        .add_plugins(MaterialPlugin::<air_fog_view::FogMaterial>::default())
        .add_plugins(render::install)
        .add_plugins(MaterialPlugin::<render::horizon::HorizonMaterial>::default())
        .add_plugins(world_ready::ReadyPlugin)
        .init_resource::<PresentationStage>()
        .init_resource::<inventory_skin::Images>()
        .init_resource::<inventory_ui::Gesture>()
        .init_resource::<inventory_ui::DragDiagnostics>()
        .add_systems(
            Update,
            world_texture::loaded.run_if(resource_exists::<world_texture::WorldAtlas>),
        )
        .add_systems(
            Update,
            animated_texture::update
                .after(world_texture::loaded)
                .after(client::receive)
                .run_if(world_active),
        )
        .init_resource::<performance_ui::Timing>()
        .add_plugins(bevy::diagnostic::FrameTimeDiagnosticsPlugin::default())
        .add_plugins(client_options::install)
        .add_plugins(sc_ui_menu::help_ui::install)
        .add_plugins(sc_ui_menu::recipaedia_ui::install)
        .add_plugins(sc_ui_menu::bestiary_ui::install)
        .add_systems(Startup, performance_ui::setup)
        .add_plugins(server_directory::ServerDirectory)
        .add_systems(First, performance_ui::begin)
        .add_systems(Last, performance_ui::end)
        .add_systems(
            PreUpdate,
            release_unfocused_controls.after(bevy::input::InputSystems),
        )
        .add_systems(
            Update,
            (performance_ui::update, performance_ui::draw)
                .chain()
                .after(ui_layout::update),
        )
        .add_plugins(MaterialPlugin::<sky_material::SkyMaterial>::default())
        .add_plugins(MaterialPlugin::<sky_material::SkyOverrideMaterial>::default())
        .add_observer(world_fog_view::ready)
        .init_resource::<sky::Override>()
        .init_resource::<sky_material::SkyOverrides>()
        .init_resource::<sc_render::camera_effects::CameraEffects>()
        .init_resource::<sc_render::reflection::PlanarReflection>()
        .add_plugins(sc_render::volumetric::VolumetricPlugin)
        .init_resource::<lightning_view::Override>()
        .add_plugins(MaterialPlugin::<clothing_view::ClothingMaterial>::default())
        .add_plugins(MaterialPlugin::<hit_value_view::FontMaterial>::default())
        .add_plugins(MaterialPlugin::<weather_splash_view::SplashMaterial>::default())
        .add_plugins(UiMaterialPlugin::<screen_overlays_ui::OverlayMaterial>::default())
        .add_plugins(UiMaterialPlugin::<water_view_ui::SplashMaterial>::default())
        .add_systems(
            Startup,
            (
                setup,
                sc_render::reflection::setup,
                ui::setup,
                item_icons::setup,
                native_fonts::setup,
                air_fog_view::setup,
            ),
        )
        .add_systems(
            Update,
            (
                sync_world_camera,
                ApplyDeferred,
                (
                    world_texture::setup.run_if(not(resource_exists::<world_texture::WorldAtlas>)),
                    ApplyDeferred,
                    (
                        (
                            render::setup.run_if(not(resource_exists::<render::Landscape>)),
                            ui::setup_world,
                            inventory_ui::setup_drag,
                            survival_hud::setup,
                            health_view::setup,
                            sleep_ui::setup,
                            time_controls::setup,
                            touch_controls::setup,
                            screen_overlays_ui::setup,
                            water_view_ui::setup,
                        ),
                        (
                            weather_blend_ui::setup,
                            messages_ui::setup,
                            lightning_view::setup,
                            lightning_ui::setup,
                            sky::setup,
                            sky_ui::setup,
                            stars_ui::setup,
                            weapon_view::setup,
                            edit_ui::setup,
                            weapon_ui::setup,
                            first_person::setup
                                .run_if(not(resource_exists::<first_person::MiningOverlay>)),
                        ),
                    ),
                    ApplyDeferred,
                    vitals_ui::setup,
                    mark_world_ready,
                )
                    .chain()
                    .run_if(needs_world_setup),
                intro::setup.run_if(resource_changed::<InitialView>.and_then(world_active)),
                ApplyDeferred,
                first_person::attach_camera.run_if(world_active),
                (
                    inventory_ui::setup,
                    chest_ui::setup,
                    clothing_ui::setup,
                    vital_stats_ui::setup,
                    mark_inventory_ready,
                )
                    .run_if(needs_inventory_setup),
                ApplyDeferred,
            )
                .chain()
                .after(world_menu::refresh)
                .before(client::receive)
                .before(input),
        )
        .add_systems(
            Update,
            value_bar_ui::update
                .after(inventory_ui::display)
                .after(world_menu::loading_progress),
        )
        .add_systems(
            Update,
            vital_stats_ui::button_styles
                .after(vital_stats_ui::update)
                .run_if(inventory_active),
        )
        .add_systems(
            Update,
            inventory_skin::update.after(vital_stats_ui::button_styles),
        )
        .add_systems(
            Update,
            ui_layout::update
                .after(client::receive)
                .before(inventory_ui::input),
        )
        .add_systems(Update, i18n::labels.after(input))
        .add_systems(
            Update,
            moving_view::update
                .after(render::stream)
                .after(client::receive)
                .run_if(world_active),
        )
        .add_systems(
            Update,
            native_fonts::apply
                .after(i18n::labels)
                .after(ui::refresh)
                .after(sc_ui_menu::world_menu::draw),
        )
        .add_systems(
            Update,
            lamp_view::update
                .after(render::stream)
                .run_if(world_active),
        )
        .add_systems(Update, ui::navigation.before(input))
        .add_systems(
            Update,
            messages_ui::input
                .after(client::receive)
                .before(ui::navigation)
                .before(input)
                .before(player_input::move_player)
                .before(time_controls::keyboard)
                .before(bridge::InputSet)
                .before(bridge::CursorSet)
                .before(client::send_input)
                .run_if(world_active),
        )
        .init_resource::<time_controls::MoreMenu>()
        .add_systems(
            Update,
            time_controls::update
                .after(messages_ui::input)
                .run_if(world_active),
        )
        .add_systems(
            Update,
            survival_hud::update
                .after(edit_ui::navigation)
                .before(i18n::labels)
                .run_if(world_active),
        )
        .init_resource::<touch_controls::State>()
        .add_systems(
            Update,
            (
                touch_controls::read.before(player_input::move_player),
                touch_controls::display.after(player_input::move_player),
            )
                .run_if(world_active),
        )
        .add_systems(
            Update,
            time_controls::keyboard
                .after(player_input::move_player)
                .before(client::send_input)
                .run_if(world_active),
        )
        .add_systems(
            Update,
            weapon_view::update
                .after(client::receive)
                .after(ui_layout::update)
                .after(player_input::move_player)
                .run_if(world_active),
        )
        .add_plugins(edit_ui::EditUiPlugin)
        .add_plugins(weapon_ui::WeaponUiPlugin)
        .add_systems(
            Update,
            (
                (
                    behavior_ui::capture_input,
                    (
                        walk_bob::restore,
                        client::receive,
                        item_icons::request,
                    )
                        .chain()
                        .run_if(world_active),
                    ui::buttons,
                    (
                        sleep_ui::close_panels.run_if(world_active),
                        (
                            vital_stats_ui::navigation,
                            creative_ui::mount,
                            creative_ui::update,
                            creative_ui::input,
                            inventory_ui::mount,
                            chest_ui::update,
                            clothing_ui::update,
                        )
                            .chain()
                            .run_if(inventory_active),
                        (inventory_ui::input, inventory_ui::display)
                            .chain()
                            .run_if(world_active),
                        (inventory_ui::crafting_labels, furnace_ui::update)
                            .chain()
                            .run_if(inventory_active),
                    )
                        .chain(),
                    input.in_set(bridge::InputSet),
                    intro::update.run_if(world_active),
                    (
                        player_input::move_player.after(wildlife::update),
                        course_interaction,
                    )
                    .chain()
                    .run_if(world_active),
                    inventory_ui::drag_feedback.run_if(world_active),
                    (client::send_input, client::avatars, walk_bob::apply)
                        .chain()
                        .run_if(world_active),
                    ui::refresh,
                )
                    .chain(),
                (
                    wildlife::bind_bones.before(wildlife::update),
                    wildlife::update,
                )
                    .after(client::receive)
                    .run_if(world_active),
                (clothing_view::update, clothing_view::animate)
                    .chain()
                    .after(walk_bob::apply)
                    .run_if(clothing_view_active),
                (
                    health_view::update,
                    first_person::update,
                    miner_ui::observe_gate,
                    material_audio_view::update,
                    hit_value_view::update,
                    metabolism_view::update,
                )
                    .chain()
                    .after(walk_bob::apply)
                    .run_if(world_active),
                dropped::update
                    .after(health_view::update)
                    .run_if(world_active),
                (
                    blast_view::update,
                    fire_atlas::update,
                    campfire_view::update,
                    on_fire_view::update,
                    burnt_view::update,
                    kill_view::update,
                    shapeshift::update.after(wildlife::update),
                    fireworks_view::update,
                    gun_smoke_view::update,
                    block_debris_view::update,
                    thermometer_view::update,
                    weather_view::update,
                    weather_splash_view::update,
                )
                    .chain()
                    .after(health_view::update)
                    .run_if(world_active),
                render::stream
                    .after(world_texture::loaded)
                    .after(weather_splash_view::update)
                    .run_if(world_active),
                (
                    sun,
                    liquid_fog_ui::update,
                    world_fog_view::sync,
                    render::horizon::update,
                    air_fog_view::update,
                    air_fog_view::fade_chunks,
                    sky::update,
                    lightning_view::update,
                )
                    .chain()
                    .after(render::stream)
                    .after(health_view::update)
                    .run_if(world_active),
                (
                    sleep_ui::update,
                    vital_stats_ui::update.run_if(inventory_active),
                    vitals_ui::update,
                    messages_ui::update,
                    screen_overlays_ui::update,
                    water_view_ui::update,
                )
                    .chain()
                    .after(ui::refresh)
                    .after(health_view::update)
                    .run_if(world_active),
                (
                    cursor.in_set(bridge::CursorSet),
                    client::checkpoint.run_if(world_active),
                )
                    .chain()
                    .after(ui::refresh)
                    .after(water_view_ui::update),
            ),
        );
    if audits_enabled {
        app.add_systems(
            Update,
            (
                (
                    vitals_ui::audit,
                    screen_overlays_ui::audit,
                    water_view_ui::audit,
                    block_debris_ui::audit,
                    miner_ui::audit,
                    material_audio_ui::audit,
                    footsteps_ui::audit,
                    ladder_ui::audit,
                    level_ui::audit,
                    metabolism_ui::audit,
                    health_ui::audit,
                    death_ui::audit,
                    quadruped_ui::audit,
                    navigation_ui::audit,
                    behavior_ui::audit,
                    (combat_ui::audit, fear_ui::audit, chase_ui::audit).chain(),
                )
                    .chain()
                    .after(course_interaction)
                    .after(wildlife::update)
                    .before(client::send_input)
                    .run_if(world_active),
                sky_ui::audit
                    .after(air_fog_view::update)
                    .before(sky::update)
                    .run_if(world_active),
                (
                    weather_blend_ui::audit,
                    sky_ui::world_audit,
                    (
                        lightning_ui::audit,
                        lightning_ui::world_audit,
                        stars_ui::audit,
                    ),
                    stars_ui::world_audit,
                )
                    .chain()
                    .after(water_view_ui::update)
                    .after(lightning_view::update)
                    .before(cursor)
                    .run_if(world_active),
            ),
        );
    }
    #[cfg(feature = "validation")]
    {
        app.init_resource::<client_options_capture::ReplayKeys>();
        if audits_enabled {
            app.add_systems(
                Update,
                (
                    (
                        liquid_fog_course::setup,
                        air_fog_ui::setup,
                        world_fog_ui::setup,
                    )
                        .before(mark_world_ready)
                        .run_if(needs_world_setup),
                    client_options_capture::keyboard.before(ui::navigation),
                    inventory_capture_ui::observe
                        .after(inventory_ui::drag_feedback)
                        .run_if(inventory_active),
                    (
                        calendar_ui::audit,
                        weather_ui::audit,
                        liquid_fog_course::audit,
                        air_fog_ui::audit,
                        air_fog_ui::world_audit,
                        world_fog_ui::audit,
                    )
                        .chain()
                        .before(cursor)
                        .run_if(world_active),
                ),
            );
        }
    }
    app.add_systems(
        PostUpdate,
        (
            sc_render::camera_effects::apply_camera_effects.before(first_person::sync_overlay_camera),
            sc_render::volumetric::sync.before(first_person::sync_overlay_camera),
            sc_render::reflection::sync
                .before(TransformSystems::Propagate)
                .before(bevy::camera::CameraUpdateSystems),
            first_person::sync_overlay_camera.before(bevy::camera::CameraUpdateSystems),
            (player_names::update, sign_view::update)
                .run_if(world_active)
                .after(bevy::text::load_font_assets_into_font_collection)
                .before(TransformSystems::Propagate),
        ),
    );
    crate::plugins::install_client(app);
    Ok(())
}

#[cfg(any(target_os = "android", target_os = "ios", test))]
#[derive(Resource, Default)]
struct MobileBackground {
    lifecycle_suspended: bool,
    window_unfocused: bool,
    paused: bool,
    paused_audio: Vec<Entity>,
}

#[cfg(any(target_os = "android", target_os = "ios", test))]
type BackgroundAudio<'a> = (
    Entity,
    Option<&'a mut PlaybackSettings>,
    Option<&'a mut AudioSink>,
    Option<&'a mut SpatialAudioSink>,
);

#[cfg(any(target_os = "android", target_os = "ios", test))]
fn mobile_background_pause(
    #[cfg(any(target_os = "android", target_os = "ios"))]
    editor: Option<Res<world_menu::text_dialog::EditSession>>,
    mut state: ResMut<MobileBackground>,
    mut lifecycle: MessageReader<bevy::window::AppLifecycle>,
    mut focus: MessageReader<bevy::window::WindowFocused>,
    mut virtual_time: ResMut<Time<Virtual>>,
    game: Option<Res<Session>>,
    mut client: Option<ResMut<client::Client>>,
    mut audio: Query<BackgroundAudio>,
) {
    use bevy::audio::AudioSinkPlayback;
    use bevy::window::AppLifecycle;

    for event in lifecycle.read() {
        match event {
            AppLifecycle::WillSuspend | AppLifecycle::Suspended => {
                state.lifecycle_suspended = true;
            }
            AppLifecycle::WillResume | AppLifecycle::Running => {
                state.lifecycle_suspended = false;
            }
            AppLifecycle::Idle => {}
        }
    }
    for event in focus.read() {
        state.window_unfocused = !event.focused;
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    if matches!(editor.as_deref(), Some(world_menu::text_dialog::EditSession::Editing { .. })) {
        state.window_unfocused = false;
    }

    let should_pause = state.lifecycle_suspended || state.window_unfocused;
    if should_pause {
        if !state.paused {
            state.paused = true;
            virtual_time.pause();
            if let Some(client) = client.as_deref_mut() {
                let save = game.as_ref().is_some_and(|g| g.started);
                client.pause_now(save);
            }
        }
        for (entity, settings, sink, spatial) in &mut audio {
            if let Some(sink) = sink {
                if !sink.is_paused() {
                    sink.pause();
                    state.paused_audio.push(entity);
                }
            } else if let Some(spatial) = spatial {
                if !spatial.is_paused() {
                    spatial.pause();
                    state.paused_audio.push(entity);
                }
            } else if let Some(mut settings) = settings
                && !settings.paused
            {
                settings.paused = true;
                state.paused_audio.push(entity);
            }
        }
    } else if state.paused {
        state.paused = false;
        virtual_time.unpause();
        let sound_enabled = game.as_ref().is_none_or(|g| g.sound);
        for entity in state.paused_audio.drain(..) {
            if let Ok((_, settings, sink, spatial)) = audio.get_mut(entity) {
                if let Some(mut settings) = settings {
                    settings.paused = false;
                }
                if sound_enabled {
                    if let Some(sink) = sink {
                        sink.play();
                    }
                    if let Some(spatial) = spatial {
                        spatial.play();
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[test]
fn mobile_background_pauses_and_resumes_time_audio_and_client() {
    use bevy::window::{AppLifecycle, WindowFocused};

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_message::<AppLifecycle>()
        .add_message::<WindowFocused>()
        .init_resource::<MobileBackground>()
        .insert_resource(client::Client::dormant())
        .add_systems(Last, mobile_background_pause);

    app.world_mut().resource_mut::<client::Client>().input.active = true;
    let music = app
        .world_mut()
        .spawn(PlaybackSettings::DESPAWN)
        .id();
    let already_paused = app
        .world_mut()
        .spawn(PlaybackSettings::LOOP.paused())
        .id();

    app.world_mut().write_message(AppLifecycle::WillSuspend);
    app.update();

    assert!(app.world().resource::<Time<Virtual>>().is_paused());
    assert!(!app.world().resource::<client::Client>().input.active);
    assert!(app.world().get::<PlaybackSettings>(music).unwrap().paused);
    assert!(
        app.world()
            .get::<PlaybackSettings>(already_paused)
            .unwrap()
            .paused
    );

    app.world_mut().write_message(AppLifecycle::Running);
    app.update();

    assert!(!app.world().resource::<Time<Virtual>>().is_paused());
    assert!(!app.world().get::<PlaybackSettings>(music).unwrap().paused);
    assert!(
        app.world()
            .get::<PlaybackSettings>(already_paused)
            .unwrap()
            .paused
    );
}
