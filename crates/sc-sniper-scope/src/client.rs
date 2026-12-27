//! Procedural 3D Sniper Scope geometry, GPU-projected icons, and CS2-style reticle overlay.
use crate::{MUSKET_ID, SCOPE_ID};
use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    window::PrimaryWindow,
};
use sc_client::{Session, client::Client};
use sc_render::draw_models::{self, Geometry, Mode, PluginModelSpec, PluginModels, Vertex};
use std::f32::consts::PI;

const BLOCKS_TEX: &str = "Textures/Blocks.png";
// Center of tile 113 (OneLed) pure-white (255, 255, 255, 255) patch shared by vanilla and patrix packs.
const WHITE_UV: [f32; 2] = [0.114258, 0.44043];
const SCOPE_LENGTH: f32 = 0.90;
const MOUNT_CENTER: Vec3 = Vec3::new(0.0, 0.3575, -0.22);
const SCOPED_FLAG: u32 = 1 << 27;

fn rgb(hex: u32) -> [u8; 4] {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255]
}

#[derive(Default)]
struct ScopeBuilder {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
}

impl ScopeBuilder {
    fn tri(&mut self, a: Vec3, mut b: Vec3, mut c: Vec3, color: [u8; 4], normal_hint: Vec3) {
        let mut n = (b - a).cross(c - a);
        if n.length_squared() < 1e-12 {
            return;
        }
        // draw_models::Geometry stores original clockwise winding for front faces.
        if n.dot(normal_hint) > 0.0 {
            std::mem::swap(&mut b, &mut c);
            n = -n;
        }
        let _ = n;
        let base = self.vertices.len() as u32;
        for p in [a, b, c] {
            self.vertices.push(Vertex {
                position: p.to_array(),
                uv: WHITE_UV,
                color,
            });
        }
        self.indices.extend([base, base + 1, base + 2]);
    }

    fn quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, color: [u8; 4], hint: Vec3) {
        self.tri(a, b, c, color, hint);
        self.tri(a, c, d, color, hint);
    }

    fn oct_ring(z: f32, r: f32) -> [Vec3; 8] {
        std::array::from_fn(|i| {
            let ang = (22.5 + i as f32 * 45.0).to_radians();
            Vec3::new(ang.cos() * r, ang.sin() * r, z)
        })
    }

    fn oct_color(i: usize, top: [u8; 4], mid: [u8; 4], dark: [u8; 4]) -> [u8; 4] {
        match i {
            1 | 2 => top,
            5 | 6 => dark,
            _ => mid,
        }
    }

    fn tube(
        &mut self,
        z0: f32,
        z1: f32,
        r0: f32,
        r1: f32,
        palette: ([u8; 4], [u8; 4], [u8; 4]),
    ) {
        let ring0 = Self::oct_ring(z0, r0);
        let ring1 = Self::oct_ring(z1, r1);
        let slope = if r1 != r0 {
            ((r0 - r1) / (z1 - z0).abs().max(1e-6)) * if z1 > z0 { 1.0 } else { -1.0 }
        } else {
            0.0
        };
        for i in 0..8 {
            let j = (i + 1) % 8;
            let mid = (ring0[i] + ring0[j] + ring1[i] + ring1[j]) * 0.25;
            let hint = Vec3::new(mid.x, mid.y, slope);
            let color = Self::oct_color(i, palette.0, palette.1, palette.2);
            self.quad(ring0[i], ring0[j], ring1[j], ring1[i], color, hint);
        }
    }

    fn annulus(&mut self, z: f32, r_in: f32, r_out: f32, facing_z: f32, palette: ([u8; 4], [u8; 4], [u8; 4])) {
        let ri = Self::oct_ring(z, r_in);
        let ro = Self::oct_ring(z, r_out);
        let hint = Vec3::new(0.0, 0.0, facing_z.signum());
        for i in 0..8 {
            let j = (i + 1) % 8;
            let color = Self::oct_color(i, palette.0, palette.1, palette.2);
            self.quad(ri[i], ro[i], ro[j], ri[j], color, hint);
        }
    }

    fn lens_disc(&mut self, z: f32, r: f32, facing_z: f32) {
        let ring = Self::oct_ring(z, r);
        let center = Vec3::new(0.0, 0.0, z);
        let hint = Vec3::new(0.0, 0.0, facing_z.signum());
        let deep = rgb(0x1A4854);
        let mid = rgb(0x266775);
        let glint = rgb(0x70C6CC);
        let spark = rgb(0xBCE8DD);
        let colors = [mid, glint, spark, glint, mid, deep, deep, mid];
        for i in 0..8 {
            self.tri(center, ring[i], ring[(i + 1) % 8], colors[i], hint);
        }
    }

    fn cuboid(&mut self, center: Vec3, size: Vec3, top: [u8; 4], side: [u8; 4], bottom: [u8; 4]) {
        let h = size * 0.5;
        let v = [
            center + Vec3::new(-h.x, -h.y, -h.z),
            center + Vec3::new(h.x, -h.y, -h.z),
            center + Vec3::new(h.x, h.y, -h.z),
            center + Vec3::new(-h.x, h.y, -h.z),
            center + Vec3::new(-h.x, -h.y, h.z),
            center + Vec3::new(h.x, -h.y, h.z),
            center + Vec3::new(h.x, h.y, h.z),
            center + Vec3::new(-h.x, h.y, h.z),
        ];
        self.quad(v[3], v[2], v[6], v[7], top, Vec3::Y);
        self.quad(v[0], v[1], v[5], v[4], bottom, Vec3::NEG_Y);
        self.quad(v[0], v[1], v[2], v[3], side, Vec3::NEG_Z);
        self.quad(v[4], v[5], v[6], v[7], side, Vec3::Z);
        self.quad(v[1], v[5], v[6], v[2], side, Vec3::X);
        self.quad(v[0], v[4], v[7], v[3], side, Vec3::NEG_X);
    }
}

