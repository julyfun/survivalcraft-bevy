mod acceptance;
mod air_fog;
mod air_fog_ui;
mod air_fog_view;
mod animal_eating;
mod animal_eating_capture;
mod animal_eating_course;
mod animal_eating_server;
mod animated_texture;
mod audio_queue;
mod authority;
mod behavior_ui;
mod bird_capture;
mod bird_model;
mod bird_model_parity;
mod bird_profile;
mod bird_server;
mod bitmap_ui;
mod blast;
mod blast_view;
mod block_debris;
mod block_debris_server;
mod block_debris_ui;
mod block_debris_view;
mod block_drops;
mod block_properties;
mod block_updates;
mod body_parity;
mod body_profile;
mod body_space;
mod bomb;
mod brush;
mod bucket;
mod bucket_parity;
mod burnt_debris;
mod burnt_view;
mod calendar;
mod calendar_ui;
mod camera_motion;
mod campfire;
mod campfire_parity;
mod campfire_particles;
mod campfire_view;
mod catalog;
mod chase_server;
mod chase_ui;
mod chest;
mod chest_capture;
mod chest_parity;
mod chest_ui;
mod client;
mod client_options;
mod client_options_capture;
mod clothing;
mod clothing_parity;
mod clothing_server;
mod clothing_ui;
mod clothing_view;
mod collapse;
mod combat;
mod combat_parity;
mod combat_server;
mod combat_ui;
mod converter_capture;
mod converter_shapes;
mod corpse_pose;
mod craft;
mod crafting_parity;
mod crafting_table;
mod crafting_ui;
mod creative;
mod creative_parity;
mod creative_ui;
mod creature_behavior;
mod creature_behavior_parity;
mod creature_chase;
mod creature_chase_parity;
mod creature_escape;
mod creature_fear;
mod creature_fear_parity;
mod creature_model;
mod creature_motion;
mod creature_motion_parity;
mod creature_navigation;
mod creature_path;
mod creature_path_parity;
mod creature_reactions;
mod creature_roaming;
mod creature_visual;
mod creature_visual_capture;
mod death_inventory_course;
#[cfg(test)]
mod death_inventory_parity;
mod death_ui;
mod debug_tools;
mod debug_ui;
mod decoration;
mod delay_capture;
mod delay_gates;
mod delay_shapes;
mod draw_models;
mod dropped;
mod egg_server;
mod eggs;
mod eggs_capture;
mod eggs_course;
mod electric_capture;
mod electric_course;
mod electric_memory;
mod electric_parameter;
mod electric_server;
mod electric_shapes;
mod electricity;
mod escape_server;
mod explosion_parity;
mod explosion_particles;
mod explosions;
mod fear_ui;
mod feedback_audio_capture;
mod feedback_motion_capture;
#[cfg(test)]
mod feedback_parity_tests;
mod feeding_audio;
mod feeding_capture;
mod feeding_course;
mod fire;
mod fire_atlas;
mod fire_geometry;
mod fire_parity;
mod fire_sound;
mod first_person;
mod fish_capture;
mod fish_model;
mod fish_model_parity;
mod fish_profile;
mod fish_server;
mod flightless;
mod fluid_parity;
mod fluids;
mod food;
#[cfg(test)]
mod food_parity;
mod food_view;
mod footsteps;
mod footsteps_ui;
mod furnace;
mod furnace_parity;
mod furnace_ui;
mod generation;
mod gun_smoke;
mod gun_smoke_view;
mod health;
mod health_parity;
mod health_presentation_parity;
mod health_server;
mod health_ui;
mod health_view;
mod herding;
mod herding_capture;
mod herding_course;
mod hit_value_view;
mod hit_values;
mod hit_values_parity;
mod hotbar;
mod hotbar_capture;
mod hotbar_parity;
mod hotbar_server;
mod hud_feedback_capture;
mod i18n;
mod i18n_capture;
#[cfg(test)]
mod ice_body_parity;
mod intro;
mod inventory;
mod inventory_capture_ui;
mod inventory_modes;
#[cfg(test)]
mod inventory_panel_parity;
mod inventory_parity;
mod inventory_presentation_parity;
mod inventory_skin;
mod inventory_ui;
mod item_damage;
mod item_icons;
mod item_lighting;
mod item_models;
mod item_processing;
mod item_processing_capture;
mod item_processing_course;
mod kill_particles;
mod kill_view;
mod ladder_parity;
mod ladder_ui;
mod ladders;
mod lamp_view;
mod lay_egg;
mod leaves;
mod level;
mod level_details;
mod level_movement;
mod level_parity;
mod level_ui;
mod lighting;
mod lighting_server;
mod lighting_wire;
mod lightning;
mod lightning_draw;
mod lightning_server;
mod lightning_ui;
mod lightning_view;
mod liquid_fog;
mod liquid_fog_ui;
mod locomotion;
mod locomotion_state;
mod logic_gates;
mod logic_shapes;
mod loose_feedback_capture;
mod loot;
mod material_audio;
mod material_audio_server;
mod material_audio_ui;
mod material_audio_view;
mod messages_ui;
mod metabolism;
mod metabolism_body;
mod metabolism_parity;
mod metabolism_server;
mod metabolism_ui;
mod metabolism_view;
mod meters;
mod meters_parity;
mod meters_server;
mod milking;
mod milking_capture;
mod milking_course;
mod milking_server;
mod miner;
mod miner_ui;
mod modes_capture;
mod modes_parity;
mod movement_parity;
mod movement_prediction;
mod moving_blocks;
mod moving_view;
mod native_fonts;
mod natural_groups;
mod natural_import;
mod natural_population;
mod natural_server;
mod natural_spawn;
mod navigation;
mod navigation_parity;
mod navigation_ui;
mod network_timing;
mod noise;
mod npc_combat;
mod on_fire;
mod on_fire_parity;
mod on_fire_particles;
mod on_fire_view;
mod parity;
mod pathfinding;
mod pathfinding_parity;
mod performance_capture;
mod performance_ui;
mod perspective;
mod physiology_server;
mod pickable_parity;
mod pickables;
mod player;
mod player_spawn;
mod precipitation;
#[cfg(test)]
mod presentation_tests;
mod projectile_parity;
mod projectiles;
mod protocol;
mod quadruped;
mod quadruped_parity;
mod quadruped_server;
mod quadruped_ui;
mod rain_sound;
mod random_feed;
mod random_feed_capture;
mod random_feed_course;
mod ranged_capture;
mod ranged_combat;
mod ranged_course;
mod raycast;
mod regions;
mod render;
mod repair_capture;
mod roaming_course;
mod roaming_server;
mod save;
mod screen_overlays;
mod screen_overlays_ui;
mod server;
mod server_connection;
mod server_setup;
mod shape_parity;
mod shapes;
mod sickness;
#[cfg(test)]
mod sickness_parity;
mod sickness_server;
mod signal_converter;
mod simulation;
mod sky;
mod sky_material;
mod sky_parity;
mod sky_ui;
mod sleep;
#[cfg(test)]
mod sleep_authority_tests;
mod sleep_capture;
mod sleep_course;
#[cfg(test)]
mod sleep_font_parity;
#[cfg(test)]
mod sleep_parity;
mod sleep_server;
mod sleep_ui;
mod sound_settings;
mod source_numbers;
mod spread;
mod spread_parity;
mod stance_parity;
mod stars;
mod stars_ui;
mod starter_supplies;
mod stateful_capture;
mod stateful_electric;
mod stateful_shapes;
mod stats_inventory_capture;
mod stats_inventory_course;
mod surface_feedback_capture;
#[cfg(test)]
mod surface_feedback_tests;
mod survival_hud;
mod terrain;
mod terrain_edge_capture;
mod terrain_feedback_parity;
mod thermal;
mod thermal_parity;
mod thermometer;
mod thermometer_view;
mod throwable;
mod time_controls;
mod torch;
mod ui;
mod ui_layout;
mod underground;
mod value_bar;
mod value_bar_ui;
mod vertex_light;
mod vital_stats;
mod vital_stats_capture;
#[cfg(test)]
mod vital_stats_parity;
mod vital_stats_server;
mod vital_stats_ui;
mod vitals;
mod vitals_parity;
mod vitals_server;
mod vitals_ui;
mod voltage_capture;
mod voltage_editor;
mod voltage_ui;
mod walk_bob;
mod water_view;
mod water_view_ui;
mod weapon_aim;
mod weapon_editor;
mod weapon_editor_capture;
mod weapon_presentation;
mod weapon_server;
mod weapon_ui;
mod weapon_view;
mod weather;
mod weather_blend_ui;
mod weather_splash;
mod weather_splash_view;
mod weather_ui;
mod weather_view;
mod wildlife;
mod wire;
mod wire_geometry;
mod wire_through;
mod world_browser;
#[cfg(test)]
mod world_browser_parity;
mod world_delete;
mod world_drop;
mod world_drop_capture;
mod world_drop_parity;
mod world_drop_server;
#[cfg(test)]
mod world_edit_tests;
mod world_fire_effects;
mod world_fire_parity;
mod world_fog;
mod world_fog_ui;
mod world_fog_view;
mod world_library;
#[cfg(test)]
mod world_library_tests;
mod world_menu;
mod world_menu_capture;
mod world_ready;
mod world_rules;
mod world_session;
mod world_texture;

