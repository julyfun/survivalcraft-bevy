//! Procedural 3D Sniper Scope geometry, GPU-projected icons, and CS2-style reticle overlay.
use crate::{MUSKET_ID, SCOPE_ID};
use bevy::{
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
    ui_render::prelude::UiMaterialPlugin,
};
use sc_client::{Session, client::Client};
use sc_render::draw_models::{self, Geometry, Mode, PluginModelSpec, PluginModels, Vertex};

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

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct ScopeOverlay {
    #[uniform(0)]
    blur: f32,
}

impl UiMaterial for ScopeOverlay {
    fn fragment_shader() -> ShaderRef {
        "shaders/sniper_scope.wesl".into()
    }
}

fn update_overlay(
    mut commands: Commands,
    game: Res<Session>,
    client: Res<Client>,
    mut materials: ResMut<Assets<ScopeOverlay>>,
    mut overlay: Query<(&MaterialNode<ScopeOverlay>, &mut Visibility)>,
) {
    let scope = client.active_scope(&game);
    if let Ok((handle, mut visibility)) = overlay.single_mut() {
        visibility.set_if_neq(if scope.is_some() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
        if let Some(scope) = scope
            && let Some(mut material) = materials.get_mut(&handle.0)
            && material.blur != scope.blur
        {
            material.blur = scope.blur;
        }
    } else if let Some(scope) = scope {
        commands.spawn((
            sc_client::bridge::WorldScoped,
            MaterialNode(materials.add(ScopeOverlay { blur: scope.blur })),
            // Below all HUD roots, including the touch view.
            GlobalZIndex(-2),
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                ..default()
            },
        ));
    }
}

pub fn client(app: &mut App) {
    draw_models::register_plugin_models(build_plugin_models);
    app.add_plugins(UiMaterialPlugin::<ScopeOverlay>::default())
        .add_systems(
            Update,
            update_overlay
                .run_if(sc_client::bridge::world_active)
                .after(sc_client::client::receive),
        );
}