fn build_scope_geometry() -> Geometry {
    let mut b = ScopeBuilder::default();
    let steel = (rgb(0x5A656B), rgb(0x343B40), rgb(0x232A30));
    let steel_mid = rgb(0x3C444A);
    let hood = (steel_mid, rgb(0x2B3136), rgb(0x232A30));
    let rim = (rgb(0x747F86), steel_mid, rgb(0x232A30));
    let brass = (rgb(0x9E8457), rgb(0x826C48), rgb(0x5D4C32));
    let rail = (rgb(0x363B3D), rgb(0x292C2D), rgb(0x1C1F20));
    let dark = (rgb(0x232A30), rgb(0x232A30), rgb(0x232A30));

    // Objective bell (-Z front), recessed lip, lens, tapered neck.
    b.tube(-0.50, -0.32, 0.098, 0.098, hood);
    b.annulus(-0.50, 0.080, 0.098, -1.0, rim);
    b.tube(-0.50, -0.462, 0.080, 0.080, dark);
    b.lens_disc(-0.462, 0.080, -1.0);
    b.tube(-0.32, -0.255, 0.098, 0.058, steel);

    // Main tube.
    b.tube(-0.255, 0.305, 0.058, 0.058, steel);

    // Ocular flare, bell, rim, lens (+Z rear).
    b.tube(0.305, 0.35, 0.058, 0.079, steel);
    b.tube(0.35, 0.50, 0.079, 0.079, hood);
    b.annulus(0.50, 0.062, 0.079, 1.0, rim);
    b.tube(0.470, 0.50, 0.062, 0.062, dark);
    b.lens_disc(0.470, 0.062, 1.0);

    // Central turret block + elevation (+Y) & windage (+X) turrets.
    b.cuboid(Vec3::new(0.0, 0.0, 0.02), Vec3::new(0.128, 0.128, 0.112), steel.0, steel.1, steel.2);
    b.cuboid(Vec3::new(0.0, 0.082, 0.02), Vec3::new(0.076, 0.036, 0.076), brass.0, brass.1, brass.2);
    b.cuboid(Vec3::new(0.0, 0.106, 0.02), Vec3::new(0.086, 0.018, 0.086), rim.0, steel_mid, steel.2);
    b.cuboid(Vec3::new(0.082, 0.0, 0.02), Vec3::new(0.036, 0.072, 0.072), brass.0, brass.1, brass.2);
    b.cuboid(Vec3::new(0.106, 0.0, 0.02), Vec3::new(0.018, 0.082, 0.082), steel.0, steel.1, steel.2);

    // Dual aged-brass mounting rings, legs, cross-bolts, and longitudinal rail base.
    let brass_dark = (brass.2, brass.2, brass.2);
    for z in [-0.17f32, 0.20f32] {
        b.tube(z - 0.026, z + 0.026, 0.071, 0.071, brass);
        b.annulus(z - 0.026, 0.058, 0.071, -1.0, brass_dark);
        b.annulus(z + 0.026, 0.058, 0.071, 1.0, brass_dark);
        b.cuboid(Vec3::new(0.0, -0.088, z), Vec3::new(0.078, 0.068, 0.048), steel_mid, rail.1, rail.2);
        for sx in [-0.045f32, 0.045f32] {
            b.cuboid(Vec3::new(sx, -0.120, z), Vec3::new(0.016, 0.022, 0.022), brass.0, brass.1, brass.2);
        }
    }
    b.cuboid(Vec3::new(0.0, -0.127, 0.015), Vec3::new(0.094, 0.036, 0.50), rail.0, rail.1, rail.2);

    Geometry {
        texture: BLOCKS_TEX.into(),
        vertices: b.vertices,
        indices: b.indices,
    }
}

