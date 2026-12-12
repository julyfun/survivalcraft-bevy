//! Private water course. After Runtime, only ordinary mouse motion, Input and Save.
use sc_client::{
    Session,
    client::Client,
};
use sc_world::{
    creature_model::Rig,
    protocol::Intent,
};
use bevy::{
    input::mouse::MouseMotion,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};

#[derive(Resource, Default)]
pub struct Capture {
    template: Option<String>,
    armed: bool,
    start: f64,
    pending: bool,
    records: Vec<serde_json::Value>,
    last: Option<sc_core::fish_model::Pose>,
    last_age: f64,
    saves: Option<u64>,
}
impl Capture {
    pub fn new(template: Option<String>) -> Self {
        Self {
            template,
            ..default()
        }
    }
}
#[derive(Component)]
struct Shot(usize);

pub fn prepare(core: &mut sc_sim::authority::Core, template: &str) -> Result<(), String> {
    if !core.simulation.model_profiles().fish.contains_key(template) {
        return Err("Unknown fish template".into());
    }
    crate::hotbar_capture::prepare(core)?;
    core.simulation.set_natural_spawning(false);
    core.simulation.clear_creatures();
    *core.simulation.body_space_mut() = Default::default();
    core.simulation.time_mut().elapsed = 10.;
    for x in -12i32..=12 {
        for z in -14..=8 {
            for y in 60..=71 {
                let value = if x.abs() == 12 || z == -14 || z == 8 || y == 60 {
                    3
                } else if y == 71 {
                    18 | (16 << 14)
                } else {
                    18
                };
                core.edit(IVec3::new(x, y, z), value);
            }
        }
    }
    // Remain inside the original water-fog range, including for large cetaceans.
    core.simulation.set_spawn_point([0.5, 65.6, -1.]);
    let course_survival = core.simulation.survival();
    let course_spawn = core.simulation.spawn_point();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |actor| {
            actor.view.position = course_spawn;
            actor.view.yaw = 0.;
            actor.view.pitch = -0.1;
            actor.view.flying = !course_survival;
            actor.body = Some(sc_world::locomotion::Body {
                position: [
                    course_spawn[0],
                    course_spawn[1] - sc_world::locomotion::EYE,
                    course_spawn[2],
                ],
                ..default()
            });
        })?;
    }
    core.spawn_creature(
        template,
        Vec3::new(0.5, 65., -3.5),
        std::f32::consts::FRAC_PI_2,
        0.,
    )?;
    core.simulation
        .update_preview_model(core.tick_rules(), sc_sim::simulation::models::Pass::Fish)?;
    core.save()
}

