//! Declared paused asset gallery. After Runtime, only normal Input/Save and read-only observations.
use crate::{air_fog_view::FogMaterial, client::Client};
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

pub fn prepare(core: &mut crate::authority::Core) -> Result<(), String> {
    crate::hotbar_capture::prepare(core)?;
    core.simulation.clear_creatures();
    core.config.natural_spawning = false;
    core.spawn = [0.5, 67. + crate::locomotion::EYE, 17.5];
    core.edit(IVec3::new(0, 66, 17), 3);
    let owner = core.local_owner.unwrap();
    core.simulation.configure_player(owner, |a| {
        a.view.position = core.spawn;
        a.view.yaw = 0.;
        a.view.pitch = -0.2;
        a.body = Some(crate::locomotion::Body {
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
        client.input = crate::protocol::Input::default();
    }
}
type Roots<'w, 's> =
    Query<'w, 's, (Entity, &'static Name, &'static WorldAssetRoot), With<crate::wildlife::Grazer>>;
#[allow(clippy::too_many_arguments)]
pub fn observe(
    mut state: ResMut<Capture>,
    time: Res<Time<Real>>,
    assets: Res<AssetServer>,
    images: Res<Assets<Image>>,
    materials: Res<Assets<FogMaterial>>,
    meshes: Query<(Entity, &MeshMaterial3d<FogMaterial>), With<Mesh3d>>,
    roots: Roots,
    parents: Query<&ChildOf>,
    mut commands: Commands,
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
        let expected = crate::creature_visual::texture(name.as_str()).unwrap();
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
        records.push(serde_json::json!({"template":name.as_str(),"model":crate::creature_visual::model(name.as_str()),"texture":expected,"meshes":count}));
    }
    records.sort_by_key(|r| r["template"].as_str().unwrap().to_owned());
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
    event
        .image
        .clone()
        .try_into_dynamic()
        .unwrap()
        .save("validation/creature-models-native.png")
        .unwrap();
    std::fs::write(
        "validation/creature-models-native.json",
        serde_json::to_string_pretty(state.report.as_ref().unwrap()).unwrap(),
    )
    .unwrap();
    exit.write(AppExit::Success);
}