fn transform_geom(source: &Geometry, f: impl Fn(Vec3) -> Vec3) -> Geometry {
    Geometry {
        texture: source.texture.clone(),
        vertices: source
            .vertices
            .iter()
            .map(|v| Vertex {
                position: f(Vec3::from_array(v.position)).to_array(),
                uv: v.uv,
                color: v.color,
            })
            .collect(),
        indices: source.indices.clone(),
    }
}

fn merge_with_scope(base: &Geometry, scope: &Geometry) -> Geometry {
    let mut vertices = base.vertices.clone();
    let offset = vertices.len() as u32;
    vertices.extend(scope.vertices.iter().map(|v| Vertex {
        position: (Vec3::from_array(v.position) * SCOPE_LENGTH + MOUNT_CENTER).to_array(),
        uv: v.uv,
        color: v.color,
    }));
    let mut indices = base.indices.clone();
    indices.extend(scope.indices.iter().map(|i| i + offset));
    Geometry {
        texture: base.texture.clone(),
        vertices,
        indices,
    }
}

fn icon_rotation(view: [f32; 3]) -> Quat {
    Transform::from_translation(Vec3::from_array(view))
        .looking_at(Vec3::ZERO, Vec3::Y)
        .rotation
        .conjugate()
}

struct ModelPose {
    icon_view: [f32; 3],
    icon_offset: [f32; 3],
    icon_scale: f32,
    fp_rot_x_deg: f32,
    fp_scale: f32,
    fp_offset: Vec3,
    with_editor: bool,
}