/// Ordinary device-event adapter; the production player controller owns the camera.
pub fn track(
    state: Res<Capture>,
    profiles: Res<sc_sim::simulation::models::Profiles>,
    game: Res<Session>,
    client: Res<Client>,
    camera: Single<(&Transform, &sc_client::player::Player), With<sc_client::Player>>,
    mut motion: MessageWriter<MouseMotion>,
) {
    if state.template.is_none() || !game.playing || !state.armed || state.saves.is_some() {
        return;
    }
    let Some(fish) = client.creatures.first() else {
        return;
    };
    let Some(profile) = profiles.fish.get(&fish.model) else {
        return;
    };
    let height = profile.size[1];
    let delta = Vec3::from_array(fish.position) + Vec3::Y * (height * 0.5) - camera.0.translation;
    if delta.length_squared() < 0.01 {
        return;
    }
    let yaw = (-delta.x).atan2(-delta.z);
    let pitch = (delta.y / delta.length()).asin();
    let turn = (yaw - camera.1.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
        - std::f32::consts::PI;
    motion.write(MouseMotion {
        delta: Vec2::new(-turn, camera.1.pitch - pitch) / (0.002 * game.sensitivity),
    });
}
pub fn drive(state: Res<Capture>, mut client: ResMut<Client>) {
    if state.template.is_some() {
        client.input.active = state.armed && state.saves.is_none();
        client.input.axes = [0.; 3];
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "read-only native rig/material observer"
)]
pub fn observe(
    profiles: Res<sc_sim::simulation::models::Profiles>,
    mut commands: Commands,
    mut state: ResMut<Capture>,
    game: Res<Session>,
    client: Res<Client>,
    time: Res<Time<Real>>,
    assets: Res<AssetServer>,
    images: Res<Assets<Image>>,
    materials: Res<Assets<sc_render::air_fog_view::FogMaterial>>,
    roots: Query<(Entity, &Name, &sc_render::wildlife::Grazer)>,
    bones: Query<(Entity, &Transform, &sc_render::wildlife::Bone)>,
    meshes: Query<
        (
            Entity,
            &MeshMaterial3d<sc_render::air_fog_view::FogMaterial>,
            &ViewVisibility,
        ),
        With<Mesh3d>,
    >,
    parents: Query<&ChildOf>,
    camera: Single<&Transform, With<sc_client::Player>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(template) = state.template.clone() else {
        return;
    };
    assert!(
        time.elapsed_secs() < 70.,
        "Fish native timeout: {template}, images {}",
        state.records.len()
    );
    if state.pending || !client.connected || !game.playing || game.page == sc_client::Page::Loading {
        return;
    }
    if let Some(saved) = state.saves {
        if client.saves_received > saved {
            if !sc_client::capture_output::json(
                &mut exit,
                format!("validation/fish-native-{template}.json"),
                &serde_json::json!({
                    "template":template,"records":state.records,"saved":true,
                    "post_runtime_core_session_camera_or_pose_injection":false,"physical_input_claimed":false,
                    "scope":"Live authoritative fish in water; actual client bones/materials and GPU screenshots. Original full-frame pixel parity not claimed."
                }),
            ) {
                return;
            }
            state.template = None;
            exit.write(AppExit::Success);
        }
        return;
    }
    let Some((root, _, grazer)) = roots.iter().find(|(_, n, _)| n.as_str() == template) else {
        return;
    };
    let pose = grazer.pose();
    let Some(Rig::Fish(rig)) = &pose.rig else {
        return;
    };
    let Some(texture) = sc_client::capture_output::require_option(
        &mut exit,
        format!("Missing fish texture for {template}"),
        sc_render::creature_visual::texture(&template),
    ) else {
        return;
    };
    let expected = format!("imported/{texture}.png");
    let mut mesh_count = 0;
    let mut visible = 0;
    for (entity, material, visibility) in &meshes {
        if !parents.iter_ancestors(entity).any(|p| p == root) {
            continue;
        }
        let Some(material) = materials.get(&material.0) else {
            return;
        };
        let Some(texture) = &material.base.base_color_texture else {
            return;
        };
        if !images.contains(texture.id()) {
            return;
        }
        if assets
            .get_path(texture.id())
            .is_none_or(|p| p.path() != std::path::Path::new(&expected))
        {
            return;
        }
        mesh_count += 1;
        visible += usize::from(visibility.get());
    }
    if mesh_count == 0 || visible == 0 || pose.opacity < 0.99 {
        return;
    }
    let Some(profile) = profiles.fish.get(&template) else {
        return;
    };
    let height = profile.size[1];
    let mut records = Vec::new();
    let mut tail_count = 0;
    let mut error = 0_f32;
    for (entity, transform, bone) in &bones {
        if !parents.iter_ancestors(entity).any(|p| p == root) {
            continue;
        }
        tail_count += usize::from(bone.name.starts_with("Tail"));
        let expected = Transform::from_matrix(sc_world::corpse_pose::apply(
            bone.rest.to_matrix(),
            pose.delta(&bone.name, height),
        ))
        .to_matrix();
        let actual = transform.to_matrix().to_cols_array();
        error = actual
            .into_iter()
            .zip(expected.to_cols_array())
            .map(|(a, b)| (a - b).abs())
            .fold(error, f32::max);
        records.push(serde_json::json!({"name":bone.name,"matrix":actual}));
    }
    if tail_count == 0 {
        return;
    }
    assert!(error < 0.00001, "Replicated fish bones diverged: {error}");
    if !state.armed {
        state.armed = true;
        state.start = game.elapsed;
        return;
    }
    if game.elapsed < state.start + 0.2 {
        return;
    }
    if let Some(last) = &state.last {
        let distance = last
            .tails
            .iter()
            .flatten()
            .zip(rig.tails.iter().flatten())
            .map(|(a, b)| (a - b).abs())
            .fold(0_f32, f32::max);
        if game.elapsed < state.last_age + 0.15 || distance < 0.04 {
            return;
        }
    }
    let index = state.records.len();
    state.records.push(serde_json::json!({"elapsed":game.elapsed,"tick":client.tick,"fish":client.creatures,
        "camera_position":camera.translation.to_array(),
        "applied_pose":pose,"bones":records,"matrix_error":error,"meshes":mesh_count,"visible_meshes":visible,"texture":expected}));
    state.last = Some(rig.clone());
    state.last_age = game.elapsed;
    state.pending = true;
    commands
        .spawn((Screenshot::primary_window(), Shot(index)))
        .observe(captured);
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut state: ResMut<Capture>,
    mut client: ResMut<Client>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(shot) = shots.get(event.entity) else {
        return;
    };
    let Some(template) = &state.template else {
        return;
    };
    if !sc_client::capture_output::screenshot(
        &mut exit,
        format!("validation/fish-native-{template}-{}.png", shot.0),
        &event.image,
    ) {
        return;
    }
    state.pending = false;
    if state.records.len() == 2 {
        state.saves = Some(client.saves_received);
        client.queue(Intent::Input(Default::default()));
        client.queue(Intent::Save);
    }
}
