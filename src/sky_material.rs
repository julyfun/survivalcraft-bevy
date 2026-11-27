//! Original sky depth-read/no-write materials on Bevy's unlit forward path.
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};
pub type SkyMaterial = ExtendedMaterial<StandardMaterial, SkyExtension>;
#[derive(Asset, AsBindGroup, Reflect, Clone, Debug, Default)]
pub struct SkyExtension {
    #[uniform(100)]
    pub fog_color: Vec4,
    #[uniform(100)]
    pub parameters: Vec4,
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
        _: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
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