fn push_modes(
    geometries: &mut Vec<Geometry>,
    ui: Geometry,
    pose: ModelPose,
) -> ([usize; 6], Option<usize>) {
    let rot_fp = Quat::from_rotation_x(pose.fp_rot_x_deg.to_radians());
    let first = transform_geom(&ui, |p| rot_fp * (p * pose.fp_scale) + pose.fp_offset);
    let world = transform_geom(&ui, |p| p * 0.3);
    let rot_icon = icon_rotation(pose.icon_view);
    let off = Vec3::from_array(pose.icon_offset);
    let projected = transform_geom(&ui, |p| {
        let q = rot_icon * (p * pose.icon_scale + off);
        Vec3::new(q.x / 0.9, q.y / 0.9, 0.605902 - q.z * 0.05)
    });
    let editor = pose.with_editor.then(|| {
        let e = transform_geom(&ui, |p| Vec3::new(-p.y * (2. / 3.), -p.z * (2. / 3.), 0.6 - 0.03 * p.x));
        let idx = geometries.len();
        geometries.push(e);
        idx
    });
    let i_ui = geometries.len();
    geometries.push(ui);
    let i_first = geometries.len();
    geometries.push(first);
    let i_world = geometries.len();
    geometries.push(world);
    let i_proj = geometries.len();
    geometries.push(projected);
    ([i_ui, i_first, i_ui, i_world, i_world, i_proj], editor)
}

fn canonical(value: u32) -> Option<u32> {
    let id = (value & 1023) as u16;
    if id == SCOPE_ID {
        return Some(u32::from(SCOPE_ID));
    }
    if id == MUSKET_ID && sc_world::plugin_items::has_attachment(value) {
        let hammer = ((value >> 14) & 4) << 14;
        return Some(u32::from(MUSKET_ID) | hammer | SCOPED_FLAG);
    }
    None
}

fn build_plugin_models() -> Option<PluginModels> {
    let scope_ui = build_scope_geometry();
    let mut geometries = Vec::with_capacity(14);
    let mut items = Vec::with_capacity(3);
    let mut editors = Vec::with_capacity(2);

    // 1 & 2. Scoped Musket (uncocked & cocked), sharing UI/First/Third/World modes with editor views.
    for hammer in [0u32, 4u32] {
        let base_key = u32::from(MUSKET_ID) | (hammer << 14);
        let base = draw_models::vanilla_model(base_key)?;
        let base_ui = base.geometry(Mode::Ui);
        let combined_ui = merge_with_scope(&base_ui, &scope_ui);
        let (mg, editor_slot) = push_modes(
            &mut geometries,
            combined_ui,
            ModelPose {
                icon_view: base.icon_view,
                icon_offset: base.icon_offset,
                icon_scale: base.icon_scale,
                fp_rot_x_deg: base.first_person_rotation[0],
                fp_scale: base.first_person_scale,
                fp_offset: Vec3::from_array(base.first_person_offset),
                with_editor: true,
            },
        );
        let value = base_key | SCOPED_FLAG;
        items.push(PluginModelSpec {
            value,
            geometry: mg,
            billboard: false,
            icon_view: base.icon_view,
            icon_offset: base.icon_offset,
            icon_scale: base.icon_scale,
            first_person_scale: base.first_person_scale,
            first_person_rotation: base.first_person_rotation,
            first_person_offset: base.first_person_offset,
        });
        if let Some(slot) = editor_slot {
            let mut eg = mg;
            eg[5] = slot;
            editors.push(PluginModelSpec {
                value,
                geometry: eg,
                billboard: false,
                icon_view: base.icon_view,
                icon_offset: base.icon_offset,
                icon_scale: base.icon_scale,
                first_person_scale: base.first_person_scale,
                first_person_rotation: base.first_person_rotation,
                first_person_offset: base.first_person_offset,
            });
        }
    }

    // 3. Standalone Sniper Scope (ID 264)
    let scope_view = [-1.0, 0.45, -0.85];
    let scope_off = [0.0, 0.02, 0.0];
    let scope_scale = 1.55;
    let (sg, _) = push_modes(
        &mut geometries,
        scope_ui,
        ModelPose {
            icon_view: scope_view,
            icon_offset: scope_off,
            icon_scale: scope_scale,
            fp_rot_x_deg: 25.0,
            fp_scale: 0.45,
            fp_offset: Vec3::new(0.55, -0.45, -0.65),
            with_editor: false,
        },
    );
    items.push(PluginModelSpec {
        value: u32::from(SCOPE_ID),
        geometry: sg,
        billboard: false,
        icon_view: scope_view,
        icon_offset: scope_off,
        icon_scale: scope_scale,
        first_person_scale: 0.45,
        first_person_rotation: [25.0, 20.0, 0.0],
        first_person_offset: [0.55, -0.45, -0.65],
    });

    Some(PluginModels::from_geometries(canonical, geometries, items, editors))
}

