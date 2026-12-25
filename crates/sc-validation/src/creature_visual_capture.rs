//! Declared paused asset gallery. After Runtime, only normal Input/Save and read-only observations.
use sc_render::air_fog_view::FogMaterial;
use sc_client::client::Client;
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
pub const SPECIES: [&str; 8] = [
    "Bass_Sea",
    "Bass_Freshwater",
    "Ray_Yellow",
    "Ray_Brown",
    "Seagull",
    "Shark_Tiger",
    "Cow_Brown",
    "Ostrich",
];
#[derive(Resource, Default)]
pub struct Capture {
    enabled: bool,
    shot: bool,
    report: Option<serde_json::Value>,
}
impl Capture {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..default()
        }
    }
}
#[derive(Component)]
struct Shot;
#[derive(serde::Serialize)]
struct Species<'a> {
    template: &'a str,
    model: &'a str,
    texture: String,
    meshes: usize,
}

pub fn prepare(core: &mut sc_sim::authority::Core) -> Result<(), String> {
    crate::hotbar_capture::prepare(core)?;
    core.simulation.clear_creatures();
    core.simulation.set_natural_spawning(false);
    core.simulation
        .set_spawn_point([0.5, 67. + sc_world::locomotion::EYE, 17.5]);
    let course_spawn = core.simulation.spawn_point();
    core.edit(IVec3::new(0, 66, 17), 3);
    let owner = core
        .local_owner
        .ok_or("Cannot get owner for creature visual capture")?;
    core.simulation.configure_player(owner, |a| {
        a.view.position = course_spawn;
        a.view.yaw = 0.;
        a.view.pitch = -0.2;
        a.body = Some(sc_world::locomotion::Body {
            position: [0.5, 67., 17.5],
            ..default()
        });
    })?;
    for (i, name) in SPECIES.iter().enumerate() {
        let x = (i % 4) as f32 * 4. - 5.5;
        let z = if i < 4 { 4. } else { -3. };
        let id =
            core.spawn_creature(name, Vec3::new(x, 65.2, z), std::f32::consts::FRAC_PI_2, 0.)?;
        let elapsed = core.simulation.time().elapsed;
        core.simulation.configure_creature(id, |animal| {
            if let Some(model) = animal.model_state.as_mut() {
                model.refresh_opacity(elapsed, None);
                animal.view.pose = Some(model.view.clone());
            }
        })?;
    }
    core.save()
}
pub fn drive(state: Res<Capture>, mut client: ResMut<Client>) {
    if state.enabled {
        client.input = sc_world::protocol::Input::default();
    }
}
type Roots<'w, 's> =
    Query<'w, 's, (Entity, &'static Name, &'static WorldAssetRoot), With<sc_render::wildlife::Grazer>>;
#[allow(clippy::too_many_arguments)]
pub fn observe(
    mut state: ResMut<Capture>,
    catalog: Res<sc_world::catalog::Catalog>,
    time: Res<Time<Real>>,
    assets: Res<AssetServer>,
    images: Res<Assets<Image>>,
    materials: Res<Assets<FogMaterial>>,
    meshes: Query<(Entity, &MeshMaterial3d<FogMaterial>), With<Mesh3d>>,
    roots: Roots,
    parents: Query<&ChildOf>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    if !state.enabled || state.shot {
        return;
    }
    assert!(
        time.elapsed_secs() < 45.,
        "Creature visual gallery assets did not finish loading"
    );
    if time.elapsed_secs() < 4. || roots.iter().count() != SPECIES.len() {
        return;
    }
    let mut records = Vec::new();
    for (entity, name, root) in &roots {
        if !assets.is_loaded_with_dependencies(root.0.id()) {
            return;
        }
        let Some(expected) = sc_client::capture_output::require_option(
            &mut exit,
            format!("Missing creature visual texture for {name}"),
            sc_render::creature_visual::texture(&catalog, name.as_str()),
        ) else {
            return;
        };
        let expected = format!("imported/{expected}.png");
        let mut count = 0;
        for (mesh, handle) in &meshes {
            if !parents.iter_ancestors(mesh).any(|id| id == entity) {
                continue;
            }
            let Some(mat) = materials.get(&handle.0) else {
                return;
            };
            let Some(texture) = &mat.base.base_color_texture else {
                return;
            };
            if !images.contains(texture.id()) {
                return;
            }
            let Some(path) = assets.get_path(texture.id()) else {
                return;
            };
            if path.path() != std::path::Path::new(&expected) {
                return;
            }
            assert_eq!(mat.base.base_color.alpha(), 1.);
            count += 1;
        }
        if count == 0 {
            return;
        }
        records.push(Species {
            template: name.as_str(),
            model: sc_render::creature_visual::model(&catalog, name.as_str()),
            texture: expected,
            meshes: count,
        });
    }
    records.sort_by_key(|r| r.template);
    state.report = Some(
        serde_json::json!({"species":records,"scope":"Actual native models and per-species textures in an explicitly paused gallery, not live aquatic behavior or original frame parity.","runtime_core_injection":false,"physical_input_claimed":false}),
    );
    state.shot = true;
    commands
        .spawn((Screenshot::primary_window(), Shot))
        .observe(captured);
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<(), With<Shot>>,
    state: Res<Capture>,
    mut exit: MessageWriter<AppExit>,
) {
    if !shots.contains(event.entity) {
        return;
    }
    if !sc_client::capture_output::screenshot(
        &mut exit,
        "validation/creature-models-native.png",
        &event.image,
    ) {
        return;
    }
    let Some(report) = sc_client::capture_output::require_option(
        &mut exit,
        "Creature visual capture is missing its report",
        state.report.as_ref(),
    ) else {
        return;
    };
    if !sc_client::capture_output::json(&mut exit, "validation/creature-models-native.json", report) {
        return;
    }
    exit.write(AppExit::Success);
}
