//! Original sky dome, stars, cloud grid, celestial quads and view fog on Bevy.
use sc_client::Session;
use crate::sky_material::{self, SkyMaterial, SkyOverrideMaterial, SkyUniform};
use crate::Vertex;
use crate::sky_parity::{self, Frame};
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
#[derive(Component)]
pub struct SkyLayer(pub u8);
/// Explicit render-only fixture override for native QA; ordinary play leaves None.
#[derive(Resource, Default)]
pub struct Override(pub Option<Frame>);

pub struct ShadowRule {
    pub option: &'static str,
    pub enabled_value: &'static str,
    pub when: (&'static str, &'static str),
}

#[derive(Resource, Default)]
pub struct ShadowRules(Vec<ShadowRule>);

impl ShadowRules {
    pub fn register(&mut self, rule: ShadowRule) {
        self.0.push(rule);
    }

    pub fn active(&self, graphics: &sc_client::options::GraphicsOptions) -> bool {
        self.0.iter().any(|r| {
            graphics.is_selected(r.when.0, r.when.1)
                && graphics.is_selected(r.option, r.enabled_value)
        })
    }
}
#[derive(Clone, Copy)]
struct Cache {
    backdrop: f32,
    flash: f32,
    time: f32,
    rain: f32,
    temperature: i32,
    density: f32,
}
impl Cache {
    fn refresh(self, current: Self) -> bool {
        (current.time - self.time).abs() > 0.0005
            || (current.rain - self.rain).abs() > 0.02
            || ((current.rain == 0. || current.rain == 1.) && current.rain != self.rain)
            || current.flash != self.flash
            || current.temperature != self.temperature
            || (current.density - self.density).abs() > 0.002
    }
}
#[derive(Resource)]
pub struct Presentation {
    pub frame: Option<Frame>,
    pub updates: usize,
    pub meshes: Vec<Handle<Mesh>>,
    pub materials: Vec<Handle<SkyMaterial>>,
    override_materials: [Option<Handle<SkyOverrideMaterial>>; 6],
    moons: [Handle<Image>; 8],
    cache: Option<Cache>,
}
impl Presentation {
    pub fn report(&self) -> serde_json::Value {
        serde_json::json!({"stars":self.frame.as_ref().and_then(|f|f.stars.as_ref()),"game_time":self.frame.as_ref().map(|f|f.game_time),"moon":self.frame.as_ref().map(|f|f.moon),"sky_light":self.frame.as_ref().map(|f|f.sky_light),"dome_updates":self.updates,"dome_vertices":self.frame.as_ref().map_or(0,|f|f.vertices.len()),"sky_fog":self.frame.as_ref().map(|f|f.sky_fog),"fog_color":self.frame.as_ref().map(|f|f.fog_color),"input":self.frame.as_ref().map(|f|f.input),"batches":self.frame.as_ref().map(|f|f.batches.iter().map(|b|serde_json::json!({"texture":b.texture,"vertices":b.vertices.len(),"indices":b.indices.len(),"layer":b.layer,"depth_write":b.depth_write,"source_blend":b.source_blend,"destination_blend":b.destination_blend})).collect::<Vec<_>>())})
    }
}
pub fn mesh(vertices: &[Vertex], indices: &[u32]) -> Mesh {
    let fallback = [Vertex {
        p: [0.; 3],
        uv: [0.; 2],
        color: [0; 4],
    }; 4];
    let vertices = if vertices.is_empty() {
        &fallback[..]
    } else {
        vertices
    };
    let indices = if indices.is_empty() {
        &[0, 1, 2, 2, 3, 0][..]
    } else {
        indices
    };
    let colors: Vec<_> = vertices
        .iter()
        .map(|v| {
            let c = Color::srgba_u8(v.color[0], v.color[1], v.color[2], v.color[3]).to_linear();
            [c.red, c.green, c.blue, c.alpha]
        })
        .collect();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vertices.iter().map(|v| v.p).collect::<Vec<_>>(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; vertices.len()])
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vertices.iter().map(|v| v.uv).collect::<Vec<_>>(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices.to_vec()))
}
fn texture(assets: &AssetServer, name: &str, wrap: bool) -> Handle<Image> {
    assets
        .load_builder()
        .with_settings(move |s: &mut ImageLoaderSettings| {
            s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: if wrap {
                    ImageAddressMode::Repeat
                } else {
                    ImageAddressMode::ClampToEdge
                },
                address_mode_v: if wrap {
                    ImageAddressMode::Repeat
                } else {
                    ImageAddressMode::ClampToEdge
                },
                ..ImageSamplerDescriptor::linear()
            });
        })
        .load(format!("imported/Textures/{name}.png"))
}
fn spawn_layers(commands: &mut Commands, display: &Presentation) {
    for (i, (m, mat)) in display.meshes.iter().zip(&display.materials).enumerate() {
        commands.spawn((
            sc_client::bridge::WorldScoped,
            Mesh3d(m.clone()),
            MeshMaterial3d(mat.clone()),
            SkyLayer(i as u8),
            Visibility::Hidden,
            Transform::default(),
        ));
    }
}
pub fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SkyMaterial>>,
    existing: Option<ResMut<Presentation>>,
) {
    if let Some(mut display) = existing {
        display.frame = None;
        display.cache = None;
        spawn_layers(&mut commands, &display);
        return;
    }
    let moons = std::array::from_fn(|i| texture(&assets, &format!("Moon{}", i + 1), false));
    let mut display = Presentation {
        frame: None,
        updates: 0,
        meshes: Vec::new(),
        materials: Vec::new(),
        override_materials: Default::default(),
        moons,
        cache: None,
    };
    for (i, (image, mode)) in [
        (None, AlphaMode::Opaque),
        (
            Some(texture(&assets, "Clouds", true)),
            AlphaMode::Premultiplied,
        ),
        (Some(texture(&assets, "SkyGlow", false)), AlphaMode::Add),
        (
            Some(texture(&assets, "Sun", false)),
            AlphaMode::Premultiplied,
        ),
        (Some(display.moons[0].clone()), AlphaMode::Premultiplied),
        (Some(texture(&assets, "Star", false)), AlphaMode::Add),
    ]
    .into_iter()
    .enumerate()
    {
        let mut material = sky_material::material(image, mode);
        material.base.depth_bias = [0., -16000., -30000., -20000., -20000., -40000.][i];
        let mat = materials.add(material);
        let m = meshes.add(if i == 5 {
            let (v, indices) = crate::stars::geometry();
            mesh(&v, &indices)
        } else {
            mesh(&[], &[])
        });
        display.meshes.push(m);
        display.materials.push(mat);
    }
    spawn_layers(&mut commands, &display);
    commands.insert_resource(display);
}
type SkyLayerQuery = (
    Entity,
    &'static SkyLayer,
    &'static mut Transform,
    &'static mut Visibility,
    &'static mut Mesh3d,
    Has<MeshMaterial3d<SkyOverrideMaterial>>,
);
type SunLightQuery = (
    &'static mut DirectionalLight,
    &'static mut Transform,
    &'static mut bevy::light::Cascades,
    &'static mut bevy::camera::primitives::CascadesFrusta,
);
type SunLightFilter = (With<sc_client::Sun>, Without<SkyLayer>);