#[derive(Component)]
struct ScopeOverlay;
#[derive(Component)]
struct SideBar {
    side: u8,
}
#[derive(Component)]
struct Aperture;
#[derive(Component)]
struct CrosshairLine {
    vertical: bool,
    sharp: bool,
}

fn aperture_mask_image() -> Image {
    const SIZE: usize = 512;
    let mut data = vec![0u8; SIZE * SIZE * 4];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let nx = (x as f32 + 0.5) / (SIZE as f32 * 0.5) - 1.0;
            let ny = (y as f32 + 0.5) / (SIZE as f32 * 0.5) - 1.0;
            let r = (nx * nx + ny * ny).sqrt();
            // Outer black surround + smooth CS2 inner optical rim vignette.
            let alpha = if r >= 0.96 {
                1.0
            } else if r > 0.78 {
                let t = ((r - 0.78) / 0.18).clamp(0.0, 1.0);
                t * t * (3.0 - 2.0 * t)
            } else {
                0.0
            };
            let idx = (y * SIZE + x) * 4;
            data[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }
    Image::new(
        Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

fn blur_strip_image(vertical: bool) -> Image {
    const N: usize = 64;
    let mut data = vec![0u8; N * 4];
    for i in 0..N {
        let u = (i as f32 + 0.5) / (N as f32 * 0.5) - 1.0;
        let alpha = (-(u * u) * 5.2).exp() * (1.0 - (u.abs()).powi(4)).max(0.0);
        let idx = i * 4;
        data[idx + 3] = (alpha * 255.0).round() as u8;
    }
    let (width, height) = if vertical { (N as u32, 1) } else { (1, N as u32) };
    Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

fn ensure_overlay(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    existing: Query<(), With<ScopeOverlay>>,
) {
    if !existing.is_empty() {
        return;
    }
    let mask = images.add(aperture_mask_image());
    let blur_h = images.add(blur_strip_image(false));
    let blur_v = images.add(blur_strip_image(true));
    commands
        .spawn((
            sc_client::bridge::WorldScoped,
            ScopeOverlay,
            Visibility::Hidden,
            ZIndex(5),
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                ..default()
            },
        ))
        .with_children(|root| {
            for side in 0..4 {
                root.spawn((
                    SideBar { side },
                    BackgroundColor(Color::BLACK),
                    Pickable::IGNORE,
                    Node {
                        position_type: PositionType::Absolute,
                        ..default()
                    },
                ));
            }
            root.spawn((
                Aperture,
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    overflow: Overflow::clip(),
                    ..default()
                },
            ))
            .with_children(|ap| {
                // Full-diameter crosshair lines (sharp 1px + feathered Gaussian blur pair).
                for vertical in [false, true] {
                    ap.spawn((
                        CrosshairLine {
                            vertical,
                            sharp: true,
                        },
                        BackgroundColor(Color::BLACK),
                        Pickable::IGNORE,
                        Node {
                            position_type: PositionType::Absolute,
                            ..default()
                        },
                    ));
                    ap.spawn((
                        CrosshairLine {
                            vertical,
                            sharp: false,
                        },
                        ImageNode::new(if vertical {
                            blur_v.clone()
                        } else {
                            blur_h.clone()
                        }),
                        Pickable::IGNORE,
                        Node {
                            position_type: PositionType::Absolute,
                            ..default()
                        },
                    ));
                }
                // Vignette & circular black surround drawn on top of crosshair tips.
                ap.spawn((
                    ImageNode::new(mask),
                    Pickable::IGNORE,
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Percent(100.),
                        height: Val::Percent(100.),
                        ..default()
                    },
                ));
            });
        });
}

