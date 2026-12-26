//! Client presentation lifetime. Switching worlds replaces the replica and its
//! transient views; all gameplay and saves remain owned by the ServerApp.
use sc_client::{
    Session,
    client::Welcome,
};
use bevy::prelude::*;

fn despawn<T: Component>(world: &mut World) {
    let entities: Vec<_> = world
        .query_filtered::<Entity, With<T>>()
        .iter(world)
        .collect();
    for entity in entities {
        if world.get_entity(entity).is_ok() {
            world.despawn(entity);
        }
    }
}
fn reset<T: Resource + Default>(world: &mut World) {
    world.insert_resource(T::default());
}
fn loading_session(world: &mut World, welcome: &Welcome, keep_cover: bool) -> Session {
    let mut game = Session::from_welcome(welcome);
    let mut previous = world.resource_mut::<Session>();
    game.sound = previous.sound;
    game.menu_navigation = previous.menu_navigation.take().map(|navigation| {
        if keep_cover && previous.page == sc_client::Page::Loading {
            navigation
        } else {
            Default::default()
        }
    });
    game.page = sc_client::Page::Loading;
    game
}

pub fn clear(world: &mut World) {
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    crate::web_preview::clear_effects();
    if let Some(mut ready) = world.get_resource_mut::<sc_render::world_ready::Bridge>() {
        ready.invalidate();
    }
    if world.contains_resource::<sc_render::render::Landscape>() {
        world.resource_scope(|world, mut scene: Mut<sc_render::render::Landscape>| {
            scene.reset(&mut world.commands());
        });
        world.flush();
    }
    despawn::<sc_client::Player>(world);
    despawn::<sc_client::Sun>(world);
    despawn::<sc_client::bridge::WorldScoped>(world);
    reset::<sc_client::bridge::PresentationStage>(world);
    sc_render::weather_view::clear(world);
    sc_render::weather_splash_view::clear(world);
    sc_render::thermometer_view::clear(world);
    sc_render::wildlife::clear(world);
    sc_render::first_person::clear(world);
    despawn::<sc_render::dropped::Dropped>(world);
    despawn::<sc_client::client::PlayerAvatar>(world);
    despawn::<sc_render::blast_view::Flight>(world);
    despawn::<sc_render::blast_view::ExplosionSprite>(world);
    despawn::<sc_render::burnt_view::Sprite>(world);
    despawn::<sc_render::kill_view::Sprite>(world);
    despawn::<sc_render::shapeshift::Sprite>(world);
    despawn::<sc_render::fireworks_view::Batch>(world);
    despawn::<sc_render::gun_smoke_view::Sprite>(world);
    despawn::<sc_render::lamp_view::Light>(world);
    despawn::<sc_render::block_debris_view::Fragments>(world);
    despawn::<sc_render::on_fire_view::Flame>(world);
    despawn::<sc_render::on_fire_view::FireLoop>(world);
    despawn::<sc_render::campfire_view::Flame>(world);
    despawn::<sc_render::weather_view::RainLoop>(world);
    despawn::<sc_render::metabolism_view::Panting>(world);
    despawn::<sc_render::material_audio_view::MaterialSoundEntity>(world);
    despawn::<sc_render::lightning_view::ThunderSound>(world);
    despawn::<sc_render::hit_value_view::Glyphs>(world);
    despawn::<sc_render::intro::Ship>(world);
    despawn::<sc_render::intro::Message>(world);
    let world_audio: Vec<_> = world
        .query_filtered::<Entity, (
            With<AudioPlayer<AudioSource>>,
            Without<sc_ui_hud::ui::frontend::MenuSound>,
        )>()
        .iter(world)
        .collect();
    for entity in world_audio {
        world.despawn(entity);
    }
    reset::<sc_render::blast_view::Presentation>(world);
    reset::<sc_render::burnt_view::Presentation>(world);
    reset::<sc_render::kill_view::Presentation>(world);
    reset::<sc_render::shapeshift::Presentation>(world);
    reset::<sc_render::fireworks_view::Presentation>(world);
    reset::<sc_render::gun_smoke_view::Presentation>(world);
    reset::<sc_render::first_person::AimPose>(world);
    reset::<sc_render::block_debris_view::Presentation>(world);
    reset::<sc_render::on_fire_view::Presentation>(world);
    reset::<sc_render::campfire_view::Presentation>(world);
    reset::<sc_render::material_audio_view::Presentation>(world);
    reset::<sc_render::metabolism_view::Presentation>(world);
    reset::<sc_render::hit_value_view::Presentation>(world);
    reset::<sc_render::health_view::DeathCamera>(world);
    reset::<sc_client::bridge::ChatInputState>(world);
    let text_hooks = world.get_resource::<sc_client::bridge::PlatformTextHooks>().copied();
    if let Some(mut composer) = world.get_resource_mut::<sc_ui_hud::messages_ui::ChatComposer>() {
        composer.reset(text_hooks.as_ref());
    }
    if let Some(mut chat_log) = world.get_resource_mut::<sc_client::chat::ChatLog>() {
        chat_log.clear_session();
    }
    reset::<sc_ui_hud::water_view_ui::Presentation>(world);
    reset::<sc_ui_hud::liquid_fog_ui::Presentation>(world);
    reset::<sc_ui_hud::inventory_ui::Gesture>(world);
    reset::<sc_ui_hud::creative_ui::CategoryDialog>(world);
    reset::<sc_ui_hud::vital_stats_ui::DialogState>(world);
    reset::<sc_ui_hud::edit_ui::State>(world);
    if let Some(mut lightning) = world.get_resource_mut::<sc_render::lightning_view::Presentation>() {
        lightning.reset();
    }
    if let Some(mut catalog) = world.get_resource_mut::<sc_world::catalog::Catalog>()
        && !catalog.creatures.extra().is_empty()
    {
        catalog.creatures = catalog.creatures.base().clone();
    }
    if let Some(mod_assets) = world.get_resource::<sc_client::asset_pack::ModAssetRoots>() {
        mod_assets.clear();
    }
    if let Some(mut locale) = world.get_resource_mut::<sc_i18n::i18n::I18n>() {
        locale.clear_mod_locales();
    }
    let menu = Welcome::menu();
    let replica = menu.replica(world.resource::<sc_world::catalog::Catalog>());
    world.insert_resource(replica);
    let session = loading_session(world, &menu, false);
    world.insert_resource(session);
}
pub fn apply_welcome_mods(
    catalog: &mut sc_world::catalog::Catalog,
    mod_assets: Option<&sc_client::asset_pack::ModAssetRoots>,
    locale: Option<&mut sc_i18n::i18n::I18n>,
    welcome: &Welcome,
) -> Result<(), String> {
    let mounted = welcome.mods.iter().filter_map(|m| m.landform_hash);
    if !mounted.eq(welcome
        .terrain
        .as_deref()
        .map(sc_world::terrain::landform_hash))
    {
        return Err("Mounted terrain does not match the server's landform".into());
    }
    let previous = catalog.creatures.clone();
    if !welcome.creatures.is_empty() || !catalog.creatures.extra().is_empty() {
        catalog.creatures = catalog.creatures.base().extend(&welcome.creatures)?;
    }
    if let Some(locale) = locale {
        let overlays: Vec<_> = welcome
            .mods
            .iter()
            .map(|m| (m.locale_en.as_deref(), m.locale_zh.as_deref()))
            .collect();
        if let Err(error) = locale.set_mod_locales(&overlays) {
            catalog.creatures = previous;
            return Err(error);
        }
    }
    if let Some(mod_assets) = mod_assets {
        mod_assets.set_roots(
            welcome
                .mods
                .iter()
                .map(|m| (m.id.clone(), m.root.join("assets"))),
        );
    }
    Ok(())
}

