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
    mut view: ResMut<Presentation>,
) {
    view.active = liquid_fog::sample(&world, camera.0.translation, game.elapsed);
    apply(view.active.as_ref(), &mut camera.1);
    if view.active.is_some() {
        clear.0 = camera.1.color.with_alpha(1.);
    }
    if let FogFalloff::Linear { start, end } = camera.1.falloff {
        view.applied_falloff = [start, end];
    }
    let c = camera.1.color.to_srgba();
    view.applied_color = [c.red, c.green, c.blue, c.alpha];
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::storage::ShaderBuffer;
    use sc_render::{
        air_fog_view, sky,
        sky_material::{SkyMaterial, SkyOverrideMaterial, SkyOverrides},
    };
    use sc_world::terrain::{Chunk, Terrain};

    #[test]
    fn sky_layers_stay_hidden_across_cached_fog_frames_and_water_transitions() {
        let mut app = App::new();
        app.add_plugins((
            bevy::app::TaskPoolPlugin::default(),
            AssetPlugin::default(),
        ))
        .init_asset::<Image>()
        .init_asset::<Mesh>()
        .init_asset::<SkyMaterial>()
        .init_asset::<SkyOverrideMaterial>()
        .init_asset::<sc_render::render::TerrainMaterial>()
        .init_asset::<ShaderBuffer>()
        .init_resource::<ClearColor>()
        .init_resource::<Presentation>()
        .init_resource::<air_fog_view::Presentation>()
        .init_resource::<sc_render::reflection::PlanarReflection>()
        .init_resource::<sky::Override>()
        .init_resource::<SkyOverrides>()
        .init_resource::<sc_client::options::Options>()
        .insert_resource(sc_client::client::Client::dormant())
        .insert_resource(Terrain::new(0, false));

        let mut session = Session::from_welcome(&sc_client::client::Welcome::menu());
        session.started = true;
        session.environment.time_of_day = 0.5;
        session.environment.starts = [0.2, 0.25, 0.75, 0.8];
        session.weather.fog_seed = 1;
        session.weather.fog_intensity = 1.;
        session.weather.fog_progress = 0.5;
        app.insert_resource(session);

        app.world_mut().spawn((
            Player::default(),
            Transform::from_xyz(0.5, 72.5, 0.5),
            DistanceFog::default(),
        ));
        app.add_systems(Startup, sky::setup).add_systems(
            Update,
            (update, air_fog_view::update, sky::update).chain(),
        );

        let layer_visibility = |world: &mut World, id: u8| {
            let mut q = world.query::<(&sky::SkyLayer, &Visibility)>();
            q.iter(world)
                .find_map(|(l, v)| (l.0 == id).then_some(*v))
                .expect("sky layer present")
        };

        // Frame 1: dense fog in air hides clouds (1) and daytime stars (5), keeps dome (0) visible.
        app.update();
        assert!(
            app.world()
                .resource::<sky::Presentation>()
                .frame
                .as_ref()
                .is_some_and(|f| f.sky_fog >= 1.)
        );
        assert_eq!(layer_visibility(app.world_mut(), 0), Visibility::Visible);
        assert_eq!(layer_visibility(app.world_mut(), 1), Visibility::Hidden);
        assert_eq!(layer_visibility(app.world_mut(), 5), Visibility::Hidden);

        // Frame 2: unchanged inputs hit sky::update cache; clouds and stars must remain hidden.
        app.update();
        assert_eq!(layer_visibility(app.world_mut(), 0), Visibility::Visible);
        assert_eq!(layer_visibility(app.world_mut(), 1), Visibility::Hidden);
        assert_eq!(layer_visibility(app.world_mut(), 5), Visibility::Hidden);

        // Frame 3: submerging in water hides all sky layers while keeping cached sky frame intact.
        {
            let mut terrain = app.world_mut().resource_mut::<Terrain>();
            let mut chunk = Chunk::empty();
            for y in 70..=75 {
                chunk.set(0, y, 0, 18);
            }
            terrain.chunks.insert(IVec2::ZERO, chunk);
        }
        app.update();
        assert!(!app.world().resource::<air_fog_view::Presentation>().height_enabled);
        assert!(app.world().resource::<sky::Presentation>().frame.is_some());
        for id in 0..6 {
            assert_eq!(layer_visibility(app.world_mut(), id), Visibility::Hidden);
        }

        // Frame 4: emerging back into air with unchanged time/camera restores exact layer states.
        app.world_mut().resource_mut::<Terrain>().chunks.clear();
        app.update();
        assert!(app.world().resource::<air_fog_view::Presentation>().height_enabled);
        assert_eq!(layer_visibility(app.world_mut(), 0), Visibility::Visible);
        assert_eq!(layer_visibility(app.world_mut(), 1), Visibility::Hidden);
        assert_eq!(layer_visibility(app.world_mut(), 5), Visibility::Hidden);
    }
}