fn set_sun_shadows(
    light: &mut Mut<DirectionalLight>,
    cascades: &mut Mut<bevy::light::Cascades>,
    frusta: &mut Mut<bevy::camera::primitives::CascadesFrusta>,
    enabled: bool,
) {
    if light.shadow_maps_enabled == enabled {
        return;
    }
    light.shadow_maps_enabled = enabled;
    if !enabled {
        cascades.cascades.clear();
        frusta.frusta.clear();
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "sky frame inputs, overrides and layer assets"
)]
pub fn update(
    mut commands: Commands,
    game: Res<Session>,
    options: Res<sc_client::options::Options>,
    (overrides, shadow_rules): (Res<sky_material::SkyOverrides>, Option<Res<ShadowRules>>),
    air: Res<crate::air_fog_view::Presentation>,
    qa: Res<Override>,
    mut display: ResMut<Presentation>,
    mut layers: Query<SkyLayerQuery>,
    mut suns: Query<SunLightQuery, SunLightFilter>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SkyMaterial>>,
    mut override_assets: ResMut<Assets<SkyOverrideMaterial>>,
) {
    if !game.started && qa.0.is_none() {
        for (mut light, _, mut cascades, mut frusta) in &mut suns {
            set_sun_shadows(&mut light, &mut cascades, &mut frusta, false);
        }
        if display.frame.take().is_some() {
            for (_, _, _, mut visibility, _, _) in &mut layers {
                visibility.set_if_neq(Visibility::Hidden);
            }
        }
        return;
    }
    if !air.height_enabled && qa.0.is_none() {
        for (mut light, _, mut cascades, mut frusta) in &mut suns {
            set_sun_shadows(&mut light, &mut cascades, &mut frusta, false);
        }
        for (_, _, _, mut visibility, _, _) in &mut layers {
            visibility.set_if_neq(Visibility::Hidden);
        }
        return;
    }
    let backdrop = crate::render::horizon::backdrop(air.horizon.distance());
    let cached = qa.0.is_none()
        && !qa.is_changed()
        && display.cache.is_some_and(|old| old.backdrop == backdrop)
        && layers.iter().any(|(_, _, _, v, _, _)| *v != Visibility::Hidden)
        && display.frame.as_ref().is_some_and(|previous| {
            Some(previous.input) == air.input
                && previous.game_time == game.game_time
                && previous.moon == game.environment.moon
        });
    if !cached {
        let frame = if let Some(frame) = &qa.0 {
            frame.clone()
        } else if let Some(input) = air.input {
            sky_parity::frame(input, game.game_time, game.environment.moon)
        } else {
            return;
        };
        update_frame(
            frame,
            backdrop,
            qa.0.is_some(),
            &mut display,
            &mut layers,
            &mut meshes,
            &mut materials,
        );
        if display.frame.is_none() {
            return;
        }
    }

    // Horizon fading and shader selection also apply to cached frames.
    if let Some(fog) = &air.fog
        && let Some(mut dome) = materials.get_mut(&display.materials[0])
        && dome.extension.parameters.y != fog.extension
    {
        dome.extension.parameters.y = fog.extension;
    }
    let Some(dome) = materials.get(&display.materials[0]) else {
        return;
    };
    let rain = display.frame.as_ref().map_or(0., |f| f.input.rain);
    let eye = display
        .frame
        .as_ref()
        .map_or(Vec3::ZERO, |f| Vec3::from_array(f.input.eye));
    let sun_dir = dome.extension.sun_dir.truncate();
    if sun_dir != Vec3::ZERO {
        let rotation = Transform::from_translation(sun_dir)
            .looking_at(Vec3::ZERO, Vec3::Y)
            .rotation;
        let illuminance = 3900. * sun_dir.y.max(0.) * (1. - rain);
        let shadows_enabled = shadow_rules.is_some_and(|r| r.active(&options.graphics))
            && sun_dir.y > 0.03
            && rain < 0.92;
        for (mut light, mut transform, mut cascades, mut frusta) in &mut suns {
            if light.illuminance != illuminance {
                light.illuminance = illuminance;
            }
            set_sun_shadows(&mut light, &mut cascades, &mut frusta, shadows_enabled);
            if transform.rotation != rotation {
                transform.rotation = rotation;
            }
        }
    }
    for (entity, layer, mut transform, _, mut layer_mesh, has_override) in &mut layers {
        let i = layer.0 as usize;
        if let Some(entry) = overrides.selected(layer.0, &options.graphics) {
            if layer.0 == 1 {
                if layer_mesh.0 != display.meshes[0] {
                    layer_mesh.0 = display.meshes[0].clone();
                }
                transform.set_if_neq(
                    Transform::from_translation(eye).with_scale(Vec3::splat(backdrop / 1800.)),
                );
            }
            let Some(material) = materials.get(&display.materials[i]) else {
                continue;
            };
            let data = SkyUniform {
                fog_color: dome.extension.fog_color,
                parameters: dome.extension.parameters,
                sun_dir: sun_dir.extend(1. - rain),
            };
            let handle = display.override_materials[i].get_or_insert_with(|| {
                override_assets.add(SkyOverrideMaterial {
                    texture: material.base.base_color_texture.clone(),
                    data,
                    alpha: material.base.alpha_mode,
                    depth_bias: material.base.depth_bias,
                    key: sky_material::SkyKey {
                        fragment: entry.fragment.clone(),
                    },
                })
            });
            if let Some(mut mat) = override_assets.get_mut(handle.id())
                && (mat.key.fragment != entry.fragment
                    || mat.data.fog_color != data.fog_color
                    || mat.data.parameters != data.parameters
                    || mat.data.sun_dir != data.sun_dir)
            {
                mat.key.fragment = entry.fragment.clone();
                mat.data = data;
            }
            if !has_override {
                commands
                    .entity(entity)
                    .remove::<MeshMaterial3d<SkyMaterial>>()
                    .insert(MeshMaterial3d(handle.clone()));
            }
        } else {
            if layer.0 == 1 {
                if layer_mesh.0 != display.meshes[1] {
                    layer_mesh.0 = display.meshes[1].clone();
                }
                transform.set_if_neq(Transform::IDENTITY);
            }
            if has_override {
                commands
                    .entity(entity)
                    .remove::<MeshMaterial3d<SkyOverrideMaterial>>()
                    .insert(MeshMaterial3d(display.materials[i].clone()));
            }
        }
    }
}

