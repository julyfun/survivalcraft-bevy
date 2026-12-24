//! Half-resolution volumetric light-shaft pass with 4-tap depth-bilateral composite.
use bevy::{
    core_pipeline::{Core3d, Core3dSystems, FullscreenShader},
    prelude::*,
    render::{
        GpuResourceAppExt, Render, RenderApp, RenderStartup, RenderSystems,
        camera::ExtractedCamera,
        extract_component::{
            ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
            UniformComponentPlugin,
        },
        render_resource::{
            BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BlendState,
            CachedRenderPipelineId, ColorTargetState, ColorWrites, Extent3d, FragmentState, LoadOp,
            Operations, PipelineCache, RenderPassColorAttachment, RenderPassDescriptor,
            RenderPipelineDescriptor, ShaderStages, ShaderType, SpecializedRenderPipeline,
            SpecializedRenderPipelines, StoreOp, TextureDescriptor, TextureDimension,
            TextureFormat, TextureSampleType, TextureUsages,
            binding_types::{
                texture_2d, texture_depth_2d, texture_depth_2d_multisampled, uniform_buffer,
            },
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        texture::{CachedTexture, TextureCache},
        view::{
            ExtractedView, Msaa, ViewDepthStencilTexture, ViewTarget, ViewUniform,
            ViewUniformOffset, ViewUniforms,
        },
    },
};
use sc_client::{
    Player, Session, Sun,
    options::{GraphicsOptions, Options},
};
use sc_world::terrain::Terrain;

pub struct VolumetricRule {
    pub option: &'static str,
    pub enabled_value: &'static str,
    pub when: (&'static str, &'static str),
    pub shader: Handle<Shader>,
}

#[derive(Resource, Default)]
pub struct VolumetricEffects {
    rules: Vec<VolumetricRule>,
}

impl VolumetricEffects {
    pub fn register(&mut self, rule: VolumetricRule) {
        self.rules.push(rule);
    }

    pub fn selected(&self, graphics: &GraphicsOptions) -> Option<Handle<Shader>> {
        self.rules
            .iter()
            .rev()
            .find(|rule| {
                graphics.selected(rule.when.0).id == rule.when.1
                    && graphics.selected(rule.option).id == rule.enabled_value
            })
            .map(|rule| rule.shader.clone())
    }
}

#[derive(Clone, Component, ExtractComponent, PartialEq, Eq)]
#[extract_app(RenderApp)]
pub struct VolumetricShader(pub Handle<Shader>);

#[derive(Clone, Copy, Component, Debug, Default, PartialEq, ShaderType, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct VolumetricUniform {
    /// `xyz = direction_to_sun`, `w = sun_power`.
    pub sun: Vec4,
    /// `rgb = linear shared fog color`, `w = horizon extension`.
    pub fog: Vec4,
    /// `x = sea_level`, `y = wrapped elapsed seconds`.
    pub params: Vec4,
}

pub struct VolumetricPlugin;

impl Plugin for VolumetricPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VolumetricEffects>().add_plugins((
            ExtractComponentPlugin::<VolumetricShader>::default(),
            ExtractComponentPlugin::<VolumetricUniform>::default(),
            UniformComponentPlugin::<VolumetricUniform>::default(),
        ));
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_gpu_resource::<SpecializedRenderPipelines<VolumetricPipeline>>()
            .add_systems(RenderStartup, init_pipeline)
            .add_systems(
                Render,
                prepare_views.in_set(RenderSystems::PrepareResources),
            )
            .add_systems(
                Core3d,
                render_volumetric
                    .after(Core3dSystems::MainPass)
                    .before(Core3dSystems::PostProcess),
            );
    }
}

type WorldCameraQuery = (
    Entity,
    &'static mut Camera3d,
    Option<&'static mut VolumetricUniform>,
    Option<&'static mut VolumetricShader>,
);
type WorldCameraFilter = (
    With<Player>,
    Without<crate::first_person::FirstPersonCamera>,
    Without<crate::reflection::ReflectionCamera>,
);

