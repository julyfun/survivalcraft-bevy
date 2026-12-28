//! Default sound volume is 0.5. Keep this
//! client gain separate from server event loudness and apply it before clamping.
pub const DEFAULT_VOLUME: f32 = 0.5;
pub fn gain(enabled: bool) -> f32 {
    if enabled { DEFAULT_VOLUME } else { 0. }
}
pub fn device_volume(source: f32) -> f32 {
    sc_world::material_audio::engine_volume(source * DEFAULT_VOLUME)
}

/// Ambient sound real-time lerp, saturation and audible threshold.
pub fn mix_ambient(old: f32, target: f32, dt: f32, settings: f32) -> (f32, bool) {
    let volume = (old + (settings * target - old) * (3. * dt).clamp(0., 1.)).clamp(0., 1.);
    (volume, volume > 0.5 * (0.05 * settings))
}

pub fn update_ambient_loop(sink: &mut bevy::audio::AudioSink, volume: f32, playing: bool) {
    use bevy::audio::{AudioSinkPlayback, Volume};
    sink.set_volume(Volume::Linear(volume));
    if playing {
        sink.play();
    } else {
        sink.pause();
    }
}

#[cfg(test)]
#[test]
fn original_default_gain_applies_before_engine_volume_clamp() {
    assert_eq!(gain(false), 0.);
    assert_eq!(device_volume(0.5), 0.25);
    assert_eq!(device_volume(1.), 0.5);
    assert_eq!(device_volume(3.), 1.);
}
