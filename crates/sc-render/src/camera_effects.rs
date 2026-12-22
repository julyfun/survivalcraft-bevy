use bevy::{
    camera::Hdr,
    core_pipeline::tonemapping::Tonemapping,
    light::{CascadeShadowConfig, CascadeShadowConfigBuilder},
    post_process::bloom::{Bloom, BloomPrefilter},
    prelude::*,
};
use sc_client::options::{GraphicsOptions, Options};

pub struct CameraEffect {
    pub option: &'static str,
    pub enabled_value: &'static str,
    pub requires: &'static [(&'static str, &'static str)],
    pub tonemapping: Tonemapping,
    pub bloom_intensity: f32,
}

pub struct ShadowRule {
    pub option: &'static str,
    pub enabled_value: &'static str,
    pub requires: &'static [(&'static str, &'static str)],
}

#[derive(Resource, Default)]
pub struct CameraEffects {
    registered: Vec<CameraEffect>,
    shadows: Vec<ShadowRule>,
}
impl CameraEffects {
    pub fn register(&mut self, effect: CameraEffect) { self.registered.push(effect); }
    pub fn register_shadow(&mut self, rule: ShadowRule) { self.shadows.push(rule); }
    pub fn selected(&self, graphics: &GraphicsOptions) -> Option<&CameraEffect> {
        self.registered.iter().rev().find(|effect| {
            effect.requires.iter().all(|(slot, value)| graphics.selected(slot).id == *value)
                && graphics.selected(effect.option).id == effect.enabled_value
        })
    }
    pub fn shadows_enabled(&self, graphics: &GraphicsOptions) -> bool {
        self.shadows.iter().any(|rule| {
            rule.requires.iter().all(|(slot, value)| graphics.selected(slot).id == *value)
                && graphics.selected(rule.option).id == rule.enabled_value
        })
    }
}

type WorldCamera = (Entity, Has<Hdr>, Option<&'static Tonemapping>, Option<&'static Bloom>);
type WorldCameraFilter = (With<sc_client::Player>, Without<crate::first_person::FirstPersonCamera>);

pub fn apply_camera_effects(
    mut commands: Commands,
    effects: Res<CameraEffects>,
    options: Res<Options>,
    cameras: Query<WorldCamera, WorldCameraFilter>,
    mut suns: Query<(Entity, &mut DirectionalLight, Option<&CascadeShadowConfig>), With<sc_client::Sun>>,
) {
    let effect = effects.selected(&options.graphics);
    for (entity, hdr, tonemapping, bloom) in &cameras {
        let mut camera = commands.entity(entity);
        let wanted = effect.map_or(Tonemapping::None, |entry| entry.tonemapping);
        if tonemapping != Some(&wanted) { camera.insert(wanted); }
        if effect.is_some() && !hdr { camera.insert(Hdr); }
        if effect.is_none() && hdr { camera.remove::<Hdr>(); }
        let intensity = effect.map_or(0., |entry| entry.bloom_intensity);
        if intensity > 0. {
            if bloom.is_none_or(|value| value.intensity != intensity || value.prefilter.threshold != 1. || value.prefilter.threshold_softness != 0.25) {
                camera.insert(Bloom { intensity, prefilter: BloomPrefilter { threshold: 1., threshold_softness: 0.25 }, ..Bloom::NATURAL });
            }
        } else if bloom.is_some() { camera.remove::<Bloom>(); }
    }
    let shadows = effects.shadows_enabled(&options.graphics);
    for (entity, mut sun, cascades) in &mut suns {
        if sun.shadow_maps_enabled != shadows {
            sun.shadow_maps_enabled = shadows;
            sun.shadow_depth_bias = 0.04;
            sun.shadow_normal_bias = 1.5;
        }
        if shadows && cascades.is_none() {
            commands.entity(entity).insert(
                CascadeShadowConfigBuilder {
                    num_cascades: 1,
                    maximum_distance: 48.,
                    ..default()
                }
                .build(),
            );
        }
    }
}
