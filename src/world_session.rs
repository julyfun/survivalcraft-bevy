//! Client presentation lifetime. Switching worlds replaces the replica and its
//! transient views; all gameplay and saves remain owned by the ServerApp.
use crate::{Session, client::Welcome};
use bevy::prelude::*;

fn despawn<T: Component>(world: &mut World) {
    let entities: Vec<_> = world
        .query_filtered::<Entity, With<T>>()
        .iter(world)
        .collect();
    for entity in entities {
        world.despawn(entity);
    }
}
fn reset<T: Resource + Default>(world: &mut World) {
    world.insert_resource(T::default());
}
pub fn clear(world: &mut World) {
    if let Some(mut ready) = world.get_resource_mut::<crate::world_ready::Bridge>() {
        ready.invalidate();
    }
    world.resource_scope(|world, mut scene: Mut<crate::render::Landscape>| {
        scene.reset(&mut world.commands());
    });
    world.flush();
    crate::weather_view::clear(world);
    crate::weather_splash_view::clear(world);
    crate::thermometer_view::clear(world);
    crate::wildlife::clear(world);
    despawn::<crate::dropped::Dropped>(world);
    despawn::<crate::client::PlayerAvatar>(world);
    despawn::<crate::blast_view::Flight>(world);
    despawn::<crate::blast_view::ExplosionSprite>(world);
    despawn::<crate::burnt_view::Sprite>(world);
    despawn::<crate::kill_view::Sprite>(world);
    despawn::<crate::gun_smoke_view::Sprite>(world);
    despawn::<crate::lamp_view::Light>(world);
    despawn::<crate::block_debris_view::Fragments>(world);
    despawn::<crate::on_fire_view::Flame>(world);
    despawn::<crate::on_fire_view::FireLoop>(world);
    despawn::<crate::campfire_view::Flame>(world);
    despawn::<crate::weather_view::RainLoop>(world);
    despawn::<crate::metabolism_view::Panting>(world);
    despawn::<crate::material_audio_view::MaterialSoundEntity>(world);
    despawn::<crate::lightning_view::ThunderSound>(world);
    despawn::<crate::hit_value_view::Glyphs>(world);
    despawn::<crate::intro::Ship>(world);
    despawn::<crate::intro::ShorePlayer>(world);
    despawn::<crate::intro::Message>(world);
    despawn::<AudioPlayer<AudioSource>>(world);
    reset::<crate::blast_view::Presentation>(world);
    reset::<crate::burnt_view::Presentation>(world);
    reset::<crate::kill_view::Presentation>(world);
    reset::<crate::gun_smoke_view::Presentation>(world);
    reset::<crate::first_person::AimPose>(world);
    reset::<crate::block_debris_view::Presentation>(world);
    reset::<crate::on_fire_view::Presentation>(world);
    reset::<crate::campfire_view::Presentation>(world);
    reset::<crate::material_audio_view::Presentation>(world);
    reset::<crate::metabolism_view::Presentation>(world);
    reset::<crate::hit_value_view::Presentation>(world);
    reset::<crate::health_view::DeathCamera>(world);
    reset::<crate::messages_ui::Queue>(world);
    reset::<crate::water_view_ui::Presentation>(world);
    reset::<crate::liquid_fog_ui::Presentation>(world);
    reset::<crate::inventory_ui::Gesture>(world);
    reset::<crate::creative_ui::CategoryDialog>(world);
    reset::<crate::voltage_ui::State>(world);
    world
        .resource_mut::<crate::lightning_view::Presentation>()
        .reset();
    let menu = Welcome::menu();
    let replica = menu.replica(world.resource::<crate::catalog::Catalog>());
    world.insert_resource(replica);
    let mut session = Session::from_welcome(&menu);
    let previous = world.resource::<Session>();
    session.sensitivity = previous.sensitivity;
    session.sound = previous.sound;
    session.page = crate::Page::Loading;
    world.insert_resource(session);
}
pub fn enter(world: &mut World, client: crate::client::Client, welcome: Welcome) {
    if let Some(mut ready) = world.get_resource_mut::<crate::world_ready::Bridge>() {
        ready.invalidate();
    }
    let replica = welcome.replica(world.resource::<crate::catalog::Catalog>());
    let mut game = Session::from_welcome(&welcome);
    let previous = world.resource::<Session>();
    game.sensitivity = previous.sensitivity;
    game.sound = previous.sound;
    // The transport may be ready before replica meshes and image uploads. The
    // lifecycle controller keeps its loading screen until the first view warms.
    game.started = true;
    game.page = crate::Page::Loading;
    let mut camera =
        world.query_filtered::<(&mut Transform, &mut crate::Player), With<crate::Player>>();
    for (mut transform, mut player) in camera.iter_mut(world) {
        player.yaw = welcome.you.yaw;
        player.pitch = welcome.you.pitch;
        player.motion = Default::default();
        transform.translation = Vec3::from_array(welcome.you.position);
        transform.rotation = Quat::from_euler(EulerRot::YXZ, player.yaw, player.pitch, 0.);
    }
    world.insert_resource(replica);
    world.insert_resource(game);
    world.insert_resource(client);
}

pub fn reenter(world: &mut World, client: crate::client::Client, welcome: Welcome, playing: bool) {
    clear(world);
    enter(world, client, welcome);
    world.resource_scope(|world, mut browser: Mut<crate::world_menu::Browser>| {
        let mut game = world.resource_mut::<Session>();
        if playing {
            game.resume();
        } else {
            game.page = crate::Page::Pause;
        }
        browser.begin_entry(&mut game);
    });
}