use bevy::{
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};
use directories::ProjectDirs;
use player::Player;
use std::path::PathBuf;
use terrain::Terrain;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Home,
    Pause,
    Craft,
    Stats,
    Debug,
    Content,
    Settings,
    Help,
    Worlds,
    NewWorld,
    Properties,
    WorldOptions,
    Loading,
}
#[derive(Resource)]
struct Session {
    stats: Option<vital_stats::View>,
    rules: world_rules::Rules,
    lightning: Option<lightning::View>,
    game_time: f64,
    weather: weather::View,
    environment: calendar::View,
    survival: bool,
    inventory: craft::Inventory,
    bench: craft::Bench,
    personal_crafting: crafting_table::Table,
    clothes: clothing::View,
    vitals: vitals::View,
    metabolism: Option<metabolism::View>,
    sickness: Option<sickness::View>,
    sleep: Option<sleep::View>,
    life: Option<health::View>,
    clothing_open: bool,
    weapon_edit: Option<weapon_editor::Binding>,
    crafting: crafting_table::Table,
    furnace: furnace::Furnace,
    chest: chest::Chest,
    health: f32,
    food: f32,
    air: f32,
    intro: Option<intro::CameraMove>,
    allow_intro: bool,
    mining: Option<(IVec3, f32)>,
    poking: f32,
    dig_time: f32,
    playing: bool,
    started: bool,
    just_entered: bool,
    page: Page,
    selected: usize,
    elapsed: f64,
    save_now: bool,
    sensitivity: f32,
    sound: bool,
    notice: String,
}
impl Session {
    fn from_welcome(welcome: &client::Welcome) -> Self {
        Self {
            stats: welcome.stats.clone(),
            rules: welcome.rules.clone(),
            lightning: welcome.lightning.clone(),
            game_time: welcome.game_time,
            weather: welcome.weather.clone(),
            environment: welcome.environment.clone(),
            survival: welcome.survival,
            inventory: welcome.you.inventory.clone(),
            bench: default(),
            personal_crafting: welcome.you.personal_crafting.clone(),
            clothes: welcome.you.clothes.clone(),
            vitals: welcome.you.vitals.clone(),
            metabolism: welcome.you.metabolism.clone(),
            sickness: welcome.you.sickness.clone(),
            sleep: welcome.you.sleep.clone(),
            life: welcome.you.life.clone(),
            clothing_open: false,
            weapon_edit: None,
            crafting: welcome.you.personal_crafting.clone(),
            furnace: Default::default(),
            chest: Default::default(),
            health: welcome.you.health,
            food: welcome.you.food,
            air: welcome.you.air,
            intro: None,
            allow_intro: true,
            mining: None,
            poking: welcome.you.poking,
            dig_time: welcome.you.dig_time,
            playing: false,
            started: welcome.you.id != 0,
            just_entered: false,
            page: if welcome.you.id == 0 {
                Page::Home
            } else {
                Page::Pause
            },
            selected: welcome.you.selected as usize,
            elapsed: welcome.elapsed,
            save_now: false,
            sensitivity: 1.,
            sound: true,
            notice: String::new(),
        }
    }
    fn held(&self) -> Option<u32> {
        self.inventory.item(self.selected)
    }
    fn resume(&mut self) {
        self.weapon_edit = None;
        self.clothing_open = false;
        self.playing = true;
        self.started = true;
        self.just_entered = true;
        self.page = Page::Home;
    }
}
#[derive(Resource)]
struct InitialView(Vec3, Option<Player>);
#[derive(Resource)]
struct CourseInteraction {
    pending: bool,
    fire: bool,
    body_fire: bool,
    campfire: bool,
}
#[derive(Component)]
struct Sun;
/// Explicit private graphical acceptance; never a simulation or platform-input setting.
#[derive(Resource)]
struct CaptureWindow(bool);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut seed = 9217;
    let mut explicit_seed = false;
    let mut flat = false;
    let mut survival = true;
    let mut ui_scale = 0.7f32;
    let mut requested_mode = None;
    let mut requested_name = None;
    let mut requested_respawn = None;
    let mut requested_mechanics = None;
    let mut requested_friendly_fire = None;
    let mut load_save = None;
    let mut play = false;
    let mut source = None;
    let mut server_address = None;
    let mut host_address = None;
    let mut connect_address = None;
    let mut server_ticks = None;
    let mut disable_natural_spawning = false;
    let mut player_name = String::from("Player");
    let mut movement_course = false;
    let mut shape_course = false;
    let mut stance_course = false;
    let mut body_course = false;
    let mut fluid_course = false;
    let mut spread_course = false;
    let mut bucket_course = false;
    let mut pickable_course = false;
    let mut inventory_course = false;
    let mut record_inventory_ui = false;
    let mut locale = None;
    let mut capture_i18n = false;
    let mut crafting_course = false;
    let mut chest_course = false;
    let mut open_chest = false;
    let mut capture_chest = false;
    let mut capture_modes = false;
    let mut world_drop_kind = None;
    let mut feeding_kind = None;
    let mut sleep_kind = None;
    let mut capture_sleep = false;
    let mut stats_course = false;
    let mut death_inventory_course = false;
    let mut capture_stats = false;
    let mut stats_inventory_course = false;
    let mut capture_stats_inventory = false;
    let mut capture_entry_readiness = false;
    let mut item_processing_course = false;
    let mut ranged_course = false;
    let mut electricity_course = false;
    let mut logic_course = false;
    let mut eggs_course = false;
    let mut roaming_course = false;
    let mut escape_course = false;
    let mut capture_eggs = false;
    let mut random_feed_course = false;
    let mut capture_random_feed = false;
    let mut animal_eating_course = false;
    let mut capture_animal_eating = false;
    let mut herding_course = false;
    let mut capture_herding = false;
    let mut milking_course = false;
    let mut capture_milking = false;
    let mut converter_course = false;
    let mut capture_converters = false;
    let mut stateful_course = false;
    let mut capture_stateful = false;
    let mut delay_course = false;
    let mut capture_delay = false;
    let mut voltage_course = false;
    let mut capture_voltage = false;
    let mut capture_electricity = false;
    let mut capture_ranged = false;
    let mut weapon_editor_course = false;
    let mut capture_weapon_editor = false;
    let mut capture_item_processing = false;
    let mut item_processing_dpi = 1f32;
    let mut stats_inventory_dpi = 1.;
    let mut capture_feeding = false;
    let mut capture_world_menu = false;
    let mut capture_server_entry = false;
    let mut capture_server_setup = None;
    let mut capture_entry_menu = false;
    let mut capture_world_properties = false;
    let mut feeding_dpi = 1f32;
    let mut capture_world_drop = false;
    let mut world_drop_dpi = 1f32;
    let mut hotbar_course = false;
    let mut capture_hotbar = false;
    let mut capture_feedback = false;
    let mut capture_motion = false;
    let mut capture_repairs = false;
    let mut capture_loose = false;
    let mut capture_surface = false;
    let mut capture_edges: Option<u16> = None;
    let mut capture_performance = false;
    let mut capture_repair_cave = false;
    let mut capture_creature_models = false;
    let mut capture_fish: Option<String> = None;
    let mut capture_bird: Option<String> = None;
    let mut hotbar_dpi = 1f32;
    let mut blast_course = false;
    let mut fire_course = false;
    let mut light_fire = false;
    let mut on_fire_course = false;
    let mut light_body = false;
    let mut campfire_course = false;
    let mut world_fire_course = false;
    let mut thermal_course = false;
    let mut clothing_course = false;
    let mut vitals_course = false;
    let mut calendar_course = false;
    let mut weather_course = false;
    let mut capture_weather = false;
    let mut capture_weather_effects = false;
    let mut capture_weather_blending = false;
    let mut calendar_year = None;
    let mut calendar_mode = None;
    let mut capture_sky = false;
    let mut capture_sky_world = false;
    let mut block_debris_course = false;
    let mut capture_block_debris_world = false;
    let mut capture_miner_world = false;
    let mut ladders_course = false;
    let mut capture_ladders = false;
    let mut levels_course = false;
    let mut capture_levels = false;
    let mut chase_course = false;
    let mut capture_chase = false;
    let mut fear_course = false;
    let mut capture_fear = false;
    let mut combat_course = false;
    let mut capture_combat = false;
    let mut behavior_course = false;
    let mut capture_behaviors = false;
    let mut navigation_course = false;
    let mut capture_navigation = false;
    let mut quadruped_course = false;
    let mut capture_quadruped = false;
    let mut death_course = false;
    let mut capture_death = false;
    let mut health_course = false;
    let mut capture_health = false;
    let mut metabolism_course = false;
    let mut capture_metabolism = false;
    let mut footsteps_course = false;
    let mut capture_footsteps = false;
    let mut material_audio_course = false;
    let mut capture_material_audio = false;
    let mut capture_mining_audio = None;
    let mut capture_lightning = false;
    let mut lightning_course = false;
    let mut capture_lightning_world = false;
    let mut capture_stars = false;
    let mut capture_stars_world = false;
    let mut capture_calendar = false;
    let mut vitals_in_water = false;
    let mut capture_vitals = false;
    let mut capture_overlays = false;
    let mut capture_splash = false;
    let mut capture_air_fog = false;
    let mut capture_world_fog = false;
    let mut capture_air_fog_world = false;
    let mut capture_liquid_fog = false;
    let mut capture_liquid_fog_route = false;
    let mut capture_splash_route = false;
    let mut capture_cold_overlay = false;
    let mut open_clothing = false;
    let mut add_campfire_fuel = false;
    let mut furnace_course = false;
    let mut open_furnace = false;
    let mut open_workbench = false;
    let mut precache_icons = false;
    let mut save_directory = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--verify-weather-effects" => {
                let sound = rain_sound::verify()?;
                let impacts = weather_splash::verify()?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"sound":sound,"impacts":impacts})
                    )?
                );
                if sound["differences"] != serde_json::json!([])
                    || impacts["differences"] != serde_json::json!([])
                {
                    return Err("Weather effects differences".into());
                }
                return Ok(());
            }
            "--capture-weather-blending" => {
                capture_weather_blending = true;
                calendar_course = true;
                movement_course = true;
                play = true;
            }
            "--capture-weather-effects" => {
                capture_weather_effects = true;
                capture_weather = true;
                weather_course = true;
                movement_course = true;
                play = true;
            }
            "--lightning-course" | "--capture-lightning-world" => {
                lightning_course = true;
                movement_course = true;
                if arg == "--capture-lightning-world" {
                    capture_lightning_world = true;
                    play = true;
                }
            }
            "--capture-lightning" => {
                capture_lightning = true;
                movement_course = true;
            }
            "--block-debris-course" | "--capture-block-debris-world" => {
                block_debris_course = true;
                movement_course = true;
                if arg == "--capture-block-debris-world" {
                    capture_block_debris_world = true;
                    play = true;
                }
            }
            "--capture-miner-world" => {
                block_debris_course = true;
                movement_course = true;
                capture_miner_world = true;
                play = true;
            }
            "--capture-mining-audio" => {
                capture_mining_audio = Some(match args.next().as_deref() {
                    Some("wood" | "oak") => 9,
                    Some("birch") => 10,
                    Some("spruce") => 11,
                    Some("mimosa") => 255,
                    Some("poplar") => 262,
                    Some("planks") => 21,
                    Some("dirt") => 2,
                    _ => {
                        return Err(
                            "Mining audio capture expects wood, birch, spruce, mimosa, poplar, planks or dirt"
                                .into(),
                        );
                    }
                });
                movement_course = true;
                material_audio_course = true;
                play = true;
            }
            "--material-audio-course" | "--capture-material-audio" => {
                material_audio_course = true;
                movement_course = true;
                if arg == "--capture-material-audio" {
                    capture_material_audio = true;
                    play = true;
                }
            }
            "--footsteps-course" | "--capture-footsteps" => {
                footsteps_course = true;
                movement_course = true;
                if arg == "--capture-footsteps" {
                    capture_footsteps = true;
                    play = true;
                }
            }
            "--ladders-course" | "--capture-ladders" => {
                movement_course = true;
                ladders_course = true;
                if arg == "--capture-ladders" {
                    capture_ladders = true;
                    play = true;
                }
            }
            "--verify-ladders" => {
                let mut report = ladder_parity::verify()?;
                report["faces"] = ladders::verify_faces()?;
                report["device"] = ladders::verify_device()?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["differences"] != serde_json::json!([])
                    || report["faces"]["differences"] != serde_json::json!([])
                    || report["device"]["differences"] != serde_json::json!([])
                    || report["body"]["differences"] != serde_json::json!([])
                {
                    return Err("Original ladder mismatch".into());
                }
                return Ok(());
            }
            "--verify-levels" => {
                let mut report = level_parity::verify()?;
                report["movement"] = level_movement::verify()?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["differences"] != serde_json::json!([])
                    || report["movement"]["differences"] != serde_json::json!([])
                {
                    return Err("Original level factor mismatch".into());
                }
                return Ok(());
            }
            "--verify-navigation" => {
                let report = serde_json::json!({"pilot":navigation_parity::verify()?,"autojump":navigation_parity::verify_autojump()?,"motion":creature_motion_parity::verify()?});
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["pilot"]["differences"] != serde_json::json!([])
                    || report["autojump"]["differences"] != serde_json::json!([])
                    || report["motion"]["differences"] != serde_json::json!([])
                {
                    return Err("Original navigation mismatch".into());
                }
                return Ok(());
            }
            "--verify-quadruped" => {
                let report = quadruped_parity::verify()?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["differences"] != serde_json::json!([]) {
                    return Err("Original quadruped mismatch".into());
                }
                return Ok(());
            }
            "--verify-pumpkin-draw" => {
                let path = args
                    .next()
                    .ok_or("--verify-pumpkin-draw requires the original drawing reference path")?;
                let report = draw_models::verify_pumpkins(std::path::Path::new(&path))?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["differences"] != serde_json::json!([]) {
                    return Err("Original pumpkin drawing mismatch".into());
                }
                return Ok(());
            }
            "--verify-bird-model" => {
                let path = args
                    .next()
                    .ok_or("--verify-bird-model requires an original reference path")?;
                let report = bird_model_parity::verify(
                    std::path::Path::new(&path),
                    bird_profile::profiles(),
                )?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["differences"] != serde_json::json!([]) {
                    return Err("Original bird model mismatch".into());
                }
                return Ok(());
            }
            "--verify-fish-model" => {
                let path = args
                    .next()
                    .ok_or("--verify-fish-model requires the original reference path")?;
                let report = fish_model_parity::verify(
                    std::path::Path::new(&path),
                    fish_profile::profiles(),
                )?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["differences"] != serde_json::json!([]) {
                    return Err("Original fish model mismatch".into());
                }
                return Ok(());
            }
            "--verify-death-effects" => {
                let report = serde_json::json!({"loot":loot::verify()?,"kill":kill_particles::verify()?,"corpse":corpse_pose::verify()?});
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["loot"]["differences"] != serde_json::json!([])
                    || report["kill"]["differences"] != serde_json::json!([])
                    || report["corpse"]["differences"] != serde_json::json!([])
                {
                    return Err("Original death effects mismatch".into());
                }
                return Ok(());
            }
            "--verify-health" => {
                let mut report = health_parity::verify()?;
                report["presentation"] = health_presentation_parity::verify()?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["differences"] != serde_json::json!([])
                    || report["presentation"]["differences"] != serde_json::json!([])
                {
                    return Err("Original health mismatch".into());
                }
                return Ok(());
            }
            "--verify-metabolism" => {
                let mut report = metabolism_parity::verify()?;
                report["body"] = metabolism_body::verify()?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["differences"] != serde_json::json!([])
                    || report["body"]["differences"] != serde_json::json!([])
                {
                    return Err("Original food/stamina mismatch".into());
                }
                return Ok(());
            }
            "--verify-chase" | "--verify-pathfinding" => {
                let report = if arg == "--verify-chase" {
                    creature_chase_parity::verify()?
                } else {
                    let mut r = pathfinding_parity::verify()?;
                    r["states"] = creature_path_parity::verify()?;
                    r
                };
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["differences"] != serde_json::json!([])
                    || (arg == "--verify-pathfinding"
                        && report["states"]["differences"] != serde_json::json!([]))
                {
                    return Err("Original chase/pathfinding mismatch".into());
                }
                return Ok(());
            }
            "--capture-i18n-ui" => capture_i18n = true,
            "--locale" => locale = Some(args.next().ok_or("Missing locale code")?),
            "--ui-scale" => ui_scale = args.next().ok_or("Missing UI scale")?.parse()?,
            "--verify-world-drop" => {
                let source = world_drop_parity::verify()?;
                if source["differences"] != serde_json::json!([]) {
                    return Err("Source world drop mismatch".into());
                }
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"source":source,"authority":acceptance::world_drops()?})
                    )?
                );
                return Ok(());
            }
            "--verify-feeding" => {
                println!("{}", serde_json::to_string_pretty(&acceptance::feeding()?)?);
                return Ok(());
            }
            "--verify-hotbar" => {
                let r = hotbar_parity::verify()?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"source":r,"authority":acceptance::hotbars()?})
                    )?
                );
                if r["differences"] != serde_json::json!([]) {
                    return Err("Source hotbar mismatch".into());
                }
                return Ok(());
            }
            "--verify-chest" => {
                let r = chest_parity::verify()?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"source":r,"authority":acceptance::chests()?})
                    )?
                );
                if r["differences"] != serde_json::json!([]) {
                    return Err("Source chest mismatch".into());
                }
                return Ok(());
            }
            "--verify-modes" => {
                let source = modes_parity::verify()?;
                if source["differences"] != serde_json::json!([]) {
                    return Err("Original modes mismatch".into());
                }
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"source":source,"authority":acceptance::modes()?})
                    )?
                );
                return Ok(());
            }
            "--verify-i18n" => {
                let r = i18n::verify()?;
                println!("{}", serde_json::to_string_pretty(&r)?);
                if r["differences"] != serde_json::json!([]) {
                    return Err("Localization validation failed".into());
                }
                return Ok(());
            }
            "--record-inventory-ui" => record_inventory_ui = true,
            "--verify-inventory-presentation" => {
                let r = inventory_presentation_parity::verify()?;
                println!("{}", serde_json::to_string_pretty(&r)?);
                if r["differences"] != serde_json::json!([]) {
                    return Err("Original inventory UI geometry mismatch".into());
                }
                return Ok(());
            }
            "--verify-fear" => {
                let report = creature_fear_parity::verify()?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["differences"] != serde_json::json!([]) {
                    return Err("Original fear mismatch".into());
                }
                return Ok(());
            }
            "--verify-combat" => {
                let mut report = combat_parity::verify()?;
                report["hit_values"] = hit_values_parity::verify()?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["differences"] != serde_json::json!([])
                    || report["hit_values"]["differences"] != serde_json::json!([])
                {
                    return Err("Original melee differences".into());
                }
                return Ok(());
            }
            "--verify-behaviors" => {
                let report = creature_behavior_parity::verify()?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["differences"] != serde_json::json!([]) {
                    return Err("Original basic behavior differences".into());
                }
                return Ok(());
            }
            "--chase-course" | "--capture-chase" => {
                movement_course = true;
                chase_course = true;
                if arg == "--capture-chase" {
                    capture_chase = true;
                    play = true;
                }
            }
            "--fear-course" | "--capture-fear" => {
                movement_course = true;
                fear_course = true;
                if arg == "--capture-fear" {
                    capture_fear = true;
                    play = true;
                }
            }
            "--combat-course" | "--capture-combat" => {
                movement_course = true;
                combat_course = true;
                if arg == "--capture-combat" {
                    capture_combat = true;
                    play = true;
                }
            }
            "--behavior-course" | "--capture-behaviors" => {
                movement_course = true;
                behavior_course = true;
                if arg == "--capture-behaviors" {
                    capture_behaviors = true;
                    play = true;
                }
            }
            "--navigation-course" | "--capture-navigation" => {
                movement_course = true;
                navigation_course = true;
                if arg == "--capture-navigation" {
                    capture_navigation = true;
                    play = true;
                }
            }
            "--quadruped-course" | "--capture-quadruped" => {
                movement_course = true;
                quadruped_course = true;
                if arg == "--capture-quadruped" {
                    capture_quadruped = true;
                    play = true;
                }
            }
            "--death-course" | "--capture-death-effects" => {
                movement_course = true;
                death_course = true;
                if arg == "--capture-death-effects" {
                    capture_death = true;
                    play = true;
                }
            }
            "--health-course" | "--capture-health" => {
                movement_course = true;
                health_course = true;
                if arg == "--capture-health" {
                    capture_health = true;
                    play = true;
                }
            }
            "--metabolism-course" | "--capture-metabolism" => {
                movement_course = true;
                metabolism_course = true;
                if arg == "--capture-metabolism" {
                    capture_metabolism = true;
                    play = true;
                }
            }
            "--levels-course" | "--capture-levels" => {
                movement_course = true;
                levels_course = true;
                if arg == "--capture-levels" {
                    capture_levels = true;
                    play = true;
                }
            }
            "--verify-footsteps" => {
                let report = footsteps::verify()?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["differences"] != serde_json::json!([]) {
                    return Err("Original footsteps mismatch".into());
                }
                return Ok(());
            }
            "--verify-material-audio" => {
                let impact = material_audio::verify()?;
                let queue = audio_queue::verify()?;
                let pitch = material_audio::verify_pitch()?;
                let report = serde_json::json!({"impact":impact,"queue":queue,"pitch":pitch});
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["impact"]["difference_count"] != 0
                    || !report["pitch"]["differences"]
                        .as_array()
                        .unwrap()
                        .is_empty()
                    || !report["queue"]["differences"]
                        .as_array()
                        .unwrap()
                        .is_empty()
                {
                    return Err("Original material audio mismatch".into());
                }
                return Ok(());
            }
            "--verify-block-debris" => {
                let report = block_debris::verify()?;
                let factories = block_properties::verify()?;
                let drawing = block_debris_view::verify()?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"kernel":report,"factories":factories,"drawing":drawing})
                    )?
                );
                if report["differences"] != serde_json::json!([])
                    || factories["differences"] != serde_json::json!([])
                    || drawing["differences"] != serde_json::json!([])
                {
                    return Err("Block debris reference mismatch".into());
                }
                return Ok(());
            }
            "--verify-miner" => {
                let timing = miner::verify()?;
                let times = miner::verify_dig_time()?;
                let report = serde_json::json!({"timing":timing,"dig_times":times});
                println!("{}", serde_json::to_string_pretty(&report)?);
                if !report["timing"]["differences"]
                    .as_array()
                    .unwrap()
                    .is_empty()
                    || !report["dig_times"]["differences"]
                        .as_array()
                        .unwrap()
                        .is_empty()
                {
                    return Err("Original miner replay mismatch".into());
                }
                return Ok(());
            }
            "--verify-lightning" => {
                let source = lightning::verify()?;
                let drawing = lightning_draw::verify()?;
                let authority = acceptance::lightning()?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"source":source,"drawing":drawing,"authority":authority})
                    )?
                );
                if source["difference_count"] != 0
                    || drawing["differences"] != serde_json::json!([])
                {
                    return Err("Lightning source mismatch".into());
                }
                return Ok(());
            }
            "--verify-weather" => {
                let report = weather::verify()?;
                let particles = precipitation::verify()?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"weather":report,"particles":particles,"authority":acceptance::weather()?})
                    )?
                );
                if report["differences"] != serde_json::json!([]) {
                    return Err("Weather differences".into());
                }
                if particles["differences"] != serde_json::json!([]) {
                    return Err("Precipitation differences".into());
                }
                return Ok(());
            }
            "--weather-course" | "--capture-weather" => {
                weather_course = true;
                movement_course = true;
                if arg == "--capture-weather" {
                    capture_weather = true;
                    play = true;
                }
            }
            "--verify-calendar" => {
                let report = calendar::verify()?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"reference":report,"authority":acceptance::calendar()?})
                    )?
                );
                if report["differences"] != serde_json::json!([]) {
                    return Err("Calendar differences".into());
                }
                return Ok(());
            }
            "--calendar-course" | "--capture-calendar" => {
                calendar_course = true;
                movement_course = true;
                if arg == "--capture-calendar" {
                    capture_calendar = true;
                    play = true;
                }
            }
            "--time-of-year" => {
                let year: f32 = args.next().ok_or("Missing time of year")?.parse()?;
                if !year.is_finite() || !(0. ..1.).contains(&year) {
                    return Err("Time of year must be in [0, 1)".into());
                }
                calendar_year = Some(year);
            }
            "--calendar-mode" => {
                calendar_mode = Some(match args.next().as_deref() {
                    Some("changing") => 0,
                    Some("day") => 1,
                    Some("night") => 2,
                    Some("sunrise") => 3,
                    Some("sunset") => 4,
                    _ => return Err("Calendar mode: changing/day/night/sunrise/sunset".into()),
                });
            }
            "--capture-liquid-fog" | "--capture-liquid-fog-route" => {
                capture_liquid_fog = arg == "--capture-liquid-fog";
                capture_liquid_fog_route = arg == "--capture-liquid-fog-route";
                movement_course = true;
                vitals_course = true;
                play = true;
            }
            "--capture-air-fog" | "--capture-world-fog" => {
                capture_air_fog = arg == "--capture-air-fog";
                capture_world_fog = arg == "--capture-world-fog";
                movement_course = true;
                play = true;
            }
            "--capture-air-fog-world" => {
                capture_air_fog_world = true;
                movement_course = true;
                calendar_course = true;
                play = true;
            }
            "--capture-stars" | "--capture-stars-world" => {
                capture_stars = arg == "--capture-stars";
                capture_stars_world = arg == "--capture-stars-world";
                calendar_course = true;
                movement_course = true;
                play = true;
            }
            "--capture-sky" | "--capture-sky-world" => {
                capture_sky = arg == "--capture-sky";
                capture_sky_world = arg == "--capture-sky-world";
                calendar_course = true;
                movement_course = true;
                play = true;
            }
            "--verify-sky" => {
                let report = sky_parity::verify()?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["difference_count"] != 0 {
                    return Err("Sky differences".into());
                }
                return Ok(());
            }
            "--verify-air-fog" => {
                let report = air_fog::verify()?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if !report["differences"].as_array().unwrap().is_empty() {
                    return Err("Air fog differences".into());
                }
                return Ok(());
            }
            "--verify-stars" => {
                let report = stars::verify();
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["difference_count"] != 0 {
                    return Err("Star parity differences".into());
                }
                return Ok(());
            }
            "--verify-world-fog" => {
                let report = world_fog::verify()?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["differences"] != serde_json::json!([]) {
                    return Err("World fog differences".into());
                }
                return Ok(());
            }
            "--verify-liquid-fog" => {
                let report = liquid_fog::verify()?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["differences"] != serde_json::json!([]) {
                    return Err("Liquid fog differences".into());
                }
                return Ok(());
            }
            "--capture-splash" | "--capture-splash-route" => {
                capture_splash = arg == "--capture-splash";
                capture_splash_route = arg == "--capture-splash-route";
                movement_course = true;
                vitals_course = true;
                play = true;
            }
            "--verify-splash" => {
                let report = water_view::verify()?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["differences"] != serde_json::json!([]) {
                    return Err("Water crossing differences".into());
                }
                return Ok(());
            }
            "--verify-overlays" => {
                let report = screen_overlays::verify()?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if report["differences"] != serde_json::json!([]) {
                    return Err("Screen overlay parity differences".into());
                }
                return Ok(());
            }
            "--capture-overlays" => {
                capture_overlays = true;
                vitals_course = true;
                movement_course = true;
                play = true;
            }
            "--capture-cold-overlay" => {
                capture_cold_overlay = true;
                vitals_course = true;
                movement_course = true;
                play = true;
            }
            "--precache-item-icons" => precache_icons = true,
            "--verify-item-models" => {
                println!("{}", serde_json::to_string_pretty(&draw_models::verify()?)?);
                return Ok(());
            }
            "--world" => {
                source = Some(regions::SourceWorld::open(std::path::Path::new(
                    &args.next().ok_or("Missing world directory")?,
                ))?)
            }
            "--server" => {
                server_address = Some(
                    args.next()
                        .ok_or("Missing bind address")?
                        .parse::<std::net::SocketAddr>()?,
                )
            }
            "--host" => {
                host_address = Some(
                    args.next()
                        .ok_or("Missing bind address")?
                        .parse::<std::net::SocketAddr>()?,
                )
            }
            "--connect" => {
                connect_address = Some(
                    args.next()
                        .ok_or("Missing server address")?
                        .parse::<std::net::SocketAddr>()?,
                )
            }
            "--name" => player_name = args.next().ok_or("Missing player name")?,
            "--no-natural-spawns" => disable_natural_spawning = true,
            "--server-ticks" => {
                server_ticks = Some(args.next().ok_or("Missing tick count")?.parse::<u64>()?)
            }
            "--verify-movement" => {
                let mut reports = movement_parity::verify()?;
                reports.extend(movement_parity::verify_shapes()?);
                let stance_reports = stance_parity::verify()?;
                let body_reports = body_parity::verify()?;
                let fluid_reports = fluid_parity::verify()?;
                let spread_reports = spread_parity::verify()?;
                let passed = reports.iter().all(|r| r.matches())
                    && stance_reports.iter().all(|r| r.matches())
                    && body_reports.iter().all(|r| r.matches())
                    && fluid_reports.iter().all(|r| r.matches())
                    && spread_reports.iter().all(|r| r.matches());
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"reference_cases":reports,"stance_cases":stance_reports,"body_cases":body_reports,"fluid_cases":fluid_reports,"spread_cases":spread_reports,"shapes":shape_parity::verify()?,"authority":acceptance::movement()?,"authority_shapes":acceptance::shapes()?,"authority_stance":acceptance::stance()?,"authority_bodies":acceptance::body_dynamics()?,"authority_fluids":acceptance::fluids()?,"authority_spreading":acceptance::spreading()?})
                    )?
                );
                if !passed {
                    return Err("Movement parity differences".into());
                }
                return Ok(());
            }
            "--verify-stance" => {
                let reports = stance_parity::verify()?;
                let passed = reports.iter().all(|r| r.matches());
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"reference_cases":reports,"authority":acceptance::stance()?})
                    )?
                );
                if !passed {
                    return Err("Stance parity differences".into());
                }
                return Ok(());
            }
            "--verify-bodies" => {
                let reports = body_parity::verify()?;
                let passed = reports.iter().all(|r| r.matches());
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"reference_cases":reports,"authority":acceptance::body_dynamics()?})
                    )?
                );
                if !passed {
                    return Err("Dynamic body parity differences".into());
                }
                return Ok(());
            }
            "--verify-fluids" => {
                let reports = fluid_parity::verify()?;
                let passed = reports.iter().all(|r| r.matches());
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"reference_cases":reports,"authority":acceptance::fluids()?})
                    )?
                );
                if !passed {
                    return Err("Fluid body parity differences".into());
                }
                return Ok(());
            }
            "--verify-creative" => {
                let report = creative_parity::verify()?;
                let passed = report.matches();
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"reference":report,"authority":acceptance::creative()?})
                    )?
                );
                if !passed {
                    return Err("Creative inventory parity differences".into());
                }
                return Ok(());
            }
            "--verify-crafting" => {
                let report = crafting_parity::verify()?;
                let passed = report.matches();
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"reference":report,"authority":acceptance::crafting()?})
                    )?
                );
                if !passed {
                    return Err("Crafting parity differences".into());
                }
                return Ok(());
            }
            "--verify-furnace" => {
                let report = furnace_parity::verify()?;
                let passed = report.matches();
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"reference":report,"authority":acceptance::furnaces()?})
                    )?
                );
                if !passed {
                    return Err("Furnace parity differences".into());
                }
                return Ok(());
            }
            "--verify-projectiles" => {
                let report = projectile_parity::verify()?;
                let passed = report.differences.is_empty();
                println!("{}", serde_json::to_string_pretty(&report)?);
                if !passed {
                    return Err("Projectile parity differences".into());
                }
                return Ok(());
            }
            "--verify-explosions" => {
                let report = explosion_parity::verify()?;
                let dynamics = explosion_parity::verify_dynamics()?;
                let batches = explosion_parity::verify_batches()?;
                let particles = explosion_particles::verify()?;
                let drop_authority = acceptance::drop_overrides()?;
                let authority = acceptance::explosions()?;
                let passed = report.matches()
                    && dynamics.differences.is_empty()
                    && batches.differences.is_empty()
                    && particles.differences.is_empty();
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"static": report, "dynamics": dynamics, "batches": batches,"particles":particles, "drop_authority": drop_authority,"authority":authority})
                    )?
                );
                if !passed {
                    return Err("Explosion parity differences".into());
                }
                return Ok(());
            }
            "--verify-inventory" => {
                let report = inventory_parity::verify()?;
                let passed = report.matches();
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"reference":report,"authority":acceptance::inventory()?})
                    )?
                );
                if !passed {
                    return Err("Inventory parity differences".into());
                }
                return Ok(());
            }
            "--verify-pickables" => {
                let report = pickable_parity::verify()?;
                let passed = report.matches();
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"reference":report,"authority":acceptance::pickables()?})
                    )?
                );
                if !passed {
                    return Err("Pickable parity differences".into());
                }
                return Ok(());
            }
            "--blast-course" => {
                blast_course = true;
                movement_course = true;
            }
            "--fire-course" => {
                fire_course = true;
                movement_course = true;
                play = true;
            }
            "--on-fire-course" => {
                on_fire_course = true;
                movement_course = true;
            }
            "--light-body" => light_body = true,
            "--verify-on-fire" => {
                let component = on_fire_parity::verify()?;
                let particles = on_fire_particles::verify()?;
                let matches = on_fire_parity::verify_matches()?;
                let passed = component.differences.is_empty()
                    && particles.differences.is_empty()
                    && matches.differences.is_empty();
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"component":component,"particles":particles,"matches":matches,"authority":acceptance::body_fire()?})
                    )?
                );
                if !passed {
                    return Err("Body fire parity differences".into());
                }
                return Ok(());
            }
            "--verify-campfire" => {
                let behavior = campfire_parity::verify()?;
                let particles = campfire_particles::verify()?;
                let passed = behavior.differences.is_empty() && particles.differences.is_empty();
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"behavior":behavior,"particles":particles,"authority":acceptance::campfires()?})
                    )?
                );
                if !passed {
                    return Err("Campfire parity differences".into());
                }
                return Ok(());
            }
            "--verify-world-fire-effects" => {
                let world = world_fire_parity::verify()?;
                let debris = burnt_debris::verify()?;
                let passed = world.differences.is_empty() && debris.differences.is_empty();
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"world":world,"debris":debris,"authority":acceptance::world_fire_effects()?})
                    )?
                );
                if !passed {
                    return Err("World fire effects differences".into());
                }
                return Ok(());
            }
            "--verify-thermal" => {
                let r = thermal_parity::verify()?;
                let meters = meters_parity::verify()?;
                let geometry = thermal_parity::verify_geometry()?;
                let ok = r.differences.is_empty()
                    && meters.differences.is_empty()
                    && geometry.differences.is_empty();
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"thermal":r,"meters":meters,"geometry":geometry,"authority":acceptance::thermal()?})
                    )?
                );
                if !ok {
                    return Err("Thermal differences".into());
                }
                return Ok(());
            }
            "--verify-vitals" => {
                let report = vitals_parity::verify()?;
                let messages = messages_ui::verify()?;
                let authority = acceptance::vitals()?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"reference":report,"authority":authority,"messages":messages})
                    )?
                );
                if !report.differences.is_empty() || !messages.differences.is_empty() {
                    return Err("Body temperature / wetness differences".into());
                }
                return Ok(());
            }
            "--vitals-course" => {
                vitals_course = true;
                movement_course = true;
            }
            "--vitals-in-water" => vitals_in_water = true,
            "--capture-vitals" => {
                capture_vitals = true;
                vitals_in_water = true;
            }
            "--verify-clothing" => {
                let report = clothing_parity::verify()?;
                let dynamics = clothing_parity::verify_dynamics()?;
                let transfers = clothing_parity::verify_transfers()?;
                let authority = acceptance::clothing()?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"inventory":report,"dynamics":dynamics,"transfers":transfers,"authority":authority})
                    )?
                );
                if !report.differences.is_empty()
                    || !dynamics.differences.is_empty()
                    || !transfers.differences.is_empty()
                {
                    return Err("Clothing differences".into());
                }
                return Ok(());
            }
            "--clothing-course" => {
                clothing_course = true;
                movement_course = true;
            }
            "--open-clothing" => {
                open_clothing = true;
            }
            "--world-fire-course" => {
                world_fire_course = true;
                movement_course = true;
            }
            "--thermal-course" => {
                thermal_course = true;
                movement_course = true;
            }
            "--campfire-course" => {
                campfire_course = true;
                movement_course = true;
            }
            "--add-campfire-fuel" => add_campfire_fuel = true,
            "--light-fire" => {
                light_fire = true;
                play = true;
            }
            "--verify-fire" => {
                let report = fire_parity::verify()?;
                let geometry = fire_geometry::verify()?;
                let atlas = fire_atlas::verify()?;
                let passed = report.differences.is_empty()
                    && geometry.differences.is_empty()
                    && atlas.differences.is_empty();
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"reference":report,"geometry":geometry,"atlas":atlas,"authority":acceptance::fires()?})
                    )?
                );
                if !passed {
                    return Err("Fire parity differences".into());
                }
                return Ok(());
            }
            "--open-furnace" => {
                open_furnace = true;
                play = true;
            }
            "--furnace-course" => {
                furnace_course = true;
                movement_course = true;
            }
            "--open-workbench" => {
                open_workbench = true;
                play = true;
            }
            "--capture-chest-ui" => {
                capture_chest = true;
                chest_course = true;
                movement_course = true;
                open_chest = true;
                play = true;
            }
            "--chest-course" => {
                chest_course = true;
                movement_course = true;
            }
            "--capture-modes-ui" => {
                capture_modes = true;
                health_course = true;
                movement_course = true;
                play = true;
            }
            "--item-processing-course" | "--capture-item-processing-ui" => {
                item_processing_course = true;
                capture_item_processing = arg == "--capture-item-processing-ui";
                stats_course = true;
                movement_course = true;
                play = true;
            }
            "--escape-course" => {
                escape_course = true;
                roaming_course = true;
                electricity_course = true;
                movement_course = true;
                play = true;
            }
            "--roaming-course" => {
                roaming_course = true;
                electricity_course = true;
                movement_course = true;
                play = true;
            }
            "--eggs-course" | "--capture-eggs" => {
                eggs_course = true;
                electricity_course = true;
                movement_course = true;
                play = true;
                capture_eggs = arg == "--capture-eggs";
            }
            "--random-feed-course" | "--capture-random-feed" => {
                random_feed_course = true;
                electricity_course = true;
                movement_course = true;
                play = true;
                capture_random_feed = arg == "--capture-random-feed";
            }
            "--animal-eating-course" | "--capture-animal-eating" => {
                animal_eating_course = true;
                electricity_course = true;
                movement_course = true;
                play = true;
                capture_animal_eating = arg == "--capture-animal-eating";
            }
            "--herding-course" | "--capture-herding" => {
                herding_course = true;
                electricity_course = true;
                movement_course = true;
                play = true;
                capture_herding = arg == "--capture-herding";
            }
            "--milking-course" | "--capture-milking" => {
                milking_course = true;
                electricity_course = true;
                movement_course = true;
                play = true;
                capture_milking = arg == "--capture-milking";
            }
            "--converters-course" | "--capture-converters" => {
                converter_course = true;
                electricity_course = true;
                movement_course = true;
                play = true;
                capture_converters = arg == "--capture-converters";
            }
            "--stateful-electric-course" | "--capture-stateful-electric" => {
                stateful_course = true;
                electricity_course = true;
                movement_course = true;
                play = true;
                capture_stateful = arg == "--capture-stateful-electric";
            }
            "--delay-gates-course" | "--capture-delay-gates" => {
                delay_course = true;
                electricity_course = true;
                movement_course = true;
                play = true;
                capture_delay = arg == "--capture-delay-gates";
            }
            "--voltage-editor-course" | "--capture-voltage-editor" => {
                voltage_course = true;
                electricity_course = true;
                movement_course = true;
                play = true;
                capture_voltage = arg == "--capture-voltage-editor";
            }
            "--logic-gates-course" | "--capture-logic-gates" => {
                logic_course = true;
                electricity_course = true;
                capture_electricity = arg == "--capture-logic-gates";
                movement_course = true;
                play = true;
            }
            "--electricity-course" | "--capture-electricity" => {
                capture_electricity = arg == "--capture-electricity";
                electricity_course = true;
                movement_course = true;
                play = true;
            }
            "--ranged-course" | "--capture-ranged-ui" => {
                ranged_course = true;
                capture_ranged = arg == "--capture-ranged-ui";
                movement_course = true;
                play = true;
            }
            "--weapon-editor-course" | "--capture-weapon-editor-ui" => {
                weapon_editor_course = true;
                capture_weapon_editor = arg == "--capture-weapon-editor-ui";
                item_processing_course = true;
                stats_course = true;
                movement_course = true;
                play = true;
            }
            "--capture-item-processing-dpi"
            | "--capture-weapon-editor-dpi"
            | "--capture-ranged-dpi"
            | "--capture-voltage-editor-dpi"
            | "--capture-delay-gates-dpi"
            | "--capture-stateful-electric-dpi"
            | "--capture-eggs-dpi"
            | "--capture-random-feed-dpi"
            | "--capture-animal-eating-dpi"
            | "--capture-herding-dpi"
            | "--capture-milking-dpi"
            | "--capture-converters-dpi" => {
                item_processing_dpi = args.next().ok_or("Missing item processing DPI")?.parse()?;
            }
            "--death-inventory-course" => {
                death_inventory_course = true;
                movement_course = true;
                play = true;
            }
            "--stats-inventory-course"
            | "--capture-stats-inventory-ui"
            | "--capture-entry-readiness" => {
                stats_inventory_course = true;
                capture_entry_readiness = arg == "--capture-entry-readiness";
                capture_stats_inventory = arg != "--stats-inventory-course";
                stats_course = true;
                movement_course = true;
                play = true;
            }
            "--capture-stats-inventory-dpi" => {
                stats_inventory_dpi = args
                    .next()
                    .ok_or("Missing stats inventory DPI")?
                    .parse::<f32>()?;
            }
            "--vital-stats-course" | "--capture-vital-stats-ui" => {
                stats_course = true;
                capture_stats = arg == "--capture-vital-stats-ui";
                movement_course = true;
                flat = true;
                seed = 42;
                play = true;
            }
            "--sleep-course" | "--capture-sleep-ui" => {
                capture_sleep = arg == "--capture-sleep-ui";
                sleep_kind = Some(sleep_course::Kind::parse(
                    &args.next().ok_or("Missing sleep course kind")?,
                )?);
                movement_course = true;
                flat = true;
                seed = 42;
                survival = true;
                play = true;
            }
            "--capture-terrain-edge" => {
                capture_edges = Some(match args.next().as_deref() {
                    Some("water") => 18,
                    Some("magma") => 92,
                    _ => return Err("Expected water or magma".into()),
                });
                movement_course = true;
                hotbar_course = true;
                capture_hotbar = true;
                flat = true;
                seed = 42;
                survival = false;
                play = true;
            }
            "--capture-world-menu" => capture_world_menu = true,
            "--verify-terrain-feedback" => {
                let directory =
                    PathBuf::from(args.next().ok_or("Missing feedback reference directory")?);
                let report = terrain_feedback_parity::verify(&directory)?;
                println!("{}", serde_json::to_string(&report)?);
                if report["matches"] != true {
                    return Err("Original terrain feedback comparison failed".into());
                }
                return Ok(());
            }
            "--capture-server-setup" => {
                let kind = args.next().ok_or("Missing setup capture kind")?;
                if !["create", "wait", "rejoin"].contains(&kind.as_str()) {
                    return Err("Expected create, wait or rejoin".into());
                }
                capture_server_setup = Some(kind);
                capture_world_menu = true;
            }
            "--capture-server-entry" => {
                capture_world_menu = true;
                capture_server_entry = true;
            }
            "--capture-entry-world-menu" => {
                capture_world_menu = true;
                capture_entry_menu = true;
            }
            "--capture-world-properties" => {
                capture_world_menu = true;
                capture_world_properties = true;
            }
            "--feeding-course" | "--capture-feeding-ui" => {
                feeding_kind = Some(feeding_course::Kind::parse(
                    &args.next().ok_or("Missing feeding course kind")?,
                )?);
                movement_course = true;
                if arg == "--capture-feeding-ui" {
                    capture_feeding = true;
                    play = true;
                }
            }
            "--capture-feeding-dpi" => {
                feeding_dpi = args.next().ok_or("Missing feeding capture DPI")?.parse()?;
            }
            "--world-drop-course" | "--capture-world-drop-ui" => {
                world_drop_kind = Some(world_drop_capture::Kind::parse(
                    &args.next().ok_or("Missing world drop inventory kind")?,
                )?);
                movement_course = true;
                if arg == "--capture-world-drop-ui" {
                    capture_world_drop = true;
                    play = true;
                }
            }
            "--capture-world-drop-dpi" => {
                world_drop_dpi = args.next().ok_or("Missing capture DPI")?.parse()?
            }
            "--hotbar-course" => {
                hotbar_course = true;
                movement_course = true;
            }
            "--capture-hotbar-ui" => {
                capture_hotbar = true;
                hotbar_course = true;
                movement_course = true;
                play = true;
            }
            "--capture-feedback-ui" | "--capture-motion-feedback" => {
                capture_motion = arg == "--capture-motion-feedback";
                capture_feedback = true;
                capture_hotbar = true;
                hotbar_course = true;
                movement_course = true;
                play = true;
            }
            "--capture-surface-feedback" => {
                capture_surface = true;
                capture_hotbar = true;
                hotbar_course = true;
                movement_course = true;
                play = true;
            }
            "--capture-performance" => {
                capture_performance = true;
                capture_hotbar = true;
                hotbar_course = true;
                movement_course = true;
                play = true;
            }
            "--capture-loose-feedback" => {
                capture_loose = true;
                capture_hotbar = true;
                hotbar_course = true;
                movement_course = true;
                play = true;
            }
            "--capture-repair-feedback" | "--capture-repair-cave" => {
                capture_repairs = true;
                capture_repair_cave = arg == "--capture-repair-cave";
                capture_hotbar = true;
                hotbar_course = true;
                movement_course = true;
                play = true;
            }
            "--capture-bird-model" => {
                let template = args.next().ok_or("Missing bird template")?;
                if !bird_profile::profiles().contains_key(&template) {
                    return Err("Unknown bird template".into());
                }
                capture_bird = Some(template);
                capture_hotbar = true;
                hotbar_course = true;
                movement_course = true;
                play = true;
            }
            "--capture-fish-model" => {
                let template = args.next().ok_or("Missing fish template")?;
                if !fish_profile::profiles().contains_key(&template) {
                    return Err("Unknown fish template".into());
                }
                capture_fish = Some(template);
                capture_hotbar = true;
                hotbar_course = true;
                movement_course = true;
                play = true;
            }
            "--capture-creature-models" => {
                capture_creature_models = true;
                capture_hotbar = true;
                hotbar_course = true;
                movement_course = true;
                play = true;
            }
            "--capture-hotbar-dpi" => {
                hotbar_dpi = args.next().ok_or("Missing capture DPI")?.parse()?
            }
            "--open-chest" => {
                open_chest = true;
                play = true;
            }
            "--crafting-course" => {
                crafting_course = true;
                movement_course = true;
            }
            "--inventory-course" => {
                inventory_course = true;
                movement_course = true;
            }
            "--pickable-course" => {
                pickable_course = true;
                movement_course = true;
            }
            "--verify-buckets" => {
                let report = bucket_parity::verify()?;
                let passed = report.matches();
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"reference":report,"authority":acceptance::buckets()?})
                    )?
                );
                if !passed {
                    return Err("Bucket/ray parity differences".into());
                }
                return Ok(());
            }
            "--bucket-course" => {
                bucket_course = true;
                movement_course = true;
            }
            "--verify-spread" => {
                let reports = spread_parity::verify()?;
                let passed = reports.iter().all(|r| r.matches());
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"reference_cases":reports,"authority":acceptance::spreading()?})
                    )?
                );
                if !passed {
                    return Err("Liquid propagation parity differences".into());
                }
                return Ok(());
            }
            "--verify-multiplayer" => {
                acceptance::run()?;
                return Ok(());
            }
            "--movement-course" => movement_course = true,
            "--shape-course" => {
                shape_course = true;
                movement_course = true;
            }
            "--stance-course" => {
                stance_course = true;
                movement_course = true;
            }
            "--body-course" => {
                body_course = true;
                movement_course = true;
            }
            "--fluid-course" => {
                fluid_course = true;
                movement_course = true;
            }
            "--spread-course" => {
                spread_course = true;
                movement_course = true;
            }
            "--creative" => survival = false,
            "--mode" => {
                requested_mode = Some(world_rules::Mode::parse(
                    &args.next().ok_or("Missing game mode")?,
                )?)
            }
            "--world-name" => requested_name = Some(args.next().ok_or("Missing world name")?),
            "--adventure-respawn" => {
                requested_respawn = Some(
                    args.next()
                        .ok_or("Missing adventure respawn boolean")?
                        .parse::<bool>()?,
                )
            }
            "--survival-mechanics" => {
                requested_mechanics = Some(
                    args.next()
                        .ok_or("Missing survival mechanics boolean")?
                        .parse::<bool>()?,
                )
            }
            "--friendly-fire" => {
                requested_friendly_fire = Some(
                    args.next()
                        .ok_or("Missing friendly fire boolean")?
                        .parse::<bool>()?,
                )
            }
            "--load-save" => {
                load_save = Some(PathBuf::from(
                    args.next().ok_or("Missing server save path")?,
                ))
            }
            "--flat" => flat = true,
            "--play" => play = true,
            "--seed" => {
                seed = args.next().ok_or("Missing world seed")?.parse()?;
                explicit_seed = true;
            }
            "--save-dir" => {
                save_directory = Some(PathBuf::from(args.next().ok_or("Missing save directory")?))
            }
            "--verify-terrain" => {
                let mut path = parity::fixture_path();
                let mut through = 4u8;
                let mut path_seen = false;
                while let Some(option) = args.next() {
                    if option == "--through-pass" {
                        through = args.next().ok_or("Missing generation pass")?.parse()?;
                        if !(1..=4).contains(&through) {
                            return Err("Generation pass must be 1..4".into());
                        }
                    } else if !option.starts_with('-') && !path_seen {
                        path = PathBuf::from(option);
                        path_seen = true;
                    } else {
                        return Err(format!("Unknown terrain verification option {option}").into());
                    }
                }
                let reports: Vec<_> = parity::verify(&path)?
                    .into_iter()
                    .filter(|r| r.pass <= through)
                    .collect();
                if reports.is_empty() {
                    return Err("No terrain snapshots selected".into());
                }
                println!("{}", serde_json::to_string_pretty(&reports)?);
                if reports.iter().any(|r| !r.matches()) {
                    return Err(
                        "Terrain parity differences found (see per-pass JSON report)".into(),
                    );
                }
                return Ok(());
            }
            "--help" | "-h" => {
                println!(
                    "  --escape-course  Fresh private bird alarm and attacked fish scene (requires fresh --save-dir)\n  --roaming-course  Fresh private flying seagull and swimming shark scene (requires fresh --save-dir)"
                );
                println!(
                    "  --weapon-editor-course  Fresh private unstrung crossbow scene\n  --capture-weapon-editor-ui [--capture-weapon-editor-dpi 1..2]  G panels, pulling and loading replay"
                );
                println!(
                    "  --item-processing-course  Fresh private weapon-loading inventory scene\n  --capture-item-processing-ui [--capture-item-processing-dpi 1..2]  Ordinary drag, save and snapshot replay"
                );
                println!(
                    "  --eggs-course  Fresh private egg laying, throwing and cooking scene\n  --capture-eggs [--capture-eggs-dpi 1..2]  Ordinary aim/throw/hatch/lay/pickup replay\n  --random-feed-course  Fresh private ground-pecking ostrich scene\n  --capture-random-feed [--capture-random-feed-dpi 1..2]  Ordinary active observation of walking/pecking\n  --animal-eating-course  Fresh private cow and dropped-food inventory\n  --capture-animal-eating [--capture-animal-eating-dpi 1..2]  Ordinary Q drop and animal feeding replay\n  --herding-course  Fresh private separated cattle herd\n  --capture-herding [--capture-herding-dpi 1..2]  Ordinary active observation of herd rejoining\n  --milking-course  Fresh private cow and empty buckets\n  --capture-milking [--capture-milking-dpi 1..2]  Ordinary bucket use and dry retry\n  --converters-course  Fresh private through-wall DAC/ADC rig\n  --capture-converters  Ordinary native four-bit conversion replay\n  --stateful-electric-course  Fresh private counter and clocked latch scene\n  --capture-stateful-electric  Ordinary native stateful circuit replay\n  --logic-gates-course  Fresh private inverter and gate inventory scene\n  --capture-logic-gates  Ordinary native NOT signal replay\n  --electricity-course  Fresh private switch/wire/button/bulb scene\n  --capture-electricity  Ordinary native switch/light/save replay\n  --ranged-course  Fresh private authoritative shooting scene\n  --capture-ranged-ui [--capture-ranged-dpi 1..2]  Ordinary aim/fire/reload GPU replay"
                );
                println!(
                    "  --capture-entry-readiness [--capture-stats-inventory-dpi 1..2]  Private first-view GPU and inventory replay\n  --capture-entry-world-menu  Private create/load/switch render-readiness replay"
                );
                println!(
                    "  --stats-inventory-course  Fresh private statistics toolbar scene\n  --capture-stats-inventory-ui [--capture-stats-inventory-dpi 1..2]  Hidden ordinary inventory event replay"
                );
                println!(
                    "  --death-inventory-course  Fresh private dual-inventory death scene\n  --vital-stats-course  Fresh private life statistics scene\n  --capture-vital-stats-ui  Hidden ordinary-input statistics GPU acceptance\n  --sleep-course KIND  Fresh private manual|forced|open|night|multiplayer sleep scene\n  --capture-sleep-ui KIND  Hidden ordinary-input sleep GPU acceptance"
                );
                println!(
                    "  --verify-feeding  Authority body-panel feeding, disease and save acceptance\n  --feeding-course KIND  Private cooked|milk|soup|full|creative|sick|rejection scene\n  --capture-feeding-ui KIND [--capture-feeding-dpi 1..3]  Hidden body-panel feeding replay"
                );
                println!(
                    "  --verify-world-drop  Source view throws, perspective and authoritative inventory drops\n  --world-drop-course KIND  Isolated bag|creative|personal|clothing|table|furnace|chest course\n  --capture-world-drop-ui KIND [--capture-world-drop-dpi 1..3]  Hidden normal UI drag-to-world replay"
                );
                println!(
                    "  --ui-scale SCALE  Original virtual UI scale, 0.5..1 (default 0.7)\n  --verify-hotbar  Original toolbar layout and authority checks\n  --hotbar-course  Isolated legacy toolbar migration course\n  --capture-hotbar-ui [--creative] [--capture-hotbar-dpi 1..3]  Hidden private toolbar GPU acceptance"
                );
                println!(
                    "  --verify-modes  Original settings/miner modes and authoritative death/restart checks\n  --capture-modes-ui  Hidden private fall/death UI capture [--mode Cruel|Adventure] [--locale CODE]"
                );
                println!(
                    "  --mode Creative|Harmless|Survival|Challenging|Cruel|Adventure\n  --world-name NAME  --adventure-respawn true|false  --survival-mechanics true|false  --friendly-fire true|false\n  --load-save FILE  Open an existing authoritative save using its stored world settings"
                );
                println!(
                    "  --verify-chest  Original chest rules and authority checks\n  --chest-course [--open-chest]  Isolated 16-slot storage course\n  --capture-chest-ui  Hidden private window event/GPU acceptance"
                );
                println!(
                    "  --verify-liquid-fog  Original liquid haze and palette\n  --capture-liquid-fog  Actual 3D distance-fog pixel audit\n  --capture-liquid-fog-route  Isolated deep water input route"
                );
                println!(
                    "  --verify-splash  Original camera-fluid depths and crossing overlay\n  --capture-splash  Isolated render/resize pixel audit\n  --capture-splash-route  Ordinary walk/dive/swim route, capture and exit"
                );
                println!(
                    "  --verify-overlays  Original frost geometry and blackout byte colors\n  --capture-overlays  Isolated render/resize pixel audit, then exit\n  --capture-cold-overlay  Isolated authoritative cold-body scene, then exit"
                );
                println!(
                    "survivalcraft-bevy [--play] [--creative] [--no-natural-spawns (private diagnostic only)] [--flat] [--seed UINT] [--world DIRECTORY] [--save-dir DIRECTORY] [--locale CODE]\n  --verify-i18n  Validate Fluent catalogs, variables and fallback\n  --verify-terrain [FIXTURE_DIRECTORY] [--through-pass 1..4]  Compare without graphics\n  --server ADDRESS | --host ADDRESS | --connect ADDRESS [--name NAME]\n  --server-ticks N  Stop headless server after N ticks\n  --verify-lightning  Original strike/line/color and authority checks\n  --lightning-course  Isolated natural storm initial world\n  --capture-lightning | --capture-lightning-world  Separate render/production captures\n  --verify-multiplayer  Headless authority/transport acceptance\n  --verify-movement  Original movement/shapes/interaction and authority acceptance\n  --movement-course  Reset and open the isolated 1m/2m/headroom course\n  --shape-course  Reset and open the isolated slab/stair gallery\n  --verify-item-models  Check original drawing geometry and billboard conversion\n  --precache-item-icons  Graphical acceptance of all canonical item icons\n  --verify-creative  Original catalog/inventory and authority acceptance\n  --verify-crafting  Original recipes and persistent container acceptance\n  --crafting-course  Reset and open the isolated crafting/workbench course [--open-workbench]\n  --verify-projectiles  Original projectile flight/collision/save replay\n  --verify-explosions  Original explosion replay and authoritative blast acceptance\n  --verify-vitals  Original body temperature/wetness, messages and authority acceptance\n  --vitals-course  Isolated pool and warm drying platform [--vitals-in-water]\n  --capture-vitals  Isolated native water/drying GPU captures, then save and exit\n  --verify-clothing  Original clothing inventory, armor and wear\n  --clothing-course  Isolated wardrobe course; C opens body/clothing\n  --verify-thermal  Original temperature, thermometer lifecycle and authority acceptance\n  --thermal-course  Isolated cool/warm wall gauges\n  --verify-world-fire-effects  Original furnace flames, fire sound and burnt debris\n  --world-fire-course  Isolated warm furnaces and nearly-burnt wood\n  --verify-campfire  Original campfire fuel, decay, particles and authority acceptance\n  --campfire-course  Isolated campfire gallery [--add-campfire-fuel] [--play]\n  --verify-on-fire  Original body burning, particles, match and authority acceptance\n  --on-fire-course  Isolated body-burning course [--light-body] [--play]\n  --verify-fire  Original fire scanning/geometry and authority acceptance\n  --fire-course  Isolated match and fire-spread course\n  --blast-course  Isolated furnace blast course [--open-furnace]\n  --verify-furnace  Original furnace replay and shared authority acceptance\n  --furnace-course  Isolated furnace course [--open-furnace]\n  --verify-inventory  Original slots and item damage plus authority acceptance\n  --inventory-course  Reset and open the inventory and durability course\n  --verify-pickables  Original pickable trajectories and authority acceptance\n  --pickable-course  Reset and open the isolated dropped-item arena\n  --verify-buckets  Original bucket/ray and authority acceptance\n  --bucket-course  Reset and open the isolated bucket pools\n  --verify-spread  Original water/magma grids, queues and authority acceptance\n  --spread-course  Reset and open the water/magma waterfall course\n  --verify-fluids  Original buoyancy/flow and authority acceptance\n  --fluid-course  Reset and open the isolated deep/shallow pool course\n  --verify-bodies  Original dynamic body/contact and authority acceptance\n  --body-course  Reset and open the isolated player/Cow/Horse contact arena\n  --verify-stance  Original stance/camera/recovery and authority acceptance\n  --stance-course  Reset and open the isolated crouch/tunnel/ledge course"
                );
                return Ok(());
            }
            _ => return Err(format!("Unknown argument {arg}").into()),
        }
    }
    if light_body && !on_fire_course {
        return Err("--light-body requires --on-fire-course".into());
    }
    if open_clothing && !clothing_course {
        return Err("--open-clothing requires --clothing-course".into());
    }
    if vitals_in_water && !vitals_course {
        return Err("--vitals-in-water requires --vitals-course".into());
    }
    if add_campfire_fuel && !campfire_course {
        return Err("--add-campfire-fuel requires --campfire-course".into());
    }
    if light_fire && !fire_course {
        return Err("--light-fire requires --fire-course".into());
    }
    if open_furnace && !furnace_course && !blast_course {
        return Err("--open-furnace requires --furnace-course or --blast-course".into());
    }
    if capture_i18n && (!crafting_course || locale.as_deref().is_some_and(|s| s != "en-US")) {
        return Err("--capture-i18n-ui requires --crafting-course and initial en-US".into());
    }
    if open_chest && !chest_course {
        return Err("--open-chest requires --chest-course".into());
    }
    if open_workbench && !crafting_course {
        return Err("--open-workbench requires --crafting-course".into());
    }
    // The production star/weather capture uses the existing weather course,
    // which already prepares its calendar before the server takes ownership.
    if capture_stars_world && weather_course {
        calendar_course = false;
    }
    if (calendar_year.is_some() || calendar_mode.is_some())
        && !calendar_course
        && !weather_course
        && !capture_liquid_fog_route
    {
        return Err("Calendar overrides require --calendar-course".into());
    }
    if !world_drop_dpi.is_finite()
        || !(1.0..=3.0).contains(&world_drop_dpi)
        || (!capture_world_drop && world_drop_dpi != 1.)
    {
        return Err("World drop DPI requires its capture and a value in 1..3".into());
    }
    if !feeding_dpi.is_finite()
        || !(1.0..=3.0).contains(&feeding_dpi)
        || (!capture_feeding && feeding_dpi != 1.)
    {
        return Err("Feeding DPI requires capture and a value in 1..3".into());
    }
    if !(1. ..=2.).contains(&stats_inventory_dpi)
        || (stats_inventory_dpi != 1. && !capture_stats_inventory)
        || (capture_stats && stats_inventory_course)
    {
        return Err("Stats inventory capture needs DPI 1..2 and a separate private course".into());
    }
    if capture_bird.is_some()
        && (save_directory.as_ref().is_none_or(|p| p.exists())
            || load_save.is_some()
            || source.is_some()
            || connect_address.is_some()
            || server_address.is_some()
            || capture_feedback
            || capture_creature_models
            || capture_fish.is_some())
    {
        return Err("Bird capture requires a separate fresh private --save-dir".into());
    }
    if (capture_motion
        || capture_repairs
        || capture_loose
        || capture_surface
        || capture_edges.is_some()
        || capture_performance)
        && (save_directory.as_ref().is_none_or(|p| p.exists())
            || load_save.is_some()
            || source.is_some()
            || connect_address.is_some()
            || server_address.is_some()
            || host_address.is_some())
    {
        return Err("Motion feedback capture requires a fresh private --save-dir".into());
    }
    if capture_mining_audio.is_some()
        && (save_directory.as_ref().is_none_or(|p| p.exists())
            || load_save.is_some()
            || source.is_some()
            || connect_address.is_some()
            || server_address.is_some()
            || host_address.is_some()
            || capture_material_audio
            || capture_feedback
            || capture_fish.is_some()
            || capture_bird.is_some()
            || capture_creature_models)
    {
        return Err("Mining audio capture requires a separate fresh private --save-dir".into());
    }
    if capture_fish.is_some()
        && (save_directory.as_ref().is_none_or(|p| p.exists())
            || load_save.is_some()
            || source.is_some()
            || connect_address.is_some()
            || server_address.is_some()
            || capture_feedback
            || capture_creature_models)
    {
        return Err("Fish capture requires a separate fresh private --save-dir".into());
    }
    if (sleep_kind.is_some()
        || stats_course
        || death_inventory_course
        || ranged_course
        || electricity_course)
        && (save_directory.as_ref().is_none_or(|p| p.exists())
            || source.is_some()
            || connect_address.is_some())
    {
        return Err("Acceptance course requires a fresh private --save-dir".into());
    }
    if !item_processing_dpi.is_finite()
        || !(1.0..=2.0).contains(&item_processing_dpi)
        || (!capture_item_processing
            && !capture_weapon_editor
            && !capture_ranged
            && !capture_voltage
            && !capture_delay
            && !capture_stateful
            && !capture_eggs
            && !capture_random_feed
            && !capture_animal_eating
            && !capture_herding
            && !capture_milking
            && !capture_converters
            && item_processing_dpi != 1.)
    {
        return Err("Capture DPI requires an item-processing, weapon-editor or ranged capture and a value in 1..2".into());
    }
    if item_processing_course && (stats_inventory_course || capture_stats || sleep_kind.is_some()) {
        return Err("Item processing capture needs a separate private course".into());
    }
    if ranged_course
        && (stats_course
            || item_processing_course
            || capture_item_processing
            || capture_weapon_editor
            || load_save.is_some())
    {
        return Err("Ranged course requires a separate fresh private world".into());
    }
    if [
        logic_course,
        voltage_course,
        delay_course,
        stateful_course,
        converter_course,
        milking_course,
        herding_course,
        animal_eating_course,
        eggs_course,
        random_feed_course,
    ]
    .into_iter()
    .filter(|v| *v)
    .count()
        > 1
    {
        return Err("Choose one test course".into());
    }
    if weapon_editor_course && capture_item_processing {
        return Err("Choose one inventory capture course".into());
    }
    if capture_server_setup.is_some() {
        let target = std::env::current_dir()?.join("target");
        let private = save_directory.as_ref().is_some_and(|path| {
            let path = if path.is_absolute() {
                path.clone()
            } else {
                std::env::current_dir().unwrap_or_default().join(path)
            };
            path.starts_with(&target)
                && !path
                    .components()
                    .any(|c| c == std::path::Component::ParentDir)
        });
        if connect_address.is_none()
            || !private
            || server_address.is_some()
            || host_address.is_some()
            || movement_course
            || source.is_some()
            || load_save.is_some()
        {
            return Err(
                "Setup capture requires --connect and a private --save-dir inside target".into(),
            );
        }
    }
    if capture_world_menu
        && capture_server_setup.is_none()
        && (save_directory.as_ref().is_none_or(|path| path.exists())
            || play
            || movement_course
            || load_save.is_some()
            || source.is_some()
            || server_address.is_some()
            || host_address.is_some()
            || connect_address.is_some())
    {
        return Err(
            "World menu capture requires a fresh private --save-dir and the disconnected menu"
                .into(),
        );
    }
    let creative_feeding = feeding_kind == Some(feeding_course::Kind::Creative);
    if world_drop_kind == Some(world_drop_capture::Kind::Creative) || creative_feeding {
        if requested_mode.is_some_and(|m| m != world_rules::Mode::Creative) {
            return Err("Creative drop course requires Creative mode".into());
        }
        survival = false;
    }
    if !hotbar_dpi.is_finite()
        || !(1.0..=3.0).contains(&hotbar_dpi)
        || (!capture_hotbar && hotbar_dpi != 1.)
    {
        return Err("Capture DPI requires --capture-hotbar-ui and a value in 1..3".into());
    }
    if !ui_scale.is_finite() || !(0.5..=1.).contains(&ui_scale) {
        return Err("UI scale must be between 0.5 and 1".into());
    }
    if capture_modes && requested_mode.is_none() {
        requested_mode = Some(world_rules::Mode::Cruel);
    }
    if requested_name
        .as_deref()
        .is_some_and(|name| !world_rules::valid_name(name))
    {
        return Err("World name must contain 1..14 ASCII letters/digits/spaces, beginning and ending with a letter/digit".into());
    }
    if load_save.is_some() && (movement_course || source.is_some() || connect_address.is_some()) {
        return Err(
            "--load-save cannot be combined with a course, original import or remote connection"
                .into(),
        );
    }
    if connect_address.is_some()
        && (requested_mode.is_some()
            || requested_name.is_some()
            || requested_respawn.is_some()
            || requested_mechanics.is_some()
            || requested_friendly_fire.is_some())
    {
        return Err("Remote world rules belong to its server".into());
    }
    if let Some(mode) = requested_mode {
        survival = mode != world_rules::Mode::Creative;
    }
    if movement_course
        && !hotbar_course
        && !stats_course
        && !death_inventory_course
        && !ranged_course
        && !electricity_course
        && world_drop_kind != Some(world_drop_capture::Kind::Creative)
        && !creative_feeding
        && requested_mode == Some(world_rules::Mode::Creative)
    {
        return Err("This survival acceptance course does not support Creative inventory".into());
    }
    let load_config = load_save
        .as_deref()
        .map(world_rules::saved_config)
        .transpose()?;
    if let Some(config) = &load_config {
        seed = config.seed;
        flat = config.flat;
        survival = config.survival;
    }
    let imported_rules = source
        .as_ref()
        .map(|s: &regions::SourceWorld| world_rules::import_rules(&s.path))
        .transpose()?;
    if let Some(rules) = &imported_rules {
        survival = rules.mode != world_rules::Mode::Creative;
    }
    if movement_course {
        if [
            shape_course,
            stance_course,
            body_course,
            fluid_course,
            spread_course,
            bucket_course,
            pickable_course,
            inventory_course,
            crafting_course,
            chest_course,
            hotbar_course,
            world_drop_kind.is_some(),
            feeding_kind.is_some(),
            sleep_kind.is_some(),
            stats_course,
            death_inventory_course,
            ranged_course,
            electricity_course,
            furnace_course,
            blast_course,
            fire_course,
            on_fire_course,
            campfire_course,
            world_fire_course,
            thermal_course,
            clothing_course,
            vitals_course,
            calendar_course,
            weather_course,
            lightning_course,
            block_debris_course,
            capture_lightning,
            material_audio_course,
            footsteps_course,
            ladders_course,
            levels_course,
            metabolism_course,
            health_course,
            death_course,
            quadruped_course,
            navigation_course,
            behavior_course,
            combat_course,
            fear_course,
            chase_course,
        ]
        .into_iter()
        .filter(|v| *v)
        .count()
            > 1
        {
            return Err("Choose one test course".into());
        }
        if source.is_some() || connect_address.is_some() {
            return Err("--movement-course creates a local/server test world".into());
        }
        flat = true;
        seed = 42;
        if !hotbar_course
            && !stats_course
            && !death_inventory_course
            && !ranged_course
            && !electricity_course
            && world_drop_kind != Some(world_drop_capture::Kind::Creative)
            && !creative_feeding
        {
            survival = true;
        }
    }
    let mut locations = vec![std::env::current_dir()?.join("assets")];
    if let Some(path) = std::env::current_exe()?.parent() {
        locations.push(path.join("assets"));
    }
    locations.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"));
    let assets=locations.into_iter().find(|p|p.join("imported/BlocksData.txt").is_file()).ok_or("Missing original game assets. Run tools/import_content.py on Survivalcraft.exe (see README).")?;
    let dirs = ProjectDirs::from("", "julyfun", "SurvivalcraftBevy")
        .ok_or("Cannot locate user data directory")?;
    let catalog = catalog::Catalog::load(&assets)?;
    let save_name = if let Some(ref src) = source {
        seed = src.seed;
        flat = src.flat;
        let identity = src
            .path
            .to_string_lossy()
            .bytes()
            .fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
        format!("import-{identity:08x}-{seed}")
    } else if death_inventory_course {
        String::from("death-inventory-course-42")
    } else if stats_inventory_course {
        String::from("stats-inventory-course-42")
    } else if stats_course {
        String::from("vital-stats-course-42")
    } else if sleep_kind.is_some() {
        String::from("sleep-course-42")
    } else if chase_course {
        String::from("chase-course-42")
    } else if fear_course {
        String::from("fear-course-42")
    } else if combat_course {
        String::from("combat-course-42")
    } else if behavior_course {
        String::from("behavior-course-42")
    } else if navigation_course {
        String::from("navigation-course-42")
    } else if quadruped_course {
        String::from("quadruped-course-42")
    } else if death_course {
        String::from("death-course-42")
    } else if health_course {
        String::from("health-course-42")
    } else if metabolism_course {
        String::from("metabolism-course-42")
    } else if levels_course {
        String::from("levels-course-42")
    } else if ladders_course {
        String::from("ladders-course-42")
    } else if footsteps_course {
        String::from("footsteps-course-42")
    } else if material_audio_course {
        String::from("material-audio-course-42")
    } else if block_debris_course {
        String::from("block-debris-course-42")
    } else if lightning_course {
        String::from("lightning-course-42")
    } else if weather_course {
        String::from("weather-course-42")
    } else if calendar_course {
        String::from("calendar-course-42")
    } else if vitals_course {
        String::from("vitals-course-42")
    } else if clothing_course {
        String::from("clothing-course-42")
    } else if thermal_course {
        String::from("thermal-course-42")
    } else if world_fire_course {
        String::from("world-fire-course-42")
    } else if campfire_course {
        String::from("campfire-course-42")
    } else if on_fire_course {
        String::from("on-fire-course-42")
    } else if fire_course {
        String::from("fire-course-42")
    } else if blast_course {
        String::from("blast-course-42")
    } else if furnace_course {
        String::from("furnace-course-42")
    } else if chest_course {
        String::from("chest-course-42")
    } else if let Some(kind) = feeding_kind {
        format!("feeding-{}-42", kind.name())
    } else if let Some(kind) = world_drop_kind {
        format!("world-drop-{}-42", kind.name())
    } else if hotbar_course {
        String::from("hotbar-course-42")
    } else if crafting_course {
        String::from("crafting-course-42")
    } else if inventory_course {
        String::from("inventory-course-42")
    } else if pickable_course {
        String::from("pickable-course-42")
    } else if bucket_course {
        String::from("bucket-course-42")
    } else if spread_course {
        String::from("spread-course-42")
    } else if fluid_course {
        String::from("fluid-course-42")
    } else if body_course {
        String::from("body-course-42")
    } else if stance_course {
        String::from("stance-course-42")
    } else if shape_course {
        String::from("shape-course-42")
    } else if electricity_course {
        String::from(if eggs_course {
            "eggs-course-42"
        } else if random_feed_course {
            "random-feed-course-42"
        } else if animal_eating_course {
            "animal-eating-course-42"
        } else if herding_course {
            "herding-course-42"
        } else if milking_course {
            "milking-course-42"
        } else if converter_course {
            "converters-course-42"
        } else if stateful_course {
            "stateful-electric-course-42"
        } else if delay_course {
            "delay-gates-course-42"
        } else if voltage_course {
            "voltage-editor-course-42"
        } else if logic_course {
            "logic-gates-course-42"
        } else {
            "electricity-course-42"
        })
    } else if ranged_course {
        String::from("ranged-course-42")
    } else if movement_course {
        String::from("movement-course-42")
    } else {
        format!("{}-{seed}", if flat { "flat" } else { "continent" })
    };
    let save_prefix = requested_mode.map_or_else(
        || {
            if survival {
                "survival".to_owned()
            } else {
                "creative".to_owned()
            }
        },
        |m| m.name().to_ascii_lowercase(),
    );
    let save_path = save_directory
        .as_deref()
        .unwrap_or_else(|| dirs.data_local_dir())
        .join(format!("{}-{save_name}.json", save_prefix));
    if [
        server_address.is_some(),
        host_address.is_some(),
        connect_address.is_some(),
    ]
    .into_iter()
    .filter(|v| *v)
    .count()
        > 1
    {
        return Err("Choose only one of --server, --host or --connect".into());
    }
    let options_path = save_directory.as_ref().map_or_else(
        || dirs.config_dir().join("client-options.json"),
        |p| p.join("client-options.json"),
    );
    let client_options = client_options::Options::load(&options_path)?;
    let make_core = || {
        let mut config = load_config.clone().unwrap_or_else(|| authority::Config {
            natural_spawning: true,
            seed,
            flat,
            survival,
            save: save_path.with_extension("server.json"),
            legacy: Some(save_path.clone()),
            source: source.as_ref().map(|s| s.path.clone()),
        });
        let lease = server::WorldLock::acquire(&config.save)?;
        let core_catalog = catalog::Catalog::load(&assets).map_err(|e| e.to_string())?;
        authority::edit::recover(&config.save, &lease, &core_catalog)?;
        if load_config.is_some() {
            config = world_rules::saved_config(&config.save)?;
        }
        config.natural_spawning = !movement_course && !disable_natural_spawning;
        let mut core = authority::Core::open(config, core_catalog)?;
        if client_options.debug_mode {
            core.debug = Some(debug_tools::Authority::new(
                starter_supplies::Manifest::load(&assets.join("config/debug-starter-chests.json"))?,
            ));
        }
        let mut rules = imported_rules.clone().unwrap_or_else(|| core.rules());
        if rules.name.is_empty() && !movement_course && !core.config.save.exists() {
            rules.name = "New World".into();
        }
        if let Some(mode) = requested_mode {
            rules.mode = mode;
        }
        if let Some(name) = &requested_name {
            rules.name = name.clone();
        }
        if let Some(value) = requested_respawn {
            rules.adventure_respawn = value;
        }
        if let Some(value) = requested_mechanics {
            rules.survival_mechanics = value;
        }
        if let Some(value) = requested_friendly_fire {
            rules.friendly_fire = value;
        }
        if imported_rules.is_some()
            || requested_mode.is_some()
            || requested_name.is_some()
            || requested_respawn.is_some()
            || requested_mechanics.is_some()
            || requested_friendly_fire.is_some()
            || (!movement_course && !core.config.save.exists())
        {
            core.apply_initial_rules(rules)?;
        }
        if movement_course {
            if electricity_course {
                if !core.config.save.exists() {
                    if roaming_course {
                        if escape_course {
                            roaming_course::prepare_escape(&mut core)?;
                        } else {
                            roaming_course::prepare(&mut core)?;
                        }
                    } else if eggs_course {
                        eggs_course::prepare(&mut core)?;
                    } else if random_feed_course {
                        random_feed_course::prepare(&mut core)?;
                    } else if animal_eating_course {
                        animal_eating_course::prepare(&mut core)?;
                    } else if herding_course {
                        herding_course::prepare(&mut core)?;
                    } else if milking_course {
                        milking_course::prepare(&mut core)?;
                    } else if converter_course {
                        electric_course::prepare_converters(&mut core, 153)?;
                    } else if stateful_course {
                        electric_course::prepare_stateful(&mut core)?;
                    } else if delay_course {
                        electric_course::prepare_delay(&mut core)?;
                    } else if voltage_course {
                        electric_course::prepare_voltage(&mut core)?;
                    } else if logic_course {
                        electric_course::prepare_logic(&mut core)?;
                    } else {
                        electric_course::prepare(&mut core)?;
                    }
                }
            } else if ranged_course {
                if !core.config.save.exists() {
                    ranged_course::prepare(&mut core)?;
                }
            } else if chase_course {
                if !core.config.save.exists() {
                    chase_ui::prepare_course(&mut core)?;
                }
            } else if fear_course {
                if !core.config.save.exists() {
                    fear_ui::prepare_course(&mut core)?;
                }
            } else if combat_course {
                if !core.config.save.exists() {
                    combat_ui::prepare_course(&mut core)?;
                }
            } else if behavior_course {
                if !core.config.save.exists() {
                    behavior_ui::prepare_course(&mut core)?;
                }
            } else if navigation_course {
                if !core.config.save.exists() {
                    navigation_ui::prepare_course(&mut core)?;
                }
            } else if quadruped_course {
                if !core.config.save.exists() {
                    quadruped_ui::prepare_course(&mut core)?;
                }
            } else if death_course {
                if !core.config.save.exists() {
                    death_ui::prepare_course(&mut core)?;
                }
            } else if death_inventory_course {
                death_inventory_course::prepare(&mut core)?;
            } else if stats_course {
                if !core.config.save.exists() {
                    if weapon_editor_course {
                        item_processing_course::prepare_editor(&mut core)?;
                    } else if item_processing_course {
                        item_processing_course::prepare(&mut core)?;
                    } else if stats_inventory_course {
                        stats_inventory_course::prepare(&mut core)?;
                    } else {
                        sleep_course::prepare(&mut core, sleep_course::Kind::Manual)?;
                        // Acceptance-only initial selection; Q has an actual item
                        // to lose if a modal dialog leaks the key through.
                        for actor in core.players.values_mut() {
                            actor.view.selected = 1;
                        }
                        core.save()?;
                    }
                }
            } else if let Some(kind) = sleep_kind {
                if !core.config.save.exists() {
                    sleep_course::prepare(&mut core, kind)?;
                }
            } else if health_course {
                if !core.config.save.exists() {
                    health_ui::prepare_course(&mut core)?;
                }
            } else if metabolism_course || levels_course {
                if !core.config.save.exists() {
                    level_ui::prepare_course(&mut core)?;
                }
            } else if ladders_course {
                if !core.config.save.exists() {
                    ladder_ui::prepare_course(&mut core)?;
                }
            } else if footsteps_course {
                if !core.config.save.exists() {
                    footsteps_ui::prepare_course(&mut core)?;
                }
            } else if material_audio_course || block_debris_course {
                if !core.config.save.exists() {
                    block_debris_ui::prepare_course(&mut core)?;
                    if let Some(kind) = capture_mining_audio {
                        core.config.natural_spawning = false;
                        core.naked_spawn = true;
                        core.edit(IVec3::new(0, 66, 1), u32::from(kind));
                    }
                }
            } else if lightning_course {
                if !core.config.save.exists() {
                    lightning_server::prepare_course(&mut core, 9., true)?;
                }
            } else if weather_course {
                weather_ui::prepare_course(
                    &mut core,
                    calendar_year.unwrap_or(0.125),
                    calendar_mode.unwrap_or(1),
                )?;
                if capture_weather_effects {
                    for x in 5..=21 {
                        for z in -4..=14 {
                            core.edit(IVec3::new(x, 69, z), 3);
                        }
                    }
                    for a in core.players.values_mut() {
                        a.view.yaw = 0.5;
                        a.view.pitch = -0.35;
                    }
                    core.save()?;
                }
            } else if calendar_course {
                calendar_ui::prepare_course(
                    &mut core,
                    calendar_year.unwrap_or(0.125),
                    calendar_mode.unwrap_or(if capture_calendar { 1 } else { 0 }),
                )?;
                if capture_air_fog_world {
                    air_fog_ui::prepare_course(&mut core)?;
                }
            } else if vitals_course {
                if capture_liquid_fog_route {
                    liquid_fog_ui::prepare_course(&mut core, calendar_year, calendar_mode)?;
                } else {
                    vitals_server::prepare_course(&mut core)?;
                }
                if capture_cold_overlay {
                    for actor in core.players.values_mut() {
                        actor.vitals.temperature = 0.5;
                        actor.vitals.last_temperature = 0.5;
                        actor.view.vitals = (&actor.vitals).into();
                    }
                }
                if vitals_in_water {
                    for actor in core.players.values_mut() {
                        actor.view.position = [0.5, 67.5 + locomotion::EYE, 0.5];
                        actor.body = None;
                    }
                }
            } else if clothing_course {
                clothing_parity::prepare_course(&mut core)?;
            } else if thermal_course {
                thermometer::prepare_course(&mut core)?;
            } else if world_fire_course {
                world_fire_effects::prepare_course(&mut core)?;
            } else if campfire_course {
                campfire_parity::prepare_course(&mut core)?;
            } else if on_fire_course {
                on_fire_parity::prepare_course(&mut core)?;
            } else if fire_course {
                fire_parity::prepare_course(&mut core)?;
            } else if blast_course {
                blast::prepare_course(&mut core)?;
            } else if furnace_course {
                furnace_parity::prepare_course(&mut core)?;
            } else if chest_course {
                chest_parity::prepare_course(&mut core)?;
            } else if let Some(kind) = feeding_kind {
                if !core.config.save.exists() {
                    feeding_course::prepare(&mut core, kind)?;
                }
            } else if let Some(kind) = world_drop_kind {
                if !core.config.save.exists() {
                    world_drop_capture::prepare(&mut core, kind)?;
                }
            } else if hotbar_course {
                if !core.config.save.exists() {
                    if let Some(template) = &capture_bird {
                        bird_capture::prepare(&mut core, template)?;
                    } else if let Some(template) = &capture_fish {
                        fish_capture::prepare(&mut core, template)?;
                    } else if let Some(id) = capture_edges {
                        terrain_edge_capture::prepare(&mut core, id)?;
                    } else if capture_surface {
                        surface_feedback_capture::prepare(&mut core)?;
                    } else if capture_loose {
                        loose_feedback_capture::prepare(&mut core)?;
                    } else if capture_repairs {
                        repair_capture::prepare(&mut core, capture_repair_cave)?;
                    } else if capture_feedback {
                        hud_feedback_capture::prepare(&mut core)?;
                        if capture_motion {
                            feedback_motion_capture::prepare(&mut core)?;
                        }
                    } else if capture_creature_models {
                        creature_visual_capture::prepare(&mut core)?;
                    } else {
                        hotbar_capture::prepare(&mut core)?;
                    }
                }
            } else if crafting_course {
                crafting_parity::prepare_course(&mut core)?;
            } else if inventory_course {
                inventory_parity::prepare_course(&mut core)?;
            } else if pickable_course {
                pickable_parity::prepare_course(&mut core)?;
            } else if bucket_course {
                bucket_parity::prepare_course(&mut core)?;
            } else if spread_course {
                spread_parity::prepare_course(&mut core);
            } else if fluid_course {
                fluid_parity::prepare_course(&mut core);
            } else if body_course {
                body_parity::prepare_course(&mut core);
            } else if stance_course {
                stance_parity::prepare_course(&mut core);
            } else if shape_course {
                shape_parity::prepare_course(&mut core);
            } else {
                movement_parity::prepare_course(&mut core);
            }
        }
        Ok::<_, String>((core, lease))
    };
    if let Some(address) = server_address {
        if !movement_course
            && source.is_none()
            && load_config.is_none()
            && requested_mode.is_none()
            && requested_name.is_none()
            && requested_respawn.is_none()
            && requested_mechanics.is_none()
            && requested_friendly_fire.is_none()
            && !flat
            && survival
            && !explicit_seed
        {
            let root = save_directory
                .as_deref()
                .unwrap_or_else(|| dirs.data_local_dir());
            let dedicated = root.join("dedicated.server.json");
            // Preserve the former default server save when upgrading an existing
            // deployment. Never replace an existing world with a fresh lobby.
            let legacy = save_path.with_extension("server.json");
            let save = if !dedicated.try_exists()? && legacy.try_exists()? {
                legacy
            } else {
                dedicated
            };
            let debug = if client_options.debug_mode {
                Some(starter_supplies::Manifest::load(
                    &assets.join("config/debug-starter-chests.json"),
                )?)
            } else {
                None
            };
            let service = server_setup::Service::open(
                save,
                address,
                catalog.clone(),
                debug,
                !disable_natural_spawning,
                std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                server_ticks,
            )?;
            eprintln!("Dedicated server endpoint: {}", service.address());
            server_setup::run(service)?;
            return Ok(());
        }
        let (core, lease) = make_core()?;
        let runtime = server::Runtime::with_lock(
            core,
            Some(address),
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            server_ticks,
            lease,
        )?;
        server::run(runtime, true)?;
        return Ok(());
    }
    if server_ticks.is_some() {
        return Err("--server-ticks requires --server".into());
    }
    let (connection, welcome) = if connect_address.is_some() {
        // CLI connections use the same asynchronous Join Server path as the UI,
        // including first-visitor world creation and cancellation.
        (client::Client::dormant(), client::Welcome::menu())
    } else if play
        || movement_course
        || source.is_some()
        || load_config.is_some()
        || host_address.is_some()
    {
        let (core, lease) = make_core()?;
        client::Client::local_locked(core, host_address, lease)?
    } else {
        (client::Client::dormant(), client::Welcome::menu())
    };
    let mut game = Session::from_welcome(&welcome);
    game.allow_intro =
        connection.connected && !movement_course && connect_address.is_none() && source.is_none();
    let mut world = Terrain::new(welcome.seed, welcome.flat);
    world.set_environment(welcome.environment.clone());
    world.weather = welcome.weather.clone();
    world.replica = true;
    for (&id, b) in &catalog.blocks {
        world.tiles[id as usize] = b.tile;
        world.collidable[id as usize] = b.collidable;
        world.ray_flags[id as usize] = b.ray_flags;
    }
    let player = Player {
        yaw: welcome.you.yaw,
        pitch: welcome.you.pitch,
        ..default()
    };
    let position = Vec3::from_array(welcome.you.position);
    if play && connection.connected {
        game.resume();
    }
    if open_clothing {
        game.open_bench(2);
        game.clothing_open = true;
    }
    let mut browser = world_menu::Browser::new(
        save_directory
            .clone()
            .unwrap_or_else(|| dirs.data_local_dir().to_path_buf()),
        host_address,
    );
    browser.configure_server(connect_address, &player_name);
    if let Some(address) = connect_address {
        game.page = Page::Worlds;
        browser.request = Some(world_menu::Request::Connect(address, player_name.clone()));
    }
    if connection.connected {
        browser.begin_entry(&mut game);
    }
    let language_preference = dirs.config_dir().join("client-settings.json");
    let locale = i18n::I18n::new(
        if capture_i18n {
            Some("en-US")
        } else {
            locale.as_deref()
        },
        if capture_i18n {
            None
        } else {
            Some(&language_preference)
        },
    )?;
    let mut resolution: bevy::window::WindowResolution = (1180, 720).into();
    if capture_item_processing
        || capture_weapon_editor
        || capture_ranged
        || capture_voltage
        || capture_delay
        || capture_stateful
        || capture_eggs
        || capture_random_feed
        || capture_animal_eating
        || capture_herding
        || capture_milking
        || capture_converters
    {
        resolution.set_scale_factor_override(Some(item_processing_dpi));
    } else if capture_stats_inventory {
        resolution.set_scale_factor_override(Some(stats_inventory_dpi));
    } else if capture_hotbar {
        resolution.set_scale_factor_override(Some(hotbar_dpi));
    } else if capture_world_drop {
        resolution.set_scale_factor_override(Some(world_drop_dpi));
    } else if capture_feeding {
        resolution.set_scale_factor_override(Some(feeding_dpi));
    }
    App::new()
        .insert_resource(voltage_capture::Capture::new(capture_voltage))
        .insert_resource(delay_capture::Capture::new(capture_delay))
        .insert_resource(stateful_capture::Capture::new(capture_stateful))
        .insert_resource(eggs_capture::Capture::new(capture_eggs))
        .insert_resource(random_feed_capture::Capture::new(capture_random_feed))
        .insert_resource(animal_eating_capture::Capture::new(capture_animal_eating))
        .insert_resource(herding_capture::Capture::new(capture_herding))
        .insert_resource(milking_capture::Capture::new(capture_milking))
        .insert_resource(converter_capture::Capture::new(capture_converters))
        .insert_resource(electric_capture::Capture::new(
            capture_electricity,
            logic_course,
        ))
        .insert_resource(ranged_capture::Capture::new(capture_ranged))
        .insert_resource(weapon_editor_capture::Capture::new(capture_weapon_editor))
        .insert_resource(item_processing_capture::Capture::new(
            capture_item_processing,
        ))
        .insert_resource(world_menu_capture::Capture::new(
            capture_world_menu,
            capture_world_properties,
            capture_entry_menu,
            capture_server_entry,
            capture_server_setup,
        ))
        .insert_resource(vital_stats_capture::Capture::new(capture_stats))
        .insert_resource(stats_inventory_capture::Capture::new(
            capture_stats_inventory,
            capture_entry_readiness,
        ))
        .insert_resource(world_ready::Diagnostics(
            capture_entry_readiness
                || capture_loose
                || capture_surface
                || capture_edges.is_some()
                || capture_repairs
                || capture_entry_menu
                || capture_item_processing
                || capture_weapon_editor
                || capture_ranged
                || capture_electricity
                || capture_voltage
                || capture_delay
                || capture_stateful
                || capture_eggs
                || capture_random_feed
                || capture_animal_eating
                || capture_herding
                || capture_milking
                || capture_converters,
        ))
        .insert_resource(sleep_capture::Capture::new(if capture_sleep {
            sleep_kind
        } else {
            None
        }))
        .insert_resource(locale)
        .insert_resource(ui_layout::Settings::new(ui_scale))
        .insert_resource(i18n_capture::Capture::new(capture_i18n))
        .insert_resource(chest_capture::Capture::new(capture_chest))
        .insert_resource(modes_capture::Capture::new(capture_modes))
        .insert_resource(hotbar_capture::Capture::new(
            capture_hotbar
                && !capture_performance
                && !capture_loose
                && !capture_surface
                && capture_edges.is_none()
                && !capture_repairs
                && !capture_feedback
                && !capture_creature_models
                && capture_fish.is_none()
                && capture_bird.is_none(),
        ))
        .insert_resource(creature_visual_capture::Capture::new(
            capture_creature_models,
        ))
        .insert_resource(hud_feedback_capture::Capture::new(capture_feedback))
        .insert_resource(client_options_capture::Capture::new(
            capture_feedback,
            capture_motion,
        ))
        .insert_resource(feedback_motion_capture::Capture::new(capture_motion))
        .insert_resource(repair_capture::Capture::new(
            capture_repairs,
            capture_repair_cave,
        ))
        .insert_resource(loose_feedback_capture::Capture::new(capture_loose))
        .insert_resource(surface_feedback_capture::Capture::new(capture_surface))
        .insert_resource(terrain_edge_capture::Capture::new(capture_edges))
        .add_systems(
            Update,
            terrain_edge_capture::drive
                .after(player::move_player)
                .before(client::send_input),
        )
        .insert_resource(performance_capture::Capture::new(capture_performance))
        .insert_resource(fish_capture::Capture::new(capture_fish.clone()))
        .insert_resource(bird_capture::Capture::new(capture_bird.clone()))
        .insert_resource(feeding_capture::Capture::new(if capture_feeding {
            feeding_kind
        } else {
            None
        }))
        .insert_resource(world_drop_capture::Capture::new(if capture_world_drop {
            world_drop_kind
        } else {
            None
        }))
        .insert_resource(CaptureWindow(
            capture_i18n
                || capture_mining_audio.is_some()
                || capture_chest
                || capture_modes
                || capture_hotbar
                || capture_world_drop
                || capture_feeding
                || capture_world_menu
                || capture_sleep
                || capture_stats
                || capture_stats_inventory
                || capture_item_processing
                || capture_weapon_editor
                || capture_ranged
                || capture_electricity
                || capture_voltage
                || capture_delay
                || capture_stateful
                || capture_eggs
                || capture_random_feed
                || capture_animal_eating
                || capture_herding
                || capture_milking
                || capture_converters,
        ))
        .insert_resource(browser)
        .insert_resource(connection)
        .insert_resource(game)
        .insert_resource(CourseInteraction {
            pending: capture_world_drop
                && world_drop_kind.is_some_and(|k| {
                    matches!(
                        k,
                        world_drop_capture::Kind::Table
                            | world_drop_capture::Kind::Furnace
                            | world_drop_capture::Kind::Chest
                    )
                })
                || open_chest
                || open_workbench
                || open_furnace
                || light_fire
                || light_body
                || add_campfire_fuel,
            fire: light_fire,
            body_fire: light_body,
            campfire: add_campfire_fuel,
        })
        .insert_resource(item_icons::Precache(precache_icons))
        .insert_resource(world)
        .insert_resource(catalog)
        .init_resource::<dropped::DropMeshes>()
        .init_resource::<blast_view::Presentation>()
        .init_resource::<burnt_view::Presentation>()
        .init_resource::<block_debris_view::Presentation>()
        .init_resource::<material_audio_view::Presentation>()
        .init_resource::<wildlife::Diagnostics>()
        .insert_resource(inventory_capture_ui::Recorder::new(record_inventory_ui))
        .init_resource::<kill_view::Presentation>()
        .init_resource::<gun_smoke_view::Presentation>()
        .init_resource::<first_person::AimPose>()
        .init_resource::<vital_stats_ui::DialogState>()
        .init_resource::<health_view::DeathCamera>()
        .init_resource::<metabolism_view::Presentation>()
        .insert_resource(block_debris_ui::Audit::new(capture_block_debris_world))
        .insert_resource(miner_ui::Audit::new(capture_miner_world))
        .insert_resource(material_audio_ui::Audit::new(capture_material_audio))
        .insert_resource(feedback_audio_capture::Capture::new(capture_mining_audio))
        .insert_resource(footsteps_ui::Audit::new(capture_footsteps))
        .insert_resource(ladder_ui::Audit::new(capture_ladders))
        .insert_resource(level_ui::Audit::new(capture_levels))
        .insert_resource(behavior_ui::CaptureInput(
            capture_stats
                || capture_stats_inventory
                || capture_sleep
                || capture_feeding
                || capture_world_drop
                || capture_hotbar
                || capture_modes
                || capture_chest
                || capture_chase
                || capture_fear
                || capture_combat
                || capture_behaviors
                || capture_navigation,
        ))
        .insert_resource(behavior_ui::Audit::new(capture_behaviors))
        .init_resource::<hit_value_view::Presentation>()
        .insert_resource(combat_ui::Audit::new(capture_combat))
        .insert_resource(fear_ui::Audit::new(capture_fear))
        .insert_resource(chase_ui::Audit::new(capture_chase))
        .insert_resource(navigation_ui::Audit::new(capture_navigation))
        .insert_resource(quadruped_ui::Audit::new(capture_quadruped))
        .insert_resource(death_ui::Audit::new(capture_death))
        .insert_resource(health_ui::Audit::new(capture_health))
        .insert_resource(metabolism_ui::Audit::new(capture_metabolism))
        .init_resource::<on_fire_view::Presentation>()
        .init_resource::<campfire_view::Presentation>()
        .init_resource::<moving_view::Presentation>()
        .init_resource::<thermometer_view::Presentation>()
        .insert_resource(clothing_view::Presentation::audited(clothing_course))
        .insert_resource(vitals_ui::Audit::new(capture_vitals))
        .insert_resource(calendar_ui::Audit::new(capture_calendar))
        .insert_resource(weather_ui::Audit::new(
            capture_weather,
            capture_weather_effects,
        ))
        .insert_resource(weather_blend_ui::Audit::new(capture_weather_blending))
        .init_resource::<weather_view::Presentation>()
        .init_resource::<weather_splash_view::Presentation>()
        .insert_resource(screen_overlays_ui::Audit::new(
            capture_overlays,
            capture_cold_overlay,
        ))
        .init_resource::<messages_ui::Queue>()
        .init_resource::<water_view_ui::Presentation>()
        .init_resource::<liquid_fog_ui::Presentation>()
        .init_resource::<air_fog_view::Presentation>()
        .init_resource::<world_fog_view::Models>()
        .insert_resource(world_fog_ui::Audit::new(capture_world_fog))
        .insert_resource(air_fog_ui::Audit::new(
            capture_air_fog,
            capture_air_fog_world,
        ))
        .insert_resource(liquid_fog_ui::Audit::new(capture_liquid_fog))
        .insert_resource(water_view_ui::Audit::new(
            capture_splash,
            capture_splash_route,
            capture_liquid_fog_route,
        ))
        .insert_resource(InitialView(position, Some(player)))
        .insert_resource(ClearColor(Color::srgb(0.46, 0.68, 0.91)))
        .insert_resource(GlobalAmbientLight {
            color: Color::WHITE,
            brightness: 450.,
            ..default()
        })
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: assets.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: format!("Survivalcraft 2 路 Bevy 0.20.1 路 {}", welcome.you.name),
                        resolution,
                        // Metal needs a visible drawable for render-readiness
                        // and screenshot courses; hidden Cocoa windows stall.
                        visible: cfg!(target_os = "macos")
                            || !capture_i18n
                                && capture_mining_audio.is_none()
                                && !capture_chest
                                && !capture_modes
                                && !capture_hotbar
                                && !capture_world_drop
                                && !capture_feeding
                                && !capture_world_menu
                                && !capture_sleep
                                && !capture_stats
                                && !capture_stats_inventory
                                && !capture_item_processing
                                && !capture_weapon_editor
                                && !capture_ranged
                                && !capture_electricity
                                && !capture_voltage
                                && !capture_delay
                                && !capture_stateful
                                && !capture_eggs
                                && !capture_random_feed
                                && !capture_animal_eating
                                && !capture_herding
                                && !capture_milking
                                && !capture_converters,
                        focused: cfg!(target_os = "macos")
                            || !capture_i18n
                                && capture_mining_audio.is_none()
                                && !capture_chest
                                && !capture_modes
                                && !capture_hotbar
                                && !capture_world_drop
                                && !capture_feeding
                                && !capture_world_menu
                                && !capture_sleep
                                && !capture_stats
                                && !capture_stats_inventory
                                && !capture_item_processing
                                && !capture_weapon_editor
                                && !capture_ranged
                                && !capture_electricity
                                && !capture_voltage
                                && !capture_delay
                                && !capture_stateful
                                && !capture_eggs
                                && !capture_random_feed
                                && !capture_animal_eating
                                && !capture_herding
                                && !capture_milking
                                && !capture_converters,
                        ..default()
                    }),
                    ..default()
                })
                .set(ImagePlugin::default_nearest()),
        )
        .add_plugins(bevy::input_focus::tab_navigation::TabNavigationPlugin)
        .add_plugins(MaterialPlugin::<air_fog_view::FogMaterial>::default())
        .add_plugins(world_ready::ReadyPlugin)
        .init_resource::<world_texture::WorldAtlas>()
        .add_systems(Update, world_texture::loaded)
        .init_resource::<animated_texture::Animation>()
        .add_systems(
            Update,
            animated_texture::update
                .after(world_texture::loaded)
                .after(client::receive),
        )
        .insert_resource(client_options)
        .init_resource::<client_options_capture::ReplayKeys>()
        .insert_resource(starter_supplies::Content(starter_supplies::Manifest::load(
            &assets.join("config/debug-starter-chests.json"),
        )?))
        .init_resource::<performance_ui::Timing>()
        .add_plugins((
            bevy::diagnostic::FrameTimeDiagnosticsPlugin::default(),
            bevy::render::diagnostic::RenderDiagnosticsPlugin,
        ))
        .add_systems(Startup, (client_options::setup, performance_ui::setup))
        .add_systems(First, performance_ui::begin)
        .add_systems(Last, performance_ui::end)
        .add_systems(
            Update,
            (
                client_options::update,
                performance_ui::update.after(ui_layout::update),
            ),
        )
        .add_systems(Update, performance_capture::drive.after(ui_layout::update))
        .add_systems(PostUpdate, performance_capture::observe)
        .add_plugins(MaterialPlugin::<sky_material::SkyMaterial>::default())
        .add_observer(world_fog_view::ready)
        .init_resource::<sky::Override>()
        .init_resource::<lightning_view::Override>()
        .insert_resource(lightning_ui::Audit::new(
            capture_lightning,
            capture_lightning_world,
        ))
        .insert_resource(sky_ui::Audit::new(capture_sky, capture_sky_world))
        .insert_resource(stars_ui::Audit::new(capture_stars, capture_stars_world))
        .add_plugins(MaterialPlugin::<clothing_view::ClothingMaterial>::default())
        .add_plugins(MaterialPlugin::<hit_value_view::FontMaterial>::default())
        .add_plugins(MaterialPlugin::<weather_splash_view::SplashMaterial>::default())
        .add_plugins(UiMaterialPlugin::<screen_overlays_ui::OverlayMaterial>::default())
        .add_plugins(UiMaterialPlugin::<water_view_ui::SplashMaterial>::default())
        .add_systems(
            Startup,
            (
                setup,
                render::setup,
                ui::setup,
                (inventory_ui::setup, chest_ui::setup),
                clothing_ui::setup,
                (
                    vitals_ui::setup.after(survival_hud::setup),
                    health_view::setup,
                    sleep_ui::setup,
                    time_controls::setup,
                    survival_hud::setup,
                    vital_stats_ui::setup,
                ),
                screen_overlays_ui::setup,
                water_view_ui::setup,
                liquid_fog_ui::setup,
                air_fog_ui::setup,
                air_fog_view::setup,
                world_fog_ui::setup,
                weather_blend_ui::setup,
                messages_ui::setup,
                creative_ui::setup,
                (lightning_view::setup, lightning_ui::setup, sky::setup),
                sky_ui::setup,
                stars_ui::setup,
                intro::setup,
                item_icons::setup,
            ),
        )
        .add_systems(
            Startup,
            (
                (bitmap_ui::setup, native_fonts::setup),
                inventory_skin::setup,
                inventory_ui::setup_drag,
            ),
        )
        .add_systems(
            Update,
            (world_menu::lifecycle, world_menu::draw)
                .chain()
                .before(client::receive)
                .before(input),
        )
        .add_systems(
            Update,
            (
                world_menu::loading_progress,
                value_bar_ui::update
                    .after(inventory_ui::display)
                    .after(world_menu::loading_progress),
            ),
        )
        .add_systems(
            Update,
            world_menu::refresh.after(world_menu::draw).before(input),
        )
        .add_systems(
            Update,
            vital_stats_capture::drive
                .after(client::receive)
                .after(behavior_ui::capture_input)
                .before(vital_stats_ui::navigation)
                .before(input),
        )
        .add_systems(
            Update,
            sleep_capture::drive
                .after(client::receive)
                .before(input)
                .before(inventory_ui::input),
        )
        .add_systems(
            Update,
            world_menu_capture::drive
                .after(world_menu::refresh)
                .after(behavior_ui::capture_input)
                .before(input),
        )
        .add_systems(
            Update,
            vital_stats_ui::button_styles.after(vital_stats_ui::update),
        )
        .add_systems(
            Update,
            inventory_skin::update.after(vital_stats_ui::button_styles),
        )
        .add_systems(
            Update,
            hotbar_capture::drive
                .after(chase_ui::audit)
                .before(client::send_input),
        )
        .add_systems(
            Update,
            hotbar_capture::observe
                .after(bitmap_ui::update)
                .after(ui::refresh),
        )
        .add_systems(
            Update,
            ui_layout::update
                .after(client::receive)
                .before(inventory_ui::input),
        )
        .add_systems(
            Update,
            modes_capture::drive
                .after(chase_ui::audit)
                .before(client::send_input),
        )
        .add_systems(
            Update,
            modes_capture::observe
                .after(health_view::update)
                .after(render::stream)
                .after(i18n::unicode_text),
        )
        .add_systems(
            Update,
            feeding_capture::drive
                .after(behavior_ui::capture_input)
                .after(client::receive)
                .before(inventory_ui::input),
        )
        .add_systems(
            Update,
            feeding_capture::observe
                .after(inventory_ui::drag_feedback)
                .after(bitmap_ui::update)
                .after(material_audio_view::update),
        )
        .add_systems(
            Update,
            world_drop_capture::drive
                .after(behavior_ui::capture_input)
                .after(client::receive)
                .before(inventory_ui::input),
        )
        .add_systems(
            Update,
            world_drop_capture::observe
                .after(dropped::update)
                .after(inventory_ui::drag_feedback)
                .after(bitmap_ui::update),
        )
        .add_systems(
            Update,
            chest_capture::drive
                .after(client::receive)
                .before(inventory_ui::input),
        )
        .add_systems(
            Update,
            chest_capture::observe
                .after(inventory_ui::drag_feedback)
                .after(bitmap_ui::update),
        )
        .add_systems(Update, i18n_capture::drive.before(input))
        .add_systems(Update, world_menu_capture::fonts.after(i18n::unicode_text))
        .add_systems(
            Update,
            i18n_capture::observe
                .after(bitmap_ui::update)
                .after(ui::refresh),
        )
        .add_systems(Update, i18n::labels.after(input))
        .add_systems(Update, native_fonts::shadows.before(bitmap_ui::update))
        .add_systems(
            Update,
            moving_view::update
                .after(render::stream)
                .after(client::receive),
        )
        .add_systems(
            Update,
            i18n::unicode_text.after(i18n::labels).after(ui::refresh),
        )
        .add_systems(
            Update,
            bitmap_ui::update
                .after(performance_ui::update)
                .after(vital_stats_ui::update)
                .after(i18n::labels)
                .after(inventory_ui::crafting_labels)
                .after(inventory_ui::drag_feedback),
        )
        .add_systems(
            Update,
            inventory_capture_ui::observe.after(inventory_ui::drag_feedback),
        )
        .add_systems(
            Update,
            stats_inventory_capture::drive
                .after(client::receive)
                .before(vital_stats_ui::navigation)
                .before(inventory_ui::input),
        )
        .add_systems(
            Update,
            item_processing_capture::drive
                .after(client::receive)
                .before(input)
                .before(inventory_ui::input),
        )
        .add_systems(
            Update,
            item_processing_capture::observe
                .after(inventory_ui::drag_feedback)
                .after(bitmap_ui::update)
                .after(client::send_input),
        )
        .add_systems(
            Update,
            stats_inventory_capture::observe
                .after(inventory_ui::drag_feedback)
                .after(vital_stats_ui::update)
                .after(bitmap_ui::update),
        )
        .add_systems(PostStartup, first_person::setup)
        .add_systems(Startup, weapon_view::setup)
        .add_systems(Update, lamp_view::update.after(render::stream))
        .add_systems(
            PreUpdate,
            fish_capture::track.before(bevy::input::InputSystems),
        )
        .add_systems(
            Update,
            fish_capture::drive
                .after(player::move_player)
                .before(client::send_input),
        )
        .add_systems(PostUpdate, fish_capture::observe)
        .add_systems(
            Update,
            feedback_audio_capture::drive
                .after(player::move_player)
                .before(client::send_input),
        )
        .add_systems(
            Update,
            feedback_motion_capture::drive
                .after(player::move_player)
                .before(client::send_input),
        )
        .add_systems(PostUpdate, feedback_motion_capture::observe)
        .add_systems(
            Update,
            loose_feedback_capture::drive
                .after(player::move_player)
                .before(client::send_input),
        )
        .add_systems(PostUpdate, loose_feedback_capture::observe)
        .add_systems(
            Update,
            surface_feedback_capture::drive
                .after(player::move_player)
                .before(client::send_input),
        )
        .add_systems(PostUpdate, surface_feedback_capture::observe)
        .add_systems(
            Update,
            repair_capture::drive
                .after(player::move_player)
                .before(client::send_input),
        )
        .add_systems(
            PreUpdate,
            bird_capture::track.before(bevy::input::InputSystems),
        )
        .add_systems(
            Update,
            bird_capture::drive
                .after(player::move_player)
                .before(client::send_input),
        )
        .add_systems(PostUpdate, bird_capture::observe)
        .add_systems(
            Update,
            ui::navigation
                .after(client_options_capture::keyboard)
                .before(input),
        )
        .add_systems(Update, time_controls::update.after(client::receive))
        .add_systems(Update, survival_hud::update.after(client::receive))
        .add_systems(Startup, debug_ui::setup)
        .add_systems(
            Update,
            debug_ui::navigation
                .after(client::receive)
                .before(input)
                .before(ui::navigation),
        )
        .add_systems(Update, debug_ui::update.after(debug_ui::navigation))
        .add_systems(
            Update,
            creature_visual_capture::drive
                .after(player::move_player)
                .before(client::send_input),
        )
        .add_systems(
            Update,
            creature_visual_capture::observe.after(wildlife::update),
        )
        .add_systems(
            Update,
            hud_feedback_capture::drive
                .after(survival_hud::update)
                .before(input)
                .before(player::move_player),
        )
        .add_systems(
            Update,
            client_options_capture::drive
                .after(hud_feedback_capture::drive)
                .before(input)
                .before(player::move_player),
        )
        .add_systems(
            Update,
            hud_feedback_capture::observe
                .after(inventory_ui::display)
                .after(i18n::unicode_text),
        )
        .add_systems(
            Update,
            time_controls::keyboard
                .after(player::move_player)
                .before(client::send_input),
        )
        .add_systems(
            Update,
            electric_capture::drive
                .after(client::receive)
                .before(input)
                .before(player::move_player),
        )
        .add_systems(
            Update,
            electric_capture::observe
                .after(lamp_view::update)
                .after(client::send_input),
        )
        .add_systems(
            Update,
            weapon_view::update
                .after(client::receive)
                .after(ui_layout::update)
                .after(player::move_player),
        )
        .add_systems(
            Update,
            voltage_capture::drive
                .after(client::receive)
                .before(voltage_ui::navigation)
                .before(player::move_player),
        )
        .add_systems(
            Update,
            voltage_capture::observe
                .after(client::send_input)
                .after(voltage_ui::controls)
                .after(bitmap_ui::update)
                .after(lamp_view::update),
        )
        .add_systems(
            Update,
            delay_capture::drive
                .after(client::receive)
                .before(voltage_ui::navigation)
                .before(player::move_player),
        )
        .add_systems(
            Update,
            delay_capture::observe
                .after(client::send_input)
                .after(voltage_ui::controls)
                .after(bitmap_ui::update)
                .after(lamp_view::update),
        )
        .add_systems(
            Update,
            stateful_capture::drive
                .after(client::receive)
                .before(player::move_player),
        )
        .add_systems(
            Update,
            stateful_capture::observe
                .after(client::send_input)
                .after(lamp_view::update),
        )
        .add_systems(
            Update,
            converter_capture::drive
                .after(client::receive)
                .before(player::move_player),
        )
        .add_systems(
            Update,
            converter_capture::observe
                .after(client::send_input)
                .after(lamp_view::update),
        )
        .add_systems(
            Update,
            milking_capture::drive
                .after(client::receive)
                .before(player::move_player)
                .before(input),
        )
        .add_systems(Update, milking_capture::observe.after(client::send_input))
        .add_systems(
            Update,
            repair_capture::observe
                .after(render::stream)
                .after(campfire_view::update)
                .after(walk_bob::apply),
        )
        .add_systems(
            Update,
            herding_capture::drive
                .after(client::receive)
                .before(player::move_player)
                .before(input),
        )
        .add_systems(Update, herding_capture::observe.after(client::send_input))
        .add_systems(
            Update,
            animal_eating_capture::drive
                .after(client::receive)
                .before(player::move_player)
                .before(input),
        )
        .add_systems(
            Update,
            animal_eating_capture::observe.after(client::send_input),
        )
        .add_systems(
            Update,
            random_feed_capture::drive
                .after(client::receive)
                .before(player::move_player)
                .before(input),
        )
        .add_systems(
            Update,
            random_feed_capture::observe
                .after(client::send_input)
                .after(material_audio_view::update),
        )
        .add_systems(
            Update,
            eggs_capture::drive
                .after(client::receive)
                .before(player::move_player)
                .before(input),
        )
        .add_systems(
            Update,
            eggs_capture::observe
                .after(client::send_input)
                .after(first_person::update),
        )
        .add_plugins(voltage_ui::VoltageUiPlugin)
        .add_plugins(weapon_ui::WeaponUiPlugin)
        .add_systems(
            Update,
            ranged_capture::drive
                .after(client::receive)
                .before(weapon_ui::navigation)
                .before(input)
                .before(player::move_player),
        )
        .add_systems(
            Update,
            ranged_capture::observe
                .after(first_person::update)
                .after(gun_smoke_view::update)
                .after(weapon_view::update)
                .after(client::send_input),
        )
        .add_systems(
            Update,
            weapon_editor_capture::drive
                .after(client::receive)
                .before(input)
                .before(weapon_ui::navigation)
                .before(inventory_ui::input),
        )
        .add_systems(
            Update,
            weapon_editor_capture::observe
                .after(weapon_ui::controls)
                .after(inventory_ui::drag_feedback)
                .after(bitmap_ui::update)
                .after(client::send_input),
        )
        .add_systems(
            Update,
            (
                behavior_ui::capture_input,
                client_options_capture::keyboard,
                (
                    walk_bob::restore,
                    client::receive,
                    player::smooth_camera,
                    item_icons::request,
                    item_icons::render,
                )
                    .chain(),
                ui::buttons,
                (
                    sleep_ui::close_panels,
                    vital_stats_ui::navigation,
                    creative_ui::input,
                    inventory_ui::input,
                    inventory_ui::display,
                    inventory_ui::crafting_labels,
                    furnace_ui::update,
                    chest_ui::update,
                    creative_ui::update,
                    clothing_ui::update,
                    inventory_ui::drag_feedback,
                )
                    .chain(),
                wildlife::bind_legs.before(wildlife::update),
                wildlife::update,
                input,
                intro::update,
                (
                    player::move_player,
                    course_interaction,
                    vitals_ui::audit,
                    screen_overlays_ui::audit,
                    water_view_ui::audit,
                    calendar_ui::audit,
                    weather_ui::audit,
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
                    .chain(),
                (client::send_input, walk_bob::apply).chain(),
                (client::avatars, clothing_view::update).chain(),
                (
                    health_view::update,
                    first_person::update,
                    miner_ui::observe_gate,
                    material_audio_view::update,
                    hit_value_view::update,
                    metabolism_view::update,
                )
                    .chain(),
                dropped::update,
                (
                    blast_view::update,
                    fire_atlas::update,
                    campfire_view::update,
                    on_fire_view::update,
                    burnt_view::update,
                    kill_view::update,
                    gun_smoke_view::update,
                    block_debris_view::update,
                    thermometer_view::update,
                    weather_view::update,
                    weather_splash_view::update,
                )
                    .chain(),
                render::stream,
                (
                    sun,
                    liquid_fog_ui::update,
                    world_fog_view::sync,
                    air_fog_view::update,
                    sky_ui::audit,
                    sky::update,
                    lightning_view::update,
                )
                    .chain(),
                (
                    ui::refresh,
                    sleep_ui::update,
                    vital_stats_ui::update,
                    vitals_ui::update,
                    messages_ui::update,
                    screen_overlays_ui::update,
                    water_view_ui::update,
                    liquid_fog_ui::audit,
                    air_fog_ui::audit,
                    air_fog_ui::world_audit,
                    world_fog_ui::audit,
                    weather_blend_ui::audit,
                    sky_ui::world_audit,
                    (
                        lightning_ui::audit,
                        lightning_ui::world_audit,
                        stars_ui::audit,
                    ),
                    stars_ui::world_audit,
                )
                    .chain(),
                cursor,
                client::checkpoint,
            )
                .chain(),
        )
        .run();
    Ok(())
}
// Acceptance courses may issue one ordinary use input once replicated terrain is ready.
// This still goes through ClientIo, observed targets and the production authority raycast.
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