#[expect(
    clippy::too_many_arguments,
    reason = "syncs volumetric uniform, shader handle, and depth texture usages"
)]
pub fn sync(
    mut commands: Commands,
    game: Res<Session>,
    world: Res<Terrain>,
    options: Res<Options>,
    time: Res<Time>,
    air: Res<crate::air_fog_view::Presentation>,
    effects: Res<VolumetricEffects>,
    suns: Query<(&DirectionalLight, &Transform), With<Sun>>,
    mut cameras: Query<WorldCameraQuery, WorldCameraFilter>,
) {
    let selected = effects.selected(&options.graphics);
    let wanted_usages = if selected.is_some() {
        TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING
    } else {
        TextureUsages::RENDER_ATTACHMENT
    };
    let (sun_dir, sun_power) = suns.iter().next().map_or((Vec3::Y, 0.), |(light, tf)| {
        let dir = tf.back().as_vec3();
        let power = if light.illuminance > 0. {
            (light.illuminance / (3900. * dir.y.max(1e-3))).clamp(0., 1.)
        } else {
            0.
        };
        (dir, power)
    });
    let extension = (air.uniform.haze.w - 1.).max(0.);
    let sea_level = world.continent().ocean_level() as f32 + sc_world::fluids::FULL_SURFACE_HEIGHT;
    let active = selected.filter(|_| {
        game.started && air.height_enabled && extension > 0. && sun_power > 0.001
    });

    for (entity, mut camera_3d, uniform_opt, shader_opt) in &mut cameras {
        if TextureUsages::from(camera_3d.depth_texture_usages) != wanted_usages {
            camera_3d.depth_texture_usages = wanted_usages.into();
        }
        if let Some(shader) = &active {
            let next = VolumetricUniform {
                sun: sun_dir.extend(sun_power),
                fog: air.uniform.color.truncate().extend(extension),
                params: Vec4::new(sea_level, time.elapsed_secs_wrapped(), 0., 0.),
            };
            if let Some(mut existing) = uniform_opt {
                if *existing != next {
                    *existing = next;
                }
            } else {
                commands.entity(entity).insert(next);
            }
            if let Some(mut existing_shader) = shader_opt {
                if existing_shader.0 != *shader {
                    existing_shader.0 = shader.clone();
                }
            } else {
                commands.entity(entity).insert(VolumetricShader(shader.clone()));
            }
        } else if uniform_opt.is_some() || shader_opt.is_some() {
            commands
                .entity(entity)
                .remove::<(VolumetricUniform, VolumetricShader)>();
        }
    }
}

#[derive(Resource)]
struct VolumetricPipeline {
    fullscreen: FullscreenShader,
    raymarch_layouts: [BindGroupLayoutDescriptor; 2],
    composite_layouts: [BindGroupLayoutDescriptor; 2],
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct VolumetricKey {
    target_format: TextureFormat,
    multisampled: bool,
    composite: bool,
    shader: Handle<Shader>,
}

impl SpecializedRenderPipeline for VolumetricPipeline {
    type Key = VolumetricKey;

