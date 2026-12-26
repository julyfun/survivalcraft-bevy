use bevy::{
    core_pipeline::tonemapping::Tonemapping,
    prelude::*,
    render::{
        render_resource::Face,
        view::{ColorGrading, ColorGradingGlobal},
    },
};
use sc_client::options::{Choice, GraphicsPage, Options, SHADERPACK, SHADERPACK_LABEL};
use sc_render::{
    camera_effects::{CameraEffect, CameraEffects},
    reflection::{PlanarReflection, ReflectionRule},
    render::layers::{
        FragmentOverride, Geometry, HorizonOverrides, SurfaceLayer, SurfaceLayers, TerrainOverrides,
    },
    sky_material::{SkyOverride, SkyOverrides},
    volumetric::{VolumetricEffects, VolumetricRule},
};

pub const COMPLEX: Choice = Choice {
    id: "complex",
    label: "ui-shaderpack-complex",
};
const VOLUMETRIC: &str = "complex.volumetric";
const REFLECTION: &str = "complex.reflection";
const SHADOWS: &str = "complex.shadows";
const ON: &str = "on";
const SWITCH: [Choice; 2] = [
    Choice {
        id: ON,
        label: "ui-sound-on",
    },
    Choice {
        id: "off",
        label: "ui-sound-off",
    },
];
pub const LOCALES: (&str, &str) = (
    include_str!("../locales/en-US.ftl"),
    include_str!("../locales/zh-CN.ftl"),
);

fn add_dependent_shader(
    shaders: &mut Assets<Shader>,
    source: &'static str,
    path: &'static str,
    library: &Handle<Shader>,
) -> Handle<Shader> {
    let mut shader = Shader::from_wesl(source, path);
    shader.file_dependencies.push(library.clone());
    shaders.add(shader)
}

fn color_grading() -> ColorGrading {
    ColorGrading {
        global: ColorGradingGlobal {
            exposure: 0.0,
            temperature: 0.0,
            post_saturation: 0.96,
            ..default()
        },
        ..default()
    }
}

pub fn client(app: &mut App) {
    let desktop_default = if cfg!(any(target_arch = "wasm32", target_os = "android")) {
        "off"
    } else {
        ON
    };
    {
        let mut options = app.world_mut().resource_mut::<Options>();
        let graphics = &mut options.graphics;
        graphics.register(SHADERPACK, SHADERPACK_LABEL, COMPLEX);
        graphics.register_page(GraphicsPage {
            id: "complex",
            label: "ui-complex-settings",
            when: (SHADERPACK, COMPLEX.id),
        });
        graphics.register_page_slot("complex", VOLUMETRIC, "ui-complex-volumetric", &SWITCH);
        graphics.set_default(VOLUMETRIC, desktop_default);
        graphics.register_page_slot("complex", REFLECTION, "ui-complex-reflection", &SWITCH);
        graphics.set_default(REFLECTION, desktop_default);
        graphics.register_page_slot("complex", SHADOWS, "ui-complex-shadows", &SWITCH);
        graphics.set_default(SHADOWS, desktop_default);
    }

    app.world_mut()
        .resource_mut::<CameraEffects>()
        .register(CameraEffect {
            option: SHADERPACK,
            enabled_value: COMPLEX.id,
            tonemapping: Tonemapping::AgX,
            color_grading: color_grading(),
            bloom_intensity: 0.06,
        });

    let when = (SHADERPACK, COMPLEX.id);
    app.world_mut()
        .resource_mut::<PlanarReflection>()
        .register(ReflectionRule {
            option: REFLECTION,
            enabled_value: ON,
            when,
        });
    app.world_mut()
        .resource_mut::<sc_render::sky::ShadowRules>()
        .register(sc_render::sky::ShadowRule {
            option: SHADOWS,
            enabled_value: ON,
            when,
        });

    let (terrain, water, dome, clouds, sun_hide, horizon, volumetric) = {
        let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
        let atmosphere = shaders.add(Shader::from_wesl(
            include_str!("atmosphere.wesl"),
            "shaders/complex_atmosphere.wesl",
        ));
        let sun_hide = shaders.add(Shader::from_wesl(
            "import bevy_pbr::render::forward_io::VertexOutput;\n@fragment fn fragment(_in: VertexOutput) -> @location(0) vec4<f32> { return vec4<f32>(0.0); }\n",
            "shaders/complex_sky_sun.wesl",
        ));
        (
            add_dependent_shader(
                &mut shaders,
                include_str!("terrain.wesl"),
                "shaders/complex_terrain.wesl",
                &atmosphere,
            ),
            add_dependent_shader(
                &mut shaders,
                include_str!("water.wesl"),
                "shaders/complex_water.wesl",
                &atmosphere,
            ),
            add_dependent_shader(
                &mut shaders,
                include_str!("sky_dome.wesl"),
                "shaders/complex_sky_dome.wesl",
                &atmosphere,
            ),
            add_dependent_shader(
                &mut shaders,
                include_str!("sky_clouds.wesl"),
                "shaders/complex_sky_clouds.wesl",
                &atmosphere,
            ),
            sun_hide,
            add_dependent_shader(
                &mut shaders,
                include_str!("horizon.wesl"),
                "shaders/complex_horizon.wesl",
                &atmosphere,
            ),
            add_dependent_shader(
                &mut shaders,
                include_str!("volumetric.wesl"),
                "shaders/complex_volumetric.wesl",
                &atmosphere,
            ),
        )
    };

    app.world_mut()
        .resource_mut::<VolumetricEffects>()
        .register(VolumetricRule {
            option: VOLUMETRIC,
            enabled_value: ON,
            when,
            shader: volumetric,
        });

    app.world_mut()
        .resource_mut::<TerrainOverrides>()
        .0
        .register(FragmentOverride {
            option: SHADERPACK,
            enabled_value: COMPLEX.id,
            fragment: terrain,
        });

    app.world_mut()
        .resource_mut::<HorizonOverrides>()
        .0
        .register(FragmentOverride {
            option: SHADERPACK,
            enabled_value: COMPLEX.id,
            fragment: horizon,
        });

    let mut sky = app.world_mut().resource_mut::<SkyOverrides>();
    sky.register(SkyOverride {
        option: SHADERPACK,
        enabled_value: COMPLEX.id,
        layer: 0,
        fragment: dome,
    });
    sky.register(SkyOverride {
        option: SHADERPACK,
        enabled_value: COMPLEX.id,
        layer: 1,
        fragment: clouds,
    });
    sky.register(SkyOverride {
        option: SHADERPACK,
        enabled_value: COMPLEX.id,
        layer: 3,
        fragment: sun_hide,
    });

    let mut surface_layers = app.world_mut().resource_mut::<SurfaceLayers>();
    surface_layers.register_natural_tint(SHADERPACK, COMPLEX.id);
    surface_layers.register(SurfaceLayer {
        option: SHADERPACK,
        enabled_value: COMPLEX.id,
        geometry: Geometry::Fluid,
        matches: sc_world::fluids::is_water,
        fragment: water,
        alpha: AlphaMode::Blend,
        cull: Some(Face::Back),
    });
}
