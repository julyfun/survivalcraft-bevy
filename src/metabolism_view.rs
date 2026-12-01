//! Only the owning client's non-spatial original panting loop. No physiology here.
use crate::Session;
use bevy::prelude::*;
#[derive(Component)]
pub struct Panting;
#[derive(Resource, Default)]
pub struct Presentation {
    pub entity: Option<Entity>,
    pub started: u64,
    pub stopped: u64,
    pub observed: u64,
    pub last: Option<serde_json::Value>,
}
pub fn update(
    mut commands: Commands,
    game: Res<Session>,
    assets: Res<AssetServer>,
    mut display: ResMut<Presentation>,
    mut sinks: Query<&mut AudioSink, With<Panting>>,
) {
    let breath = game.metabolism.as_ref().map(|m| &m.breath);
    let playing = breath.is_some_and(|b| b.playing);
    if !playing {
        if let Some(entity) = display.entity.take() {
            commands.entity(entity).despawn();
            display.stopped += 1;
        }
        return;
    }
    let breath = breath.unwrap();
    let volume = if game.sound && game.playing {
        crate::sound_settings::device_volume(breath.volume)
    } else {
        0.
    };
    if display.entity.is_none() {
        display.entity = Some(
            commands
                .spawn((
                    Panting,
                    AudioPlayer::new(assets.load("imported/Audio/HumanPanting.wav")),
                    PlaybackSettings::LOOP
                        .with_volume(bevy::audio::Volume::Linear(volume))
                        .with_speed(breath.speed),
                ))
                .id(),
        );
        display.started += 1;
    }
    for mut sink in &mut sinks {
        sink.set_volume(bevy::audio::Volume::Linear(volume));
        sink.set_speed(breath.speed);
        display.observed += 1;
        display.last = Some(
            serde_json::json!({"volume":sink.volume().to_linear(),"speed":sink.speed(),"server_volume":breath.volume,"server_speed":breath.speed}),
        );
    }
}