type ApertureNode<'w, 's> =
    Single<'w, 's, &'static mut Node, (With<Aperture>, Without<SideBar>, Without<CrosshairLine>)>;
type BarQuery<'w, 's> =
    Query<'w, 's, (&'static SideBar, &'static mut Node), (Without<Aperture>, Without<CrosshairLine>)>;
type LineQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static CrosshairLine,
        &'static mut Node,
        &'static mut Visibility,
        Option<&'static mut BackgroundColor>,
        Option<&'static mut ImageNode>,
    ),
    (Without<Aperture>, Without<SideBar>, Without<ScopeOverlay>),
>;

#[expect(
    clippy::too_many_arguments,
    reason = "syncs scoped overlay aperture and dynamic blurred crosshairs"
)]
fn update_overlay(
    game: Res<Session>,
    client: Res<Client>,
    window: Single<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    mut overlay: Single<&mut Visibility, With<ScopeOverlay>>,
    mut aperture: ApertureNode,
    mut bars: BarQuery,
    mut lines: LineQuery,
) {
    let Some(scope) = client.active_scope(&game) else {
        overlay.set_if_neq(Visibility::Hidden);
        return;
    };
    let s = scale.0.max(0.01);
    let vw = window.width() / s;
    let vh = window.height() / s;
    if vw <= 0. || vh <= 0. {
        overlay.set_if_neq(Visibility::Hidden);
        return;
    }
    overlay.set_if_neq(Visibility::Visible);

    let d = vw.min(vh);
    let ox = (vw - d) * 0.5;
    let oy = (vh - d) * 0.5;
    aperture.left = Val::Px(ox);
    aperture.top = Val::Px(oy);
    aperture.width = Val::Px(d);
    aperture.height = Val::Px(d);

    for (bar, mut node) in &mut bars {
        let (left, top, width, height) = match bar.side {
            0 => (0., 0., vw, oy),
            1 => (0., oy + d, vw, (vh - oy - d).max(0.)),
            2 => (0., oy, ox, d),
            _ => (ox + d, oy, (vw - ox - d).max(0.), d),
        };
        node.left = Val::Px(left);
        node.top = Val::Px(top);
        node.width = Val::Px(width);
        node.height = Val::Px(height);
    }

    let blur = scope.blur.clamp(0., 1.);
    let px = 1. / (window.scale_factor() * s).max(0.01);
    let sharp_alpha = (1. - blur * 1.4).clamp(0., 1.);
    let blur_alpha = (blur * 0.92).clamp(0., 0.92);
    let blur_thickness = (3.0 + blur * (PI * 5.0)) * px;

    for (line, mut node, mut vis, bg, img) in &mut lines {
        let (thickness, alpha) = if line.sharp {
            (px, sharp_alpha)
        } else {
            (blur_thickness, blur_alpha)
        };
        vis.set_if_neq(if alpha > 0.01 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if line.vertical {
            node.left = Val::Px((d - thickness) * 0.5);
            node.top = Val::Px(0.);
            node.width = Val::Px(thickness);
            node.height = Val::Px(d);
        } else {
            node.left = Val::Px(0.);
            node.top = Val::Px((d - thickness) * 0.5);
            node.width = Val::Px(d);
            node.height = Val::Px(thickness);
        }
        if let Some(mut bg) = bg {
            bg.0 = Color::srgba(0., 0., 0., alpha);
        }
        if let Some(mut img) = img {
            img.color = Color::srgba(1., 1., 1., alpha);
        }
    }
}

pub fn client(app: &mut App) {
    draw_models::register_plugin_models(build_plugin_models);
    app.add_systems(
        Update,
        (ensure_overlay, update_overlay)
            .chain()
            .run_if(sc_client::bridge::world_active)
            .after(sc_client::client::receive),
    );
}
