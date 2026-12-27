//! Browser shell for the shared Bevy client and its in-memory server worker.
use sc_client::{
    InitialView,
    Player,
    Session,
    client::{Client, Welcome},
};
use sc_world::catalog::Catalog;
use sc_server::server::Runtime;
use sc_transport::transport::ClientIo;
use bevy::{
    asset::{AssetPath, LoadState},
    prelude::*,
    text::TextLayoutInfo,
};
use std::cell::RefCell;
use wasm_bindgen::prelude::wasm_bindgen;

pub(crate) use sc_core::web_bridge::clear_effects;
pub(crate) use sc_ui_hud::web_error_ui as error_ui;

#[wasm_bindgen]
pub fn show_web_error(message: &str) {
    error_ui::enqueue(message);
}

#[wasm_bindgen]
pub fn preprocess_render_shader(sources: Option<String>, request: &str) -> Result<String, String> {
    bevy::shader::compile_web_shader(sources, request)
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = sendLocalGamePacket)]
    fn send_local_game_packet(packet: &[u8]);
    #[wasm_bindgen(js_namespace = window, js_name = finishGameMenu)]
    fn finish_game_menu(error: Option<String>);
}

pub fn start(
    blocks: &str,
    database: &str,
    sound_catalog: &str,
    world_names: &str,
    viewport: [u32; 2],
) -> Result<(), String> {
    crate::plugins::register();
    let catalog = Catalog::from_text(blocks, database).map_err(|error| error.to_string())?;
    sc_world::world_browser::register_world_names(world_names);
    let welcome = Welcome::menu();
    let mut app = App::new();
    let options = sc_ui_menu::client_options::load_web();
    sc_ui_menu::world_menu::web::configure(catalog.clone());
    app.insert_resource(welcome.replica(&catalog))
        .insert_resource(catalog)
        .insert_resource(Client::dormant())
        .insert_resource(sc_ui_menu::world_menu::Browser::new(Default::default(), None))
        .insert_resource(Session::from_welcome(&welcome))
        .insert_resource(InitialView(
            Vec3::from_array(welcome.you.position),
            Some(Player::default()),
        ))
        .insert_resource(crate::plugins::locale(
            Some(sc_ui_menu::client_options::load_web_language().as_deref().unwrap_or("zh-CN")),
            None,
        )?)
        .insert_resource(sc_ui_hud::ui_layout::Settings::new(options.ui_scale()))
        .insert_resource(options)
        .insert_resource(sc_render::world_ready::EntryRadius(1))
        .insert_resource(sc_render::blast_view::SoundChoices::from_json(
            sound_catalog.as_bytes(),
        )?)
        .add_plugins(
            DefaultPlugins
                .set(ImagePlugin::default_nearest())
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: sc_ui_hud::ui::APP_TITLE.into(),
                        canvas: Some("#game".into()),
                        resolution: (viewport[0].max(1), viewport[1].max(1)).into(),
                        fit_canvas_to_parent: true,
                        prevent_default_event_handling: true,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins(sc_ui_menu::web_multiplayer::Multiplayer)
        .add_systems(Last, report_menu_ready)
        .add_systems(
            Startup,
            |mut settings: ResMut<bevy::light::cluster::GlobalClusterSettings>| {
                // Bevy's GPU clustering allocates fresh buffers and reads back
                // their metadata each frame. The CPU path retains clustered lighting.
                settings.gpu_clustering = None;
            },
        );
    app.insert_resource(bevy::render::render_asset::RenderAssetBytesPerFrame::new(
        4 * 1024 * 1024,
    ));
    crate::client_presentation::install(&mut app, false, sc_client::chat::ChatLog::default())?;
    app.run();
    Ok(())
}

fn report_menu_ready(
    mut reported: Local<bool>,
    home: Single<Entity, (With<sc_ui_hud::ui::Menu>, Without<sc_ui_hud::ui::PauseMenu>)>,
    children: Query<&Children>,
    buttons: Query<(), With<sc_ui_hud::ui::Action>>,
    text: Query<&TextLayoutInfo, With<Text>>,
    assets: Res<AssetServer>,
    locale: Res<sc_i18n::i18n::I18n>,
) {
    if *reported {
        return;
    }
    for path in [sc_i18n::native_fonts::PERICLES, locale.unicode_font()] {
        let font = assets.get_path_id(AssetPath::parse(path));
        if let Some(LoadState::Failed(error)) = font.and_then(|id| assets.get_load_state(id)) {
            finish_game_menu(Some(error.to_string()));
            *reported = true;
            return;
        }
    }
    let mut home_buttons = children
        .iter_descendants(*home)
        .filter(|&entity| buttons.contains(entity))
        .peekable();
    if home_buttons.peek().is_some()
        && home_buttons.all(|button| {
            children.iter_descendants(button).any(|entity| {
                text.get(entity)
                    .is_ok_and(|layout| !layout.glyphs.is_empty())
            })
        })
    {
        finish_game_menu(None);
        *reported = true;
    }
}

thread_local! {
    static SERVER: RefCell<Option<(Runtime, ClientIo)>> = const { RefCell::new(None) };
}

pub fn start_local(
    blocks: &str,
    database: &str,
    save: Option<String>,
    baseline: Option<String>,
    settings: Option<String>,
    elapsed: f64,
    profile: Option<String>,
) -> Result<bool, String> {
    crate::plugins::register();
    let catalog = Catalog::from_text(blocks, database).map_err(|error| error.to_string())?;
    let core = if let Some(save) = save {
        sc_sim::authority::Core::open_browser_save(&save, baseline.as_deref(), catalog)?
    } else {
        let settings = serde_json::from_str(&settings.ok_or("Missing new world settings")?)
            .map_err(|e| e.to_string())?;
        let (settings, config) = sc_server::world_library::new_config(settings, elapsed as u64)?;
        sc_server::world_library::initialize(config, settings, catalog)?
    };
    let make_baseline = baseline.is_none() && core.mode() == sc_world::world_rules::Mode::Adventure;
    let profile = profile
        .as_deref()
        .map(serde_json::from_str)
        .transpose()
        .map_err(|e| e.to_string())?;
    let server = Runtime::browser(core, profile)?;
    SERVER.with_borrow_mut(|state| *state = Some(server));
    Ok(make_baseline)
}

pub fn local_save(force: bool, closing: bool) -> Result<Option<String>, String> {
    if !force && !sc_core::web_bridge::save_requested() {
        return Ok(None);
    }
    SERVER.with_borrow_mut(|state| {
        let (runtime, _) = state.as_mut().ok_or("World has not loaded")?;
        let save = runtime.browser_save(closing)?;
        sc_core::web_bridge::clear_save_requested();
        Ok(Some(save))
    })
}

pub fn local_input(packet: &str) -> Result<(), String> {
    let input = serde_json::from_str(packet).map_err(|error| error.to_string())?;
    SERVER.with_borrow_mut(|state| {
        let (_, io) = state.as_mut().ok_or("World has not loaded")?;
        io.send(&input)
    })
}

pub fn cycle_local() -> Result<(), String> {
    SERVER.with_borrow_mut(|state| {
        let (runtime, io) = state.as_mut().ok_or("World has not loaded")?;
        runtime.cycle();
        for message in io.receive()? {
            let mut packet = Vec::new();
            sc_world::terrain_wire::write_message(&mut packet, &message)
                .map_err(|error| error.to_string())?;
            send_local_game_packet(&packet);
        }
        Ok(())
    })
}

pub fn local_tick_ms() -> f64 {
    1000. / sc_world::protocol::HZ
}