pub fn enter(
    world: &mut World,
    mut client: sc_client::client::Client,
    welcome: Welcome,
) -> Result<(), String> {
    let applied = if world.contains_resource::<sc_world::catalog::Catalog>() {
        world.resource_scope(|world, mut catalog: Mut<sc_world::catalog::Catalog>| {
            let mod_assets = world.get_resource::<sc_client::asset_pack::ModAssetRoots>().cloned();
            match world.get_resource_mut::<sc_i18n::i18n::I18n>() {
                Some(mut locale) => {
                    apply_welcome_mods(&mut catalog, mod_assets.as_ref(), Some(&mut locale), &welcome)
                }
                None => apply_welcome_mods(&mut catalog, mod_assets.as_ref(), None, &welcome),
            }
        })
    } else {
        Ok(())
    };
    if let Err(error) = applied {
        let _ = client.shutdown();
        return Err(error);
    }
    if let Some(mut ready) = world.get_resource_mut::<sc_render::world_ready::Bridge>() {
        ready.invalidate();
    }
    let replica = welcome.replica(world.resource::<sc_world::catalog::Catalog>());
    let mut game = loading_session(world, &welcome, true);
    // The transport may be ready before replica meshes and image uploads. The
    // lifecycle controller keeps its loading screen until the first view warms.
    game.started = true;
    let position = Vec3::from_array(welcome.you.position);
    if let Some(mut view) = world.get_resource_mut::<sc_client::InitialView>() {
        view.0 = position;
    } else {
        world.insert_resource(sc_client::InitialView(position, None));
    }
    let mut camera =
        world.query_filtered::<(&mut Transform, &mut sc_client::Player), With<sc_client::Player>>();
    let mut updated = false;
    for (mut transform, mut player) in camera.iter_mut(world) {
        player.yaw = welcome.you.yaw;
        player.pitch = welcome.you.pitch;
        player.motion = Default::default();
        player.bob = Default::default();
        transform.translation = position;
        transform.rotation = Quat::from_euler(EulerRot::YXZ, player.yaw, player.pitch, 0.);
        updated = true;
    }
    if !updated {
        let player = sc_client::Player {
            yaw: welcome.you.yaw,
            pitch: welcome.you.pitch,
            ..default()
        };
        let mut commands = world.commands();
        crate::spawn_world_camera(&mut commands, position, player);
        world.flush();
    }
    world.insert_resource(replica);
    world.insert_resource(game);
    if let Some(mut chat_log) = world.get_resource_mut::<sc_client::chat::ChatLog>() {
        chat_log.bind(client.world_id, &client.chat_token);
    }
    world.insert_resource(client);
    Ok(())
}

pub fn reenter(world: &mut World, client: sc_client::client::Client, welcome: Welcome, playing: bool) {
    clear(world);
    if let Err(error) = enter(world, client, welcome) {
        bevy::log::error!("Failed to reenter world: {error}");
        clear(world);
        if let Some(mut browser) = world.get_resource_mut::<sc_ui_menu::world_menu::Browser>() {
            browser.show_error_dialog(error);
        }
        return;
    }
    world.resource_scope(|world, mut browser: Mut<sc_ui_menu::world_menu::Browser>| {
        let mut game = world.resource_mut::<Session>();
        if playing {
            game.resume();
        } else {
            game.page = sc_client::Page::Pause;
        }
        browser.begin_entry(&mut game);
    });
}