    fn specialize(&self, key: Self::Key) -> RenderPipelineDescriptor {
        let idx = usize::from(key.multisampled);
        let layout = if key.composite {
            self.composite_layouts[idx].clone()
        } else {
            self.raymarch_layouts[idx].clone()
        };
        let mut shader_defs = Vec::new();
        if key.multisampled {
            shader_defs.push("MULTISAMPLED".into());
        }
        if key.composite {
            shader_defs.push("COMPOSITE".into());
        }
        RenderPipelineDescriptor {
            label: Some(
                if key.composite {
                    "volumetric_composite_pipeline"
                } else {
                    "volumetric_raymarch_pipeline"
                }
                .into(),
            ),
            layout: vec![layout],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: key.shader,
                shader_defs,
                entry_point: Some(if key.composite { "composite" } else { "raymarch" }.into()),
                targets: vec![Some(ColorTargetState {
                    format: if key.composite {
                        key.target_format
                    } else {
                        TextureFormat::Rgba16Float
                    },
                    blend: key.composite.then_some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            ..default()
        }
    }
}

fn init_pipeline(mut commands: Commands, fullscreen: Res<FullscreenShader>) {
    let make_raymarch = |multisampled: bool| {
        BindGroupLayoutDescriptor::new(
            if multisampled {
                "volumetric_raymarch_msaa_layout"
            } else {
                "volumetric_raymarch_layout"
            },
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (
                    uniform_buffer::<ViewUniform>(true),
                    if multisampled {
                        texture_depth_2d_multisampled()
                    } else {
                        texture_depth_2d()
                    },
                    uniform_buffer::<VolumetricUniform>(true),
                ),
            ),
        )
    };
    let make_composite = |multisampled: bool| {
        BindGroupLayoutDescriptor::new(
            if multisampled {
                "volumetric_composite_msaa_layout"
            } else {
                "volumetric_composite_layout"
            },
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (
                    uniform_buffer::<ViewUniform>(true),
                    if multisampled {
                        texture_depth_2d_multisampled()
                    } else {
                        texture_depth_2d()
                    },
                    texture_2d(TextureSampleType::Float { filterable: false }),
                ),
            ),
        )
    };
    commands.insert_resource(VolumetricPipeline {
        fullscreen: fullscreen.clone(),
        raymarch_layouts: [make_raymarch(false), make_raymarch(true)],
        composite_layouts: [make_composite(false), make_composite(true)],
    });
}

#[derive(Component)]
struct ViewVolumetric {
    half_target: CachedTexture,
    raymarch_id: CachedRenderPipelineId,
    composite_id: CachedRenderPipelineId,
}

type PrepareViewItem = (
    Entity,
    &'static ExtractedCamera,
    &'static ExtractedView,
    &'static Msaa,
    Option<&'static VolumetricShader>,
    Has<ViewVolumetric>,
);

fn prepare_views(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    mut texture_cache: ResMut<TextureCache>,
    pipeline_cache: Res<PipelineCache>,
    pipeline: Res<VolumetricPipeline>,
    mut pipelines: ResMut<SpecializedRenderPipelines<VolumetricPipeline>>,
    views: Query<PrepareViewItem>,
) {
    for (entity, camera, view, msaa, shader_opt, has_state) in &views {
        let Some(shader) = shader_opt else {
            if has_state {
                commands.entity(entity).remove::<ViewVolumetric>();
            }
            continue;
        };
        let Some(full_size) = camera.physical_target_size else {
            continue;
        };
        let half_size = Extent3d {
            width: (full_size.x / 2).max(1),
            height: (full_size.y / 2).max(1),
            depth_or_array_layers: 1,
        };
        let half_target = texture_cache.get(
            &render_device,
            TextureDescriptor {
                label: Some("volumetric_half_hdr"),
                size: half_size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba16Float,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
        );
        let multisampled = !matches!(*msaa, Msaa::Off);
        let raymarch_id = pipelines.specialize(
            &pipeline_cache,
            &pipeline,
            VolumetricKey {
                target_format: TextureFormat::Rgba16Float,
                multisampled,
                composite: false,
                shader: shader.0.clone(),
            },
        );
        let composite_id = pipelines.specialize(
            &pipeline_cache,
            &pipeline,
            VolumetricKey {
                target_format: view.target_format,
                multisampled,
                composite: true,
                shader: shader.0.clone(),
            },
        );
        commands.entity(entity).insert(ViewVolumetric {
            half_target,
            raymarch_id,
            composite_id,
        });
    }
}

type RenderViewItem = (
    &'static ViewTarget,
    &'static ViewDepthStencilTexture,
    &'static ViewUniformOffset,
    &'static DynamicUniformIndex<VolumetricUniform>,
    &'static Msaa,
    &'static ViewVolumetric,
);

fn render_volumetric(
    view: ViewQuery<RenderViewItem>,
    view_uniforms: Res<ViewUniforms>,
    volumetric_uniforms: Res<ComponentUniforms<VolumetricUniform>>,
    pipeline: Res<VolumetricPipeline>,
    pipeline_cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (view_target, depth_tex, view_offset, vol_index, msaa, state) = view.into_inner();
    let (Some(raymarch_pipeline), Some(composite_pipeline)) = (
        pipeline_cache.get_render_pipeline(state.raymarch_id),
        pipeline_cache.get_render_pipeline(state.composite_id),
    ) else {
        return;
    };
    let (Some(view_binding), Some(vol_binding), Some(depth_view)) = (
        view_uniforms.uniforms.binding(),
        volumetric_uniforms.uniforms().binding(),
        depth_tex.attachment.depth_stencil_views().depth_only_view(),
    ) else {
        return;
    };
    let idx = usize::from(!matches!(*msaa, Msaa::Off));
    let raymarch_bg = ctx.render_device().create_bind_group(
        "volumetric_raymarch_bg",
        &pipeline_cache.get_bind_group_layout(&pipeline.raymarch_layouts[idx]),
        &BindGroupEntries::sequential((view_binding.clone(), depth_view, vol_binding)),
    );
    {
        let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
            label: Some("volumetric_raymarch_pass"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &state.half_target.default_view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(LinearRgba::NONE.into()),
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(raymarch_pipeline);
        pass.set_bind_group(0, &raymarch_bg, &[view_offset.offset, vol_index.index()]);
        pass.draw(0..3, 0..1);
    }

    let composite_bg = ctx.render_device().create_bind_group(
        "volumetric_composite_bg",
        &pipeline_cache.get_bind_group_layout(&pipeline.composite_layouts[idx]),
        &BindGroupEntries::sequential((
            view_binding,
            depth_view,
            &state.half_target.default_view,
        )),
    );
    {
        let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
            label: Some("volumetric_composite_pass"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: view_target.main_texture_view(),
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Load,
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(composite_pipeline);
        pass.set_bind_group(0, &composite_bg, &[view_offset.offset]);
        pass.draw(0..3, 0..1);
    }
}
