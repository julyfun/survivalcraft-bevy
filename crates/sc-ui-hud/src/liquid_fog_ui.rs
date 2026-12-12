//! Original liquid haze through Bevy's real 3D distance-fog pipeline.
use sc_client::{
    Player,
    Session,
};
use sc_render::liquid_fog::{self, Fog};
use bevy::prelude::*;
pub use sc_client::bridge::LiquidFogPresentation as Presentation;
pub fn apply(value: Option<&Fog>, target: &mut DistanceFog) {
    if let Some(f) = value {
        target.color = Color::srgba(
            f32::from(f.color[0]) / 255.,
            f32::from(f.color[1]) / 255.,
            f32::from(f.color[2]) / 255.,
            if f.density > 0. {
                f32::from(f.color[3]) / 255.
            } else {
                0.
            },
        );
        target.falloff = FogFalloff::Linear {
            start: f.start,
            end: if f.density > 0. {
                f.start + 1. / f.density
            } else {
                f.start + 1.
            },
        };
    } else {
        target.falloff = FogFalloff::Linear {
            start: 41.,
            end: 67.,
        };
    }
    target.directional_light_color = Color::NONE;
}
pub fn update(
    world: Res<sc_world::terrain::Terrain>,
    game: Res<Session>,
    mut camera: Single<(&Transform, &mut DistanceFog), With<Player>>,
    mut clear: ResMut<ClearColor>,
    mut sky: Query<&mut Visibility, With<sc_render::sky::SkyLayer>>,
    mut view: ResMut<Presentation>,
) {
    view.active = liquid_fog::sample(&world, camera.0.translation, game.elapsed);
    apply(view.active.as_ref(), &mut camera.1);
    if view.active.is_some() {
        clear.0 = camera.1.color.with_alpha(1.);
    }
    for mut visible in &mut sky {
        *visible = if view.active.is_some() {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    if let FogFalloff::Linear { start, end } = camera.1.falloff {
        view.applied_falloff = [start, end];
    }
    let c = camera.1.color.to_srgba();
    view.applied_color = [c.red, c.green, c.blue, c.alpha];
}
