//! Original sky depth-read/no-write materials on Bevy's unlit forward path.
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};
use sc_client::options::GraphicsOptions;

#[derive(Clone, Debug, Reflect, PartialEq, Eq, Hash, Default)]
pub struct SkyKey {
    pub fragment: Option<Handle<Shader>>,
}

pub struct SkyOverride {
    pub option: &'static str,
    pub enabled_value: &'static str,
    pub requires: &'static [(&'static str, &'static str)],
    pub layer: u8,
    pub fragment: Handle<Shader>,
    pub strength: f32,
}

#[derive(Resource, Default)]
pub struct SkyOverrides {
    registered: Vec<SkyOverride>,
}
impl SkyOverrides {
    pub fn register(&mut self, entry: SkyOverride) {
        self.registered.push(entry);
    }
    pub fn selected(&self, layer: u8, graphics: &GraphicsOptions) -> Option<&SkyOverride> {
        self.registered.iter().rev().find(|entry| {
            entry.layer == layer
                && entry.requires.iter().all(|(slot, value)| graphics.selected(slot).id == *value)
                && graphics.selected(entry.option).id == entry.enabled_value
        })
    }
}

pub type SkyMaterial = ExtendedMaterial<StandardMaterial, SkyExtension>;
#[derive(Asset, AsBindGroup, Reflect, Clone, Debug, Default)]
#[bind_group_data(SkyKey)]
pub struct SkyExtension {
    #[uniform(100)]
    pub fog_color: Vec4,
    #[uniform(100)]
    pub parameters: Vec4,
    #[uniform(100)]
    pub sun_dir: Vec4,
    pub key: SkyKey,
}
impl From<&SkyExtension> for SkyKey {
    fn from(extension: &SkyExtension) -> Self { extension.key.clone() }
}
impl MaterialExtension for SkyExtension {
    fn fragment_shader() -> ShaderRef {
        "shaders/sky.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &bevy::mesh::MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(shader) = key.bind_group_data.fragment
            && let Some(fragment) = &mut descriptor.fragment
        {
            fragment.shader = shader;
        }
        if let Some(depth) = descriptor.depth_stencil.as_mut() {
            depth.depth_write_enabled = Some(false);
            // StandardMaterial's bias is used only to retain original sky batch
            // layers in Bevy's transparent sort. Keep actual depth comparisons.
            depth.bias = Default::default();
        }
        Ok(())
    }
}
pub fn material(texture: Option<Handle<Image>>, mode: AlphaMode) -> SkyMaterial {
    SkyMaterial {
        base: StandardMaterial {
            base_color_texture: texture,
            unlit: true,
            fog_enabled: false,
            cull_mode: None,
            alpha_mode: mode,
            ..default()
        },
        extension: default(),
    }
}
