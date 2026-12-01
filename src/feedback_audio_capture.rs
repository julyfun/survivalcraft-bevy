//! Private stationary mining through normal Input/Save. Observe every actual
//! AudioSink, including sounds outside the material queue; no post-transfer poses.
use crate::{
    Session,
    client::Client,
    protocol::{Input, Intent, Target},
};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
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
    sinks: Vec<serde_json::Value>,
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
    world: Res<'w, crate::terrain::Terrain>,
    material: Res<'w, crate::material_audio_view::Presentation>,
    assets: Res<'w, AssetServer>,
}
pub fn drive(
    mut state: ResMut<Capture>,
    view: View,
    mut client: ResMut<Client>,
    mut commands: Commands,
    sinks: Query<(Entity, &AudioPlayer, &AudioSink)>,
    camera: Single<&Transform, With<crate::Player>>,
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
        let report = material.report();
        state.first_id = report["recent"]
            .as_array()
            .unwrap()
            .last()
            .map_or(1, |r| r["id"].as_u64().unwrap() + 1);
        state.start = Some(game.game_time);
    }
    for (entity, player, sink) in &sinks {
        let volume = sink.volume().to_linear();
        if let Some(&index) = state.seen.get(&entity) {
            let peak = state.sinks[index]["volume"].as_f64().unwrap() as f32;
            state.sinks[index]["volume"] = serde_json::json!(peak.max(volume));
        } else {
            let index = state.sinks.len();
            state.seen.insert(entity, index);
            state.sinks.push(serde_json::json!({"path":assets.get_path(player.0.id()).map(|p|p.path().to_string_lossy().into_owned()),
                "volume":volume,"speed":sink.speed(),"game_time":game.game_time}));
        }
    }
    client.input = Input {
        active: true,
        dig: state.phase == 0,
        target: (value & 1023 == u32::from(kind)).then(|| Target {
            cell: cell.to_array(),
            value,
            revision: client.revision(crate::terrain::key(cell)),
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
        let report = material.report();
        assert!(report["played"].as_u64().unwrap() > 0);
        if !state.shot {
            state.shot = true;
            commands
                .spawn((Screenshot::primary_window(), Shot))
                .observe(captured);
        }
        if state.ready {
            state.sequence = Some(client.queue_tracked(Intent::Save).unwrap());
            state.phase = 2;
        }
    }
    if state.phase == 2 {
        let sequence = state.sequence.unwrap();
        if client.tracked_result(sequence) != Some(true) || client.snapshot_acknowledged < sequence
        {
            return;
        }
        std::fs::write(format!("validation/feedback-mining-audio-{kind}.json"),serde_json::to_vec_pretty(&serde_json::json!({
            "block":kind,"first_material_id":state.first_id,"mining_started":state.start,"final":material.report(),"actual_sinks":state.sinks,
            "camera":camera.translation.to_array(),"metabolism":game.metabolism,"save_acknowledged":true,"default_sound_volume":crate::sound_settings::DEFAULT_VOLUME,
            "post_runtime_core_session_camera_or_sound_injection":false,"physical_input_claimed":false,
            "scope":"One stationary private block, ordinary mining and Save, every actual AudioSink observed. No speaker waveform recording."
        })).unwrap()).unwrap();
        state.kind = None;
        exit.write(AppExit::Success);
    }
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<(), With<Shot>>,
    mut state: ResMut<Capture>,
) {
    if !shots.contains(event.entity) {
        return;
    }
    let Some(kind) = state.kind else {
        return;
    };
    event
        .image
        .clone()
        .try_into_dynamic()
        .unwrap()
        .save(format!("validation/feedback-mining-audio-{kind}.png"))
        .unwrap();
    state.ready = true;
}
