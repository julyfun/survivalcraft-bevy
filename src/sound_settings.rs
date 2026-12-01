//! Original SettingsManager.Initialize defaults SoundsVolume to 0.5. Keep this
//! client gain separate from server event loudness and apply it before clamping.
pub const DEFAULT_VOLUME: f32 = 0.5;
pub fn gain(enabled: bool) -> f32 {
    if enabled { DEFAULT_VOLUME } else { 0. }
}
pub fn device_volume(source: f32) -> f32 {
    crate::material_audio::engine_volume(source * DEFAULT_VOLUME)
}
#[cfg(test)]
#[test]
fn original_default_gain_applies_before_engine_volume_clamp() {
    assert_eq!(gain(false), 0.);
    assert_eq!(device_volume(0.5), 0.25);
    assert_eq!(device_volume(1.), 0.5);
    assert_eq!(device_volume(3.), 1.);
}
