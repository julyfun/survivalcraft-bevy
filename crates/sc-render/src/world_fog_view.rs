//! World-asset material adaptation; authoritative state never enters this module.
use crate::air_fog_view::{self, FogMaterial};
use bevy::{camera::visibility::RenderLayers, prelude::*, world_serialization::WorldInstanceReady};
use std::collections::HashMap;
#[derive(Resource, Default)]
pub struct Models {
    pub cache: HashMap<AssetId<StandardMaterial>, (Handle<StandardMaterial>, Handle<FogMaterial>)>,
    pub converted: usize,
}
#[derive(Component)]
pub struct ModelSource(pub Handle<StandardMaterial>);
#[derive(bevy::ecs::system::SystemParam)]
pub struct Scenes<'w, 's> {
    roots: Query<'w, 's, Option<&'static RenderLayers>, With<WorldAssetRoot>>,
    children: Query<'w, 's, &'static Children>,
    meshes: Query<'w, 's, &'static MeshMaterial3d<StandardMaterial>>,
    base: Res<'w, Assets<StandardMaterial>>,
}
pub fn ready(
    event: On<WorldInstanceReady>,
    mut commands: Commands,
    scene: Scenes,
    mut cache: ResMut<Models>,
    mut fog: ResMut<Assets<FogMaterial>>,
) {
    let Ok(layers) = scene.roots.get(event.entity) else {
        return;
    };
    if layers.is_some_and(|l| !l.intersects(&RenderLayers::default())) {
        return;
    }
    for entity in scene.children.iter_descendants(event.entity) {
        let Ok(source) = scene.meshes.get(entity) else {
            continue;
        };
        let Some(base) = scene.base.get(&source.0) else {
            continue;
        };
        if !base.fog_enabled {
            continue;
        }
        let handle = cache
            .cache
            .entry(source.id())
            .or_insert_with(|| {
                let mut material = air_fog_view::material(base.clone());
                material.extension.model = true;
                (source.0.clone(), fog.add(material))
            })
            .1
            .clone();
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert((MeshMaterial3d(handle), ModelSource(source.0.clone())));
        cache.converted += 1;
    }
}
pub fn sync(
    mut events: MessageReader<AssetEvent<StandardMaterial>>,
    cache: Res<Models>,
    base: Res<Assets<StandardMaterial>>,
    mut fog: ResMut<Assets<FogMaterial>>,
) {
    for event in events.read() {
        if let AssetEvent::Modified { id } = event
            && let Some((_, handle)) = cache.cache.get(id)
            && let (Some(source), Some(mut target)) = (base.get(*id), fog.get_mut(handle))
        {
            target.base = source.clone();
        }
    }
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct ParticleAndItems<'w> {
    pub particles: ResMut<'w, Assets<crate::weather_splash_view::SplashMaterial>>,
    pub fog: Res<'w, air_fog_view::Presentation>,
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct Diagnostics<'w, 's> {
    sources: Query<'w, 's, (&'static ModelSource, &'static MeshMaterial3d<FogMaterial>)>,
    hands: FirstPersonHandMaterials<'w, 's>,
    helds: FirstPersonHeldMaterials<'w, 's>,
    standard: Res<'w, Assets<StandardMaterial>>,
    fog: Res<'w, Assets<FogMaterial>>,
    air: Res<'w, air_fog_view::Presentation>,
    legs: Query<'w, 's, (), With<crate::wildlife::Leg>>,
    particles: Res<'w, Assets<crate::weather_splash_view::SplashMaterial>>,
    clothes: Res<'w, Assets<crate::clothing_view::ClothingMaterial>>,
    assets: Res<'w, AssetServer>,
}
type FirstPersonHandMaterials<'w, 's> =
    Query<'w, 's, &'static MeshMaterial3d<StandardMaterial>, With<crate::first_person::Hand>>;
type FirstPersonHeldMaterials<'w, 's> =
    Query<'w, 's, &'static MeshMaterial3d<FogMaterial>, With<crate::first_person::Held>>;
impl Diagnostics<'_, '_> {
    pub fn report(&self, server_creatures: usize) -> serde_json::Value {
        let linked = self
            .sources
            .iter()
            .filter(|(source, target)| {
                self.standard.get(&source.0).is_some()
                    && self
                        .fog
                        .get(&target.0)
                        .is_some_and(|m| m.extension.model && m.base.fog_enabled)
            })
            .count();
        let texture = |base: &StandardMaterial| {
            base.base_color_texture
                .as_ref()
                .and_then(|h| self.assets.get_path(h.id()))
                .map(|p| p.to_string())
        };
        let uniform = self.air.uniform;
        let particles:Vec<_>=self.particles.iter().filter(|(_,m)|!m.extension.fixed).map(|(_,m)|serde_json::json!({"texture":texture(&m.base),"fog_enabled":m.base.fog_enabled,"haze":uniform.haze.to_array(),"layer":uniform.layer.to_array(),"alpha_threshold":m.extension.settings.x})).collect();
        let shafts:Vec<_>=self.fog.iter().filter(|(_,m)|texture(&m.base).is_some_and(|p|p.contains("RainParticle")||p.contains("SnowParticle"))).map(|(_,m)|serde_json::json!({"texture":texture(&m.base),"fog_enabled":m.base.fog_enabled,"haze":uniform.haze.to_array(),"layer":uniform.layer.to_array()})).collect();
        let model_layer = uniform.layer.with_w(1.).to_array();
        let clothes: Vec<_> = self
            .clothes
            .iter()
            .filter(|(_, m)| !m.extension.fixed)
            .map(|(_, m)| serde_json::json!({"fog_enabled":m.base.fog_enabled,"layer":model_layer}))
            .collect();
        let first_person_count = self.hands.iter().count() + self.helds.iter().count();
        let first_person_fog_disabled = self
            .hands
            .iter()
            .all(|h| self.standard.get(&h.0).is_some_and(|m| !m.fog_enabled))
            && self
                .helds
                .iter()
                .all(|h| self.fog.get(&h.0).is_some_and(|m| !m.base.fog_enabled));
        serde_json::json!({"server_creatures":server_creatures,"wrapped_model_meshes":self.sources.iter().count(),"valid_source_links_and_fragment_alpha_fog":linked,"animated_legs":self.legs.iter().count(),"first_person_materials":first_person_count,"first_person_fog_disabled":first_person_fog_disabled,"particle_materials":particles,"shaft_materials":shafts,"clothing_materials":clothes})
    }
}