fn setup(mut commands: Commands, mut view: ResMut<InitialView>) {
    let body = view.1.take().unwrap();
    let rotation = Quat::from_euler(EulerRot::YXZ, body.yaw, body.pitch, 0.);
    commands.spawn((
        body,
        Camera3d::default(),
        IsDefaultUiCamera,
        Visibility::Visible,
        Tonemapping::None,
        DebandDither::Disabled,
        Projection::Perspective(PerspectiveProjection {
            fov: 80f32.to_radians(),
            far: 2048.,
            ..default()
        }),
        Transform::from_translation(view.0).with_rotation(rotation),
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
            ..default()
        },
        Transform::default(),
    ));
}
#[expect(
    clippy::too_many_arguments,
    reason = "desktop navigation and independent modal contexts"
)]
fn input(
    keys: Res<ButtonInput<KeyCode>>,
    mut client: ResMut<client::Client>,
    mut game: ResMut<Session>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut dialog: ResMut<creative_ui::CategoryDialog>,
    mut locale: ResMut<i18n::I18n>,
    capture: Res<CaptureWindow>,
    voltage: Res<voltage_ui::State>,
) {
    if voltage.blocks() {
        return;
    }
    if matches!(game.page, Page::Stats | Page::Debug) {
        return;
    }
    if matches!(
        game.page,
        Page::Worlds | Page::NewWorld | Page::Properties | Page::WorldOptions | Page::Loading
    ) {
        return;
    }
    if dialog.open && keys.just_pressed(KeyCode::Escape) {
        dialog.open = false;
        return;
    }
    if game.playing
        && game.health > 0.
        && !game.sleep.as_ref().is_some_and(|s| s.blocked())
        && game.intro.is_none()
        && keys.just_pressed(KeyCode::KeyE)
    {
        game.open_bench(2);
        client.queue(protocol::Intent::CloseCrafting);
        return;
    }
    if game.playing
        && game.health > 0.
        && !game.sleep.as_ref().is_some_and(|s| s.blocked())
        && game.intro.is_none()
        && keys.just_pressed(KeyCode::KeyC)
    {
        game.open_bench(2);
        game.clothing_open = true;
        client.queue(protocol::Intent::CloseCrafting);
        return;
    }
    if game.page == Page::Craft
        && (keys.just_pressed(KeyCode::KeyE)
            || keys.just_pressed(KeyCode::Escape)
            || ((game.clothing_open || game.weapon_edit.is_some())
                && keys.just_pressed(KeyCode::KeyC)))
    {
        game.resume();
        client.queue(protocol::Intent::CloseCrafting);
        return;
    }
    if game.playing && (keys.just_pressed(KeyCode::Escape) || (!window.focused && !capture.0)) {
        game.playing = false;
        game.save_now = true;
        game.page = Page::Pause;
    } else if !game.playing
        && game.page == Page::Pause
        && client.connected
        && keys.just_pressed(KeyCode::Enter)
    {
        game.resume();
    } else if !game.playing && game.page == Page::Settings {
        if keys.just_pressed(KeyCode::Minus) {
            game.sensitivity = (game.sensitivity - 0.1).max(0.2);
        }
        if keys.just_pressed(KeyCode::Equal) {
            game.sensitivity = (game.sensitivity + 0.1).min(3.);
        }
        if keys.just_pressed(KeyCode::KeyL)
            && let Err(error) = locale.cycle()
        {
            game.notice = error;
        }
        if keys.just_pressed(KeyCode::KeyM) {
            game.sound = !game.sound;
        }
    }
}
fn cursor(
    voltage: Res<voltage_ui::State>,
    mut game: ResMut<Session>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    capture: Res<CaptureWindow>,
    keys: Res<ButtonInput<KeyCode>>,
) {
    let playing = game.playing
        && !capture.0
        && !voltage.open()
        && !time_controls::pointer_requested(&game, &keys);
    let lock = if playing {
        CursorGrabMode::Locked
    } else {
        CursorGrabMode::None
    };
    if cursor.grab_mode != lock {
        cursor.grab_mode = lock;
    }
    if cursor.visible == playing {
        cursor.visible = !playing;
    }
    game.just_entered = false;
}
fn sun(
    game: Res<Session>,
    mut sun: Single<(&mut DirectionalLight, &mut Transform), With<Sun>>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut clear: ResMut<ClearColor>,
    mut fog: Single<&mut DistanceFog, With<Player>>,
) {
    let phase = game.environment.time_of_day * std::f32::consts::TAU;
    let elevation = -phase.cos();
    let day = game.environment.sky;
    sun.0.illuminance = 3900. * elevation.max(0.) * (1. - game.weather.precipitation);
    sun.1.rotation = Transform::from_xyz(phase.cos(), elevation, 0.4)
        .looking_at(Vec3::ZERO, Vec3::Y)
        .rotation;
    ambient.brightness = 45. + 235. * day;
    let clear_sky = Vec3::new(0.035 + 0.425 * day, 0.05 + 0.63 * day, 0.105 + 0.805 * day);
    // Original overcast sky endpoint; the existing enhanced clear-sky palette
    // remains the baseline until the complete directional sky dome is ported.
    let rgb = clear_sky.lerp(Vec3::new(0.65, 0.68, 0.7) * day, game.weather.precipitation);
    let sky = Color::srgb(rgb.x, rgb.y, rgb.z);
    clear.0 = sky;
    fog.color = sky;
}
