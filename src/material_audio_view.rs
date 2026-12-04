//! Client-only queue/admission/device playback of server-authorized material sounds.
use crate::{Session, audio_queue::Queue, client::Client, material_audio::pitch_multiplier};
use bevy::prelude::*;
use serde::Serialize;
use std::collections::{BTreeSet, VecDeque};
#[derive(Component)]
pub struct MaterialSoundEntity(pub u64);
#[derive(Clone, Serialize)]
pub struct PlayedSound {
    pub id: u64,
    pub path: String,
    pub volume: f32,
    pub queued_volume: f32,
    pitch: f32,
    speed: f32,
    scheduled: f64,
    pub played: f64,
    pub position: [f32; 3],
    pub minimum: f32,
}
#[derive(Serialize)]
pub struct ObservedSink {
    pub id: u64,
    volume: f32,
    speed: f32,
}
#[derive(Resource, Default)]
pub struct Presentation {
    queue: Queue,
    last: u64,
    pub received: usize,
    pub played: usize,
    pub dropped: usize,
    active_sinks: BTreeSet<u64>,
    pub observed: usize,
    recent_sinks: VecDeque<ObservedSink>,
    recent: VecDeque<PlayedSound>,
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    game: Res<'w, Session>,
    client: ResMut<'w, Client>,
    assets: Res<'w, AssetServer>,
    time: Res<'w, Time<Real>>,
    display: ResMut<'w, Presentation>,
}
pub fn update(
    mut commands: Commands,
    view: View,
    sinks: Query<(&AudioSink, &MaterialSoundEntity)>,
) {
    let View {
        game,
        mut client,
        assets,
        time,
        mut display,
    } = view;
    let current: BTreeSet<_> = sinks.iter().map(|(_, tag)| tag.0).collect();
    for (sink, tag) in &sinks {
        if !display.active_sinks.contains(&tag.0) {
            display.observed += 1;
            display.recent_sinks.push_back(ObservedSink {
                id: tag.0,
                volume: sink.volume().to_linear(),
                speed: sink.speed(),
            });
            if display.recent_sinks.len() > 32 {
                display.recent_sinks.pop_front();
            }
        }
    }
    display.active_sinks = current;
    for sound in std::mem::take(&mut client.material_sounds) {
        if sound.id <= display.last {
            continue;
        }
        display.last = sound.id;
        display.received += 1;
        display.queue.push(sound);
    }
    let before = display.queue.sounds.len();
    let settings = crate::sound_settings::gain(game.sound);
    let played = display
        .queue
        .update(game.game_time, settings, true, |_| time.elapsed_secs_f64());
    display.dropped += before - display.queue.sounds.len() - played.len();
    for sound in played {
        let speed = crate::material_audio::engine_pitch(pitch_multiplier(sound.pitch));
        let queued_volume = sound.volume * settings;
        let volume = crate::material_audio::engine_volume(queued_volume);
        let path = format!("imported/{}.wav", sound.name);
        commands.spawn((
            MaterialSoundEntity(sound.id),
            AudioPlayer::new(assets.load(path.clone())),
            PlaybackSettings::DESPAWN
                .with_volume(bevy::audio::Volume::Linear(volume))
                .with_speed(speed),
        ));
        display.played += 1;
        display.recent.push_back(PlayedSound {
            id: sound.id,
            path,
            volume,
            queued_volume,
            pitch: sound.pitch,
            speed,
            scheduled: sound.at,
            played: game.game_time,
            position: sound.position,
            minimum: sound.minimum,
        });
        if display.recent.len() > 32 {
            display.recent.pop_front();
        }
    }
}
impl Presentation {
    pub fn recent(&self) -> &VecDeque<PlayedSound> {
        &self.recent
    }

    pub fn observed_sinks(&self) -> &VecDeque<ObservedSink> {
        &self.recent_sinks
    }

    pub fn report(&self) -> serde_json::Value {
        serde_json::json!({"default_sound_volume":crate::sound_settings::DEFAULT_VOLUME,"received":self.received,"played":self.played,"dropped":self.dropped,"pending":self.queue.sounds.len(),"observed_sink_count":self.observed,"active_sinks":self.active_sinks.len(),"observed_sinks":self.recent_sinks,"recent":self.recent})
    }
}
