//! Genuine input-driven native audio acceptance. No sound or world-state injection.
use sc_client::{
    Player,
    Session,
};
use sc_world::protocol::{Input, Intent, Target};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
#[derive(Resource, Default)]
pub struct Audit {
    enabled: bool,
    phase: u8,
    finished: f32,
    shot: bool,
    image_ready: bool,
    saves: u64,
    capture: Option<serde_json::Value>,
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
    world: Res<'w, sc_world::terrain::Terrain>,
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
    assert!(
        view.time.elapsed_secs() < 45.,
        "Native material audio timed out"
    );
    camera.1.yaw = 0.;
    camera.1.pitch = 0.;
    camera.0.rotation = Quat::IDENTITY;
    client.input = Input {
        active: true,
        yaw: 0.,
        pitch: 0.,
        ..Default::default()
    };
    let target = IVec3::new(0, 66, 1);
    let value = view.world.value(target);
    if state.phase == 0 && view.time.elapsed_secs() > 4. && value & 1023 == 15 {
        client.input.dig = true;
        client.input.target = Some(Target {
            cell: target.to_array(),
            value,
            revision: client.revision(sc_world::terrain::key(target)),
        });
    }
    if !state.shot && view.sound.observed > 0 {
        state.shot = true;
        commands
            .spawn((Screenshot::primary_window(), Shot))
            .observe(captured);
    }
    if state.phase == 0 && value == 0 && view.sound.received >= 13 {
        state.phase = 1;
        state.finished = view.time.elapsed_secs();
    }
    if state.phase == 1 && view.time.elapsed_secs() - state.finished > 2. {
        assert_eq!(view.sound.received, 13);
        assert_eq!(view.sound.played, 13);
        assert_eq!(view.sound.dropped, 0);
        assert_eq!(view.sound.observed, 13);
        let report = view.sound.report();
        assert_eq!(report["pending"], 0);
        assert_eq!(report["active_sinks"], 0);
        state.saves = client.saves_received;
        client.queue(Intent::Save);
        state.phase = 2;
    }
    if state.phase == 2 && client.saves_received > state.saves && state.image_ready {
        if !sc_client::capture_output::json(
            &mut exit,
            "validation/material-audio-world-report.json",
            &serde_json::json!({"protocol":sc_world::protocol::VERSION,"production_authority":true,"sound_injection":false,"render_injection":false,"post_transfer_pose_injection":false,"actions":"normal Input and acknowledged Save only; initial course before Runtime ownership","capture":state.capture,"final":view.sound.report(),"camera":camera.0.translation.to_array(),"save_acknowledged":true,"scope":"Imported WAV and actual Bevy AudioSink volume/speed, not speaker waveform recording"}),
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
    view: View,
    mut exit: MessageWriter<AppExit>,
) {
    if !shots.contains(event.entity) {
        return;
    }
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode material audio ui screenshot",
        event.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save material audio ui screenshot",
        image.save("validation/material-audio-world.png"),
    )
    .is_none()
    {
        return;
    }
    state.capture = Some(
        serde_json::json!({"clock":view.game.game_time,"sound":view.sound.report(),"size":[image.width(),image.height()]}),
    );
    state.image_ready = true;
}