fn update_frame(
    mut frame: Frame,
    backdrop: f32,
    force_refresh: bool,
    display: &mut Presentation,
    layers: &mut Query<SkyLayerQuery>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<SkyMaterial>,
) {
    let eye = Vec3::from_array(frame.input.eye);
    let sun_dir = Vec3::from_array(sky_parity::sun_direction(&frame.input));
    let density = crate::air_fog::parameters(&frame.input).fog_density;
    let key = Cache {
        backdrop,
        flash: frame.input.flash,
        time: frame.input.time,
        rain: frame.input.rain,
        temperature: frame.input.temperature,
        density,
    };
    let refresh = force_refresh || display.cache.is_none_or(|old| old.refresh(key));
    let Some(moon_texture) = display.moons.get(frame.moon as usize).cloned() else {
        return;
    };
    if refresh {
        let Some(mut dome_mesh) = meshes.get_mut(&display.meshes[0]) else {
            return;
        };
        *dome_mesh = mesh(&frame.vertices, &sky_parity::dome_indices());
    } else if let Some(previous) = &display.frame {
        frame.vertices.clone_from(&previous.vertices);
    }
    let c = Color::srgb_u8(frame.fog_color[0], frame.fog_color[1], frame.fog_color[2]).to_linear();
    {
        let Some(mut dome) = materials.get_mut(&display.materials[0]) else {
            return;
        };
        if dome.extension.sun_dir.truncate() != sun_dir {
            dome.extension.sun_dir = sun_dir.extend(0.);
        }
        let color = Vec4::new(c.red, c.green, c.blue, 1.);
        if dome.extension.fog_color != color || dome.extension.parameters.x != frame.sky_fog {
            dome.extension.fog_color = color;
            dome.extension.parameters.x = frame.sky_fog;
        }
    }
    for (i, name) in ["Clouds", "SkyGlow", "Sun", "Moon"].into_iter().enumerate() {
        let matches = |b: &&sky_parity::Batch| {
            if name == "Moon" {
                b.texture.starts_with("Moon")
            } else {
                b.texture == name
            }
        };
        let batch = frame.batches.iter().find(matches);
        if display
            .frame
            .as_ref()
            .is_some_and(|previous| previous.batches.iter().find(matches) == batch)
        {
            continue;
        }
        let Some(mut layer_mesh) = meshes.get_mut(&display.meshes[i + 1]) else {
            return;
        };
        *layer_mesh = batch.map_or_else(|| mesh(&[], &[]), |b| mesh(&b.vertices, &b.indices));
    }
    {
        let Some(mut moon) = materials.get_mut(&display.materials[4]) else {
            return;
        };
        if moon.base.base_color_texture.as_ref() != Some(&moon_texture) {
            moon.base.base_color_texture = Some(moon_texture);
        }
    }
    let Some(mut stars) = materials.get_mut(&display.materials[5]) else {
        return;
    };
    let star_color = Color::linear_rgba(
        1.,
        1.,
        1.,
        frame.stars.as_ref().map_or(0., |s| s.brightness),
    );
    if stars.base.base_color != star_color {
        stars.base.base_color = star_color;
    }
    if refresh {
        display.cache = Some(key);
        display.updates += 1;
    } else if let Some(cache) = &mut display.cache {
        cache.backdrop = backdrop;
    }
    // Keep sky geometry behind distant terrain while preserving angular size.
    for (_, layer, mut transform, mut visibility, _, _) in layers {
        if layer.0 == 1 {
            visibility.set_if_neq(if frame.sky_fog >= 1. {
                Visibility::Hidden
            } else {
                Visibility::Visible
            });
        } else if layer.0 == 5 {
            if let Some(s) = &frame.stars {
                *transform = Transform::from_matrix(Mat4::from_cols_array_2d(&s.world));
                transform.scale *= backdrop / 900.;
                visibility.set_if_neq(if s.visible {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                });
            } else {
                visibility.set_if_neq(Visibility::Hidden);
            }
            continue;
        } else {
            visibility.set_if_neq(Visibility::Visible);
        }
        if layer.0 == 0 {
            transform.translation = eye;
            transform.scale = Vec3::splat(backdrop / 1800.);
        } else if layer.0 != 1 {
            let scale = backdrop / 900.;
            transform.translation = eye * (1. - scale);
            transform.scale = Vec3::splat(scale);
        }
    }
    display.frame = Some(frame);
}
