//! Initial authoritative walking course and native Input/Save-only acceptance.
use sc_client::{
    Player,
    Session,
};
use sc_sim::authority::Core;
use sc_world::protocol::{Input, Intent};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use std::collections::BTreeMap;
pub fn prepare_course(core: &mut Core) -> Result<(), String> {
    if !core.simulation.flat() {
        return Err("Footsteps course requires flat terrain".into());
    }
    core.simulation
        .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 8.5]);
    core.simulation.clear_creatures();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().calendar.mode = 1;
    for x in -1..=1 {
        for z in -3..=1 {
            core.simulation.terrain_mut().ensure(IVec2::new(x, z));
        }
    }
    for x in -2..=2 {
        for z in -30..=12 {
            let ground = if z >= 4 || z <= -21 {
                21
            } else if z >= -4 {
                7
            } else {
                3
            };
            core.edit(IVec3::new(x, 64, z), ground);
            core.edit(
                IVec3::new(x, 65, z),
                if (-20..=-13).contains(&z) { 18 } else { 0 },
            );
        }
    }
    Ok(())
}
#[derive(Resource, Default)]
pub struct Audit {
    enabled: bool,
    phase: u8,
    last: u64,
    counts: BTreeMap<String, usize>,
    finished: f32,
    saves: u64,
    shot: bool,
    image_ready: bool,
}
impl Audit {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..default()
        }
    }
}
#[derive(Component)]
struct Shot;
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    game: Res<'w, Session>,
    time: Res<'w, Time<Real>>,
    sound: Res<'w, sc_render::material_audio_view::Presentation>,
}
pub fn audit(
    mut commands: Commands,
    mut state: ResMut<Audit>,
    view: View,
    mut client: ResMut<sc_client::client::Client>,
    mut camera: Single<(&mut Transform, &mut Player)>,
    mut exit: MessageWriter<AppExit>,
) {
    if !state.enabled {
        return;
    }
    assert!(view.time.elapsed_secs() < 65., "Native footsteps timed out");
    camera.1.yaw = 0.;
    camera.1.pitch = -0.15;
    camera.0.rotation = Quat::from_rotation_x(-0.15);
    let mut input = Input {
        active: true,
        yaw: 0.,
        pitch: -0.15,
        ..default()
    };
    if view.time.elapsed_secs() > 4. && state.phase == 0 {
        input.axes = [0., 0., -1.];
    }
    if state.phase == 0 && camera.0.translation.z < -26. {
        state.phase = 1;
        state.finished = view.time.elapsed_secs();
        input.axes = [0.; 3];
    }
    client.input = input;
    let report = view.sound.report();
    for sound in view.sound.recent() {
        if sound.id > state.last {
            state.last = sound.id;
            *state.counts.entry(sound.path.clone()).or_default() += 1;
        }
    }
    if !state.shot && state.counts.keys().any(|n| n.contains("/Water/")) {
        state.shot = true;
        commands
            .spawn((Screenshot::primary_window(), Shot))
            .observe(captured);
    }
    if state.phase == 1 && view.time.elapsed_secs() - state.finished > 3. {
        for material in ["Wood", "Sand", "Stone", "Water", "Squishy"] {
            assert!(
                state
                    .counts
                    .keys()
                    .any(|n| n.contains(&format!("/{material}/"))),
                "Missing native footsteps {material}: {:?}",
                state.counts
            );
        }
        assert!(view.sound.observed >= 20);
        assert_eq!(report["pending"], 0);
        assert_eq!(report["active_sinks"], 0);
        state.saves = client.saves_received;
        client.queue(Intent::Save);
        state.phase = 2;
    }
    if state.phase == 2 && client.saves_received > state.saves && state.image_ready {
        if !sc_client::capture_output::json(
            &mut exit,
            "validation/footsteps-world-report.json",
            &serde_json::json!({"protocol":sc_world::protocol::VERSION,"production_authority":true,"post_transfer_actions":"normal Input and acknowledged Save only","initial_course_before_runtime":true,"sound_injection":false,"render_injection":false,"post_transfer_pose_injection":false,"played_paths":state.counts,"final":report,"position":camera.0.translation.to_array(),"game_time":view.game.game_time,"save_acknowledged":true,"scope":"Native AudioSinks and ordinary material/water/wet-feet route, not recorded speaker waveform or full human animation"}),
        ) {
            return;
        }
        state.enabled = false;
        exit.write(AppExit::Success);
    }
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<(), With<Shot>>,
    mut state: ResMut<Audit>,
    mut exit: MessageWriter<AppExit>,
) {
    if shots.contains(event.entity) {
        if !sc_client::capture_output::screenshot(
            &mut exit,
            "validation/footsteps-world.png",
            &event.image,
        ) {
            return;
        }
        state.image_ready = true;
    }
}
