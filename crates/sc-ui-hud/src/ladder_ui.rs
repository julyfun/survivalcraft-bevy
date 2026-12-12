//! Initial ladder wall and a native normal-input ascent/descent/jump/landing route.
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
pub fn prepare_course(core: &mut Core) -> Result<(), String> {
    if !core.simulation.flat() {
        return Err("Ladder course requires flat terrain".into());
    }
    core.simulation
        .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 1.1]);
    core.simulation.clear_creatures();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().calendar.mode = 1;
    for x in -1..=1 {
        for z in -1..=1 {
            core.simulation.terrain_mut().ensure(IVec2::new(x, z));
        }
    }
    for x in -8..=12 {
        for z in -8..=8 {
            core.edit(IVec3::new(x, 64, z), 3);
        }
    }
    // Supporting wall exists before placing ladders; subsequent changes use normal callbacks.
    for x in -1..=4 {
        for y in 65..=69 {
            core.edit(IVec3::new(x, y, -1), 3);
        }
    }
    for x in -1..=4 {
        for z in -3..=-1 {
            core.edit(IVec3::new(x, 69, z), 3);
        }
    }
    for y in 65..=69 {
        core.edit(IVec3::new(0, y, 0), 59);
        core.edit(IVec3::new(3, y, 0), 213);
    }
    core.edit(IVec3::new(6, 66, 3), 2);
    core.edit(IVec3::new(6, 66, 4), 59);
    Ok(())
}
#[derive(Resource, Default)]
pub struct Audit {
    enabled: bool,
    phase: u8,
    max_y: f32,
    descent_start: f32,
    descent_end: f32,
    top: Option<[f32; 3]>,
    finished: f32,
    shot: bool,
    image_ready: bool,
    saves: u64,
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
    audio: Res<'w, sc_render::material_audio_view::Presentation>,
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
    assert!(
        view.time.elapsed_secs() < 65.,
        "Native ladder route timed out in phase {} at {:?}",
        state.phase,
        camera.0.translation
    );
    state.max_y = state.max_y.max(camera.0.translation.y);
    let mut yaw = 0.;
    let pitch = -0.3;
    let mut input = Input {
        active: true,
        yaw,
        pitch,
        ..default()
    };
    if view.time.elapsed_secs() > 4. {
        match state.phase {
            0 => {
                input.axes = [0., 0., -1.];
                if camera.0.translation.y > sc_world::locomotion::EYE + 67.5 {
                    state.descent_start = camera.0.translation.y;
                    state.phase = 1;
                }
            }
            1 => {
                input.axes = [0., 0., 1.];
                if camera.0.translation.y < sc_world::locomotion::EYE + 65.5 {
                    state.descent_end = camera.0.translation.y;
                    state.phase = 2;
                }
            }
            2 => {
                input.axes = [0., 0., -1.];
                if camera.0.translation.y > sc_world::locomotion::EYE + 69.95
                    && camera.0.translation.z < -0.8
                {
                    state.top = Some(camera.0.translation.to_array());
                    state.phase = 3;
                    state.finished = view.time.elapsed_secs();
                }
            }
            3 => {
                yaw = std::f32::consts::PI;
                input.yaw = yaw;
                // Settle on the platform through ordinary stationary input.
                if (camera.0.translation.y - (70. + sc_world::locomotion::EYE)).abs() < 0.015
                    && view.time.elapsed_secs() - state.finished > 0.25
                {
                    state.phase = 4;
                }
            }
            4 => {
                yaw = std::f32::consts::PI;
                input.yaw = yaw;
                input.axes = [0., 0., -1.];
                input.jump = true;
                // A one-render-frame pulse can precede the next network send.
                // Keep the ordinary jump input until authoritative rise arrives.
                if camera.0.translation.y > 70. + sc_world::locomotion::EYE + 0.08 {
                    state.phase = 5;
                    state.finished = view.time.elapsed_secs();
                }
            }
            5 => {
                yaw = std::f32::consts::PI;
                input.yaw = yaw;
                if camera.0.translation.z < 2.5 {
                    input.axes = [0., 0., -1.];
                }
                if view.time.elapsed_secs() - state.finished > 1.5
                    && camera.0.translation.y < sc_world::locomotion::EYE + 65.05
                    && camera.0.translation.z > 1.
                {
                    state.phase = 6;
                    state.finished = view.time.elapsed_secs();
                }
            }
            _ => {}
        }
    }
    camera.1.yaw = yaw;
    camera.1.pitch = pitch;
    camera.0.rotation = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.);
    client.input = input;
    if !state.shot && state.phase == 2 && camera.0.translation.y > sc_world::locomotion::EYE + 68. {
        state.shot = true;
        commands
            .spawn((Screenshot::primary_window(), Shot))
            .observe(captured);
    }
    let audio = view.audio.report();
    if state.phase == 6 && view.time.elapsed_secs() - state.finished > 3. {
        if !sc_client::capture_output::json(&mut exit, "target/ladders-native-last.json", &audio) {
            return;
        }
        assert!(state.descent_start - state.descent_end > 1.8);
        assert!(state.max_y > sc_world::locomotion::EYE + 70.75);
        assert!(
            view.audio
                .recent()
                .iter()
                .any(|s| s.path.contains("/WoodenLadder/"))
        );
        assert!(
            view.audio
                .recent()
                .iter()
                .filter(|s| s.minimum == 4. && s.queued_volume == 1.5 && s.volume == 1.)
                .count()
                >= 2,
            "Missing jump/landing AudioSink path"
        );
        assert_eq!(audio["pending"], 0);
        assert_eq!(audio["active_sinks"], 0);
        assert!(view.audio.observed >= 8);
        state.saves = client.saves_received;
        client.queue(Intent::Save);
        state.phase = 7;
    }
    if state.phase == 7 && client.saves_received > state.saves && state.image_ready {
        if !sc_client::capture_output::json(
            &mut exit,
            "validation/ladders-world-report.json",
            &serde_json::json!({"protocol":sc_world::protocol::VERSION,"production_authority":true,"actions":"normal W/S walk, turn, jump and acknowledged Save only","initial_course_before_runtime":true,"render_injection":false,"sound_injection":false,"post_transfer_pose_injection":false,"max_camera_y":state.max_y,"descended":state.descent_start-state.descent_end,"top":state.top,"landed":camera.0.translation.to_array(),"audio":audio,"game_time":view.game.game_time,"save_acknowledged":true}),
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
            "validation/ladders-world.png",
            &event.image,
        ) {
            return;
        }
        state.image_ready = true;
    }
}
