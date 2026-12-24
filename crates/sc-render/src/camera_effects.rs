use bevy::{
    camera::Hdr,
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter},
    prelude::*,
    render::view::ColorGrading,
};
use sc_client::options::{GraphicsOptions, Options};

pub struct CameraEffect {
    pub option: &'static str,
    pub enabled_value: &'static str,
    pub tonemapping: Tonemapping,
    pub color_grading: ColorGrading,
    pub bloom_intensity: f32,
}

#[derive(Resource, Default)]
pub struct CameraEffects {
    registered: Vec<CameraEffect>,
}
impl CameraEffects {
    pub fn register(&mut self, effect: CameraEffect) {
        self.registered.push(effect);
    }
    pub fn selected(&self, graphics: &GraphicsOptions) -> Option<&CameraEffect> {
        self.registered
            .iter()
            .rev()
            .find(|effect| graphics.selected(effect.option).id == effect.enabled_value)
    }
}

type WorldCamera = (
    Entity,
    Has<Hdr>,
    Option<&'static Tonemapping>,
    Option<&'static DebandDither>,
    Option<&'static ColorGrading>,
    Option<&'static Bloom>,
);
type WorldCameraFilter = (
    With<sc_client::Player>,
    Without<crate::first_person::FirstPersonCamera>,
    Without<crate::reflection::ReflectionCamera>,
);

pub fn apply_camera_effects(
    mut commands: Commands,
    effects: Res<CameraEffects>,
    options: Res<Options>,
    cameras: Query<WorldCamera, WorldCameraFilter>,
) {
    let effect = effects.selected(&options.graphics);
    let default_grading = ColorGrading::default();
    for (entity, hdr, tonemapping, dither, grading, bloom) in &cameras {
        let mut camera = commands.entity(entity);
        let wanted_tone = effect.map_or(Tonemapping::None, |entry| entry.tonemapping);
        if tonemapping != Some(&wanted_tone) {
            camera.insert(wanted_tone);
        }
        let wanted_dither = if effect.is_some() {
            DebandDither::Enabled
        } else {
            DebandDither::Disabled
        };
        if dither != Some(&wanted_dither) {
            camera.insert(wanted_dither);
        }
        let wanted_grading = effect.map_or(&default_grading, |entry| &entry.color_grading);
        if grading != Some(wanted_grading) {
            camera.insert(wanted_grading.clone());
        }
        if effect.is_some() && !hdr {
            camera.insert(Hdr);
        }
        if effect.is_none() && hdr {
            camera.remove::<Hdr>();
        }
        let intensity = effect.map_or(0., |entry| entry.bloom_intensity);
        if intensity > 0. {
            if bloom.is_none_or(|value| {
                value.intensity != intensity
                    || value.composite_mode != BloomCompositeMode::Additive
                    || value.prefilter.threshold != 1.
                    || value.prefilter.threshold_softness != 0.25
            }) {
                camera.insert(Bloom {
                    intensity,
                    composite_mode: BloomCompositeMode::Additive,
                    prefilter: BloomPrefilter {
                        threshold: 1.,
                        threshold_softness: 0.25,
                    },
                    ..Bloom::NATURAL
                });
            }
        } else if bloom.is_some() {
            camera.remove::<Bloom>();
        }
    }
}
