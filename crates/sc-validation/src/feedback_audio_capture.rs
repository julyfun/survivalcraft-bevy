//! Private stationary mining through normal Input/Save. Observe every actual
//! AudioSink, including sounds outside the material queue; no post-transfer poses.
use sc_client::{
    Session,
    client::Client,
};
use sc_world::protocol::{Input, Intent, Target};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
#[derive(serde::Serialize)]
struct Sink {
    path: Option<String>,
    volume: f32,
    speed: f32,
    game_time: f64,
}
#[derive(Resource, Default)]
pub struct Capture {
    kind: Option<u16>,
    phase: u8,
    start: Option<f64>,
    first_id: u64,
    broken: f64,
    shot: bool,
    ready: bool,
    sequence: Option<u64>,
    seen: std::collections::BTreeMap<Entity, usize>,
    sinks: Vec<Sink>,
}
impl Capture {
    pub fn new(kind: Option<u16>) -> Self {
        Self { kind, ..default() }
    }
}
#[derive(Component)]
struct Shot;
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    game: Res<'w, Session>,
    time: Res<'w, Time<Real>>,
    world: Res<'w, sc_world::terrain::Terrain>,
    material: Res<'w, sc_render::material_audio_view::Presentation>,
    assets: Res<'w, AssetServer>,
}
pub fn drive(
    mut state: ResMut<Capture>,
    view: View,
    mut client: ResMut<Client>,
    mut commands: Commands,
    sinks: Query<(Entity, &AudioPlayer, &AudioSink)>,
    camera: Single<&Transform, With<sc_client::Player>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(kind) = state.kind else {
        return;
    };
    let View {
        game,
        time,
        world,
        material,
        assets,
    } = view;
    assert!(
        time.elapsed_secs() < 80.,
        "Mining audio timeout for {kind} phase {}",
        state.phase
    );
    if !client.connected || !game.playing || time.elapsed_secs() < 4. {
        return;
    }
    let cell = IVec3::new(0, 66, 1);
    let value = world.value(cell);
    if state.start.is_none() {
        if value & 1023 != u32::from(kind) {
            return;
        }
        state.first_id = material.recent().back().map_or(1, |r| r.id + 1);
        state.start = Some(game.game_time);
    }
    for (entity, player, sink) in &sinks {
        let volume = sink.volume().to_linear();
        if let Some(&index) = state.seen.get(&entity) {
            let sample = &mut state.sinks[index];
            sample.volume = sample.volume.max(volume);
        } else {
            let index = state.sinks.len();
            state.seen.insert(entity, index);
            state.sinks.push(Sink {
                path: assets
                    .get_path(player.0.id())
                    .map(|p| p.path().to_string_lossy().into_owned()),
                volume,
                speed: sink.speed(),
                game_time: game.game_time,
            });
        }
    }
    client.input = Input {
        active: true,
        dig: state.phase == 0,
        target: (value & 1023 == u32::from(kind)).then(|| Target {
            cell: cell.to_array(),
            value,
            revision: client.revision(sc_world::terrain::key(cell)),
        }),
        yaw: 0.,
        pitch: 0.,
        ..default()
    };
    if state.phase == 0 && value == 0 {
        state.phase = 1;
        state.broken = time.elapsed_secs_f64();
    }
    if state.phase == 1 && time.elapsed_secs_f64() > state.broken + 2. {
        assert!(material.played > 0);
        if !state.shot {
            state.shot = true;
            commands
                .spawn((Screenshot::primary_window(), Shot))
                .observe(captured);
        }
        if state.ready {
            let Some(sequence) = sc_client::capture_output::require_option(
                &mut exit,
                "Cannot queue the mining audio capture save",
                client.queue_tracked(Intent::Save),
            ) else {
                return;
            };
            state.sequence = Some(sequence);
            state.phase = 2;
        }
    }
    if state.phase == 2 {
        let Some(sequence) = sc_client::capture_output::require_option(
            &mut exit,
            "Cannot get sequence for feedback audio capture",
            state.sequence,
        ) else {
            return;
        };
        if client.tracked_result(sequence) != Some(true) || client.snapshot_acknowledged < sequence
        {
            return;
        }
        if !sc_client::capture_output::json(
            &mut exit,
            format!("validation/feedback-mining-audio-{kind}.json"),
            &serde_json::json!({
                "block":kind,"first_material_id":state.first_id,"mining_started":state.start,"final":material.report(),"actual_sinks":state.sinks,
                "camera":camera.translation.to_array(),"metabolism":game.metabolism,"save_acknowledged":true,"default_sound_volume":sc_audio::sound_settings::DEFAULT_VOLUME,
                "post_runtime_core_session_camera_or_sound_injection":false,"physical_input_claimed":false,
                "scope":"One stationary private block, ordinary mining and Save, every actual AudioSink observed. No speaker waveform recording."
            }),
        ) {
            return;
        }
        state.kind = None;
        exit.write(AppExit::Success);
    }
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<(), With<Shot>>,
    mut state: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
) {
    if !shots.contains(event.entity) {
        return;
    }
    let Some(kind) = state.kind else {
        return;
    };
    if !sc_client::capture_output::screenshot(
        &mut exit,
        format!("validation/feedback-mining-audio-{kind}.png"),
        &event.image,
    ) {
        return;
    }
    state.ready = true;
}
