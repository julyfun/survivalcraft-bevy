//! Native normal-input fatigue/recovery route. Starts with the ordinary full stamina.
use sc_client::{
    Player,
    Session,
};
use sc_world::protocol::{Input, Intent};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
#[derive(Resource, Default)]
pub struct Audit {
    enabled: bool,
    phase: u8,
    started: f64,
    settle: f32,
    start_z: f32,
    tired_distance: f32,
    recovered_distance: f32,
    min_stamina: f32,
    tired_stamina: f32,
    recovered_stamina: f32,
    tired_ready: bool,
    recovered_ready: bool,
    saves: u64,
}
impl Audit {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            min_stamina: 1.,
            ..default()
        }
    }
}
#[derive(Component)]
struct Shot(bool);
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    game: Res<'w, Session>,
    time: Res<'w, Time<Real>>,
    audio: Res<'w, sc_render::metabolism_view::Presentation>,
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
    let now = view.time.elapsed_secs();
    assert!(
        now < 90.,
        "Native metabolism route timed out phase {}",
        state.phase
    );
    let mut input = Input {
        active: true,
        yaw: 0.,
        pitch: -0.12,
        ..default()
    };
    if let Some(meta) = view.game.metabolism.as_ref() {
        state.min_stamina = state.min_stamina.min(meta.stamina);
        if now > 4. {
            match state.phase {
                0 => {
                    assert_eq!(meta.stamina, 1.);
                    state.started = view.game.game_time;
                    state.phase = 1;
                }
                1 => {
                    // Normal repeated key requests. The source charges requested jumps even
                    // while airborne; no stamina, velocity or pose setter exists in this route.
                    input.jump = (view.game.game_time - state.started) % 0.15 < 0.07;
                    if meta.stamina < 0.06 {
                        input.jump = false;
                        state.phase = 2;
                        state.settle = now;
                    }
                }
                2 => {
                    if now - state.settle > 1.
                        && (camera.0.translation.y - (65. + sc_world::locomotion::EYE)).abs() < 0.015
                    {
                        assert!(
                            meta.stamina < 0.18 && meta.breath.playing && view.audio.observed > 0
                        );
                        state.tired_stamina = meta.stamina;
                        state.start_z = camera.0.translation.z;
                        state.started = view.game.game_time;
                        state.phase = 3;
                        commands
                            .spawn((Screenshot::primary_window(), Shot(false)))
                            .observe(captured);
                    }
                }
                3 => {
                    input.axes = [0., 0., 1.];
                    if view.game.game_time - state.started >= 1. {
                        state.tired_distance = camera.0.translation.z - state.start_z;
                        state.phase = 4;
                    }
                }
                4 => {
                    if meta.stamina > 0.8 {
                        assert!(!meta.breath.playing && view.audio.stopped > 0);
                        state.recovered_stamina = meta.stamina;
                        state.start_z = camera.0.translation.z;
                        state.started = view.game.game_time;
                        state.phase = 5;
                    }
                }
                5 => {
                    input.axes = [0., 0., 1.];
                    if view.game.game_time - state.started >= 1. {
                        state.recovered_distance = camera.0.translation.z - state.start_z;
                        assert!(
                            state.tired_distance > 0.5
                                && state.recovered_distance > 1.2 * state.tired_distance
                        );
                        state.phase = 6;
                        state.settle = now;
                        commands
                            .spawn((Screenshot::primary_window(), Shot(true)))
                            .observe(captured);
                    }
                }
                6 => {
                    if now - state.settle > 0.5 {
                        input.active = false;
                        client.queue(Intent::Input(input.clone()));
                        state.saves = client.saves_received;
                        client.queue(Intent::Save);
                        state.phase = 7;
                    }
                }
                7 if state.tired_ready
                    && state.recovered_ready
                    && client.saves_received > state.saves =>
                {
                    let report = serde_json::json!({"protocol":sc_world::protocol::VERSION,"production_authority":true,"initial_stamina":1.,"normal_actions":"repeated Input jump requests, backward walk, rest, backward walk, pause Input and acknowledged Save","post_transfer_state_injection":false,"render_or_sound_injection":false,"minimum_stamina":state.min_stamina,"tired_stamina":state.tired_stamina,"recovered_stamina":state.recovered_stamina,"tired_walk_distance":state.tired_distance,"recovered_walk_distance":state.recovered_distance,"landed":camera.0.translation.to_array(),"audio":{"started":view.audio.started,"stopped":view.audio.stopped,"observed_sink_frames":view.audio.observed,"last_sink":view.audio.last},"save_acknowledged":true,"original_gpu_pixel_comparison":false,"waveform_recorded":false});
                    if !sc_client::capture_output::json(
                        &mut exit,
                        "validation/metabolism-world-report.json",
                        &report,
                    ) {
                        return;
                    }
                    state.enabled = false;
                    exit.write(AppExit::Success);
                }
                _ => {}
            }
        }
    }
    if state.phase == 7 {
        input.active = false;
    }
    camera.1.yaw = input.yaw;
    camera.1.pitch = input.pitch;
    camera.0.rotation = Quat::from_euler(EulerRot::YXZ, input.yaw, input.pitch, 0.);
    client.input = input;
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut state: ResMut<Audit>,
    mut exit: MessageWriter<AppExit>,
) {
    if let Ok(shot) = shots.get(event.entity) {
        let name = if shot.0 {
            state.recovered_ready = true;
            "validation/metabolism-recovered-world.png"
        } else {
            state.tired_ready = true;
            "validation/metabolism-tired-world.png"
        };
        sc_client::capture_output::screenshot(&mut exit, name, &event.image);
    }
}
