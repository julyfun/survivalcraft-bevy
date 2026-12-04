//! Initial ladder wall and a native normal-input ascent/descent/jump/landing route.
use crate::{
    Player, Session,
    authority::Core,
    protocol::{Input, Intent},
};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
pub fn prepare_course(core: &mut Core) -> Result<(), String> {
    if !core.config.flat {
        return Err("Ladder course requires flat terrain".into());
    }
    core.spawn = [0.5, 65. + crate::locomotion::EYE, 1.1];
    core.simulation.clear_creatures();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().calendar.mode = 1;
    for x in -1..=1 {
        for z in -1..=1 {
            core.world.ensure(IVec2::new(x, z));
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
    audio: Res<'w, crate::material_audio_view::Presentation>,
}
pub fn audit(
    mut commands: Commands,
    mut state: ResMut<Audit>,
    view: View,
    mut client: ResMut<crate::client::Client>,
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
                if camera.0.translation.y > crate::locomotion::EYE + 67.5 {
                    state.descent_start = camera.0.translation.y;
                    state.phase = 1;
                }
            }
            1 => {
                input.axes = [0., 0., 1.];
                if camera.0.translation.y < crate::locomotion::EYE + 65.5 {
                    state.descent_end = camera.0.translation.y;
                    state.phase = 2;
                }
            }
            2 => {
                input.axes = [0., 0., -1.];
                if camera.0.translation.y > crate::locomotion::EYE + 69.95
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
                if (camera.0.translation.y - (70. + crate::locomotion::EYE)).abs() < 0.015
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
                if camera.0.translation.y > 70. + crate::locomotion::EYE + 0.08 {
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
                    && camera.0.translation.y < crate::locomotion::EYE + 65.05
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
    if !state.shot && state.phase == 2 && camera.0.translation.y > crate::locomotion::EYE + 68. {
        state.shot = true;
        commands
            .spawn((Screenshot::primary_window(), Shot))
            .observe(captured);
    }
    let audio = view.audio.report();
    if state.phase == 6 && view.time.elapsed_secs() - state.finished > 3. {
        std::fs::write(
            "target/ladders-native-last.json",
            serde_json::to_vec_pretty(&audio).unwrap(),
        )
        .unwrap();
        assert!(state.descent_start - state.descent_end > 1.8);
        assert!(state.max_y > crate::locomotion::EYE + 70.75);
        assert!(
            audio["recent"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["path"].as_str().unwrap().contains("/WoodenLadder/"))
        );
        assert!(
            audio["recent"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|s| s["minimum"].as_f64() == Some(4.)
                    && s["queued_volume"].as_f64() == Some(1.5)
                    && s["volume"].as_f64() == Some(1.))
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
        std::fs::write("validation/ladders-world-report.json",serde_json::to_vec_pretty(&serde_json::json!({"protocol":crate::protocol::VERSION,"production_authority":true,"actions":"normal W/S walk, turn, jump and acknowledged Save only","initial_course_before_runtime":true,"render_injection":false,"sound_injection":false,"post_transfer_pose_injection":false,"max_camera_y":state.max_y,"descended":state.descent_start-state.descent_end,"top":state.top,"landed":camera.0.translation.to_array(),"audio":audio,"game_time":view.game.game_time,"save_acknowledged":true})).unwrap()).unwrap();
        state.enabled = false;
        exit.write(AppExit::Success);
    }
}
fn captured(event: On<ScreenshotCaptured>, shots: Query<(), With<Shot>>, mut state: ResMut<Audit>) {
    if shots.contains(event.entity) {
        event
            .image
            .clone()
            .try_into_dynamic()
            .unwrap()
            .save("validation/ladders-world.png")
            .unwrap();
        state.image_ready = true;
    }
}
