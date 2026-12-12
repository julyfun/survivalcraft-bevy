//! Normal protocol input driver and native screenshots. No pose/world/render overrides.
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
    partial_pending: bool,
    partial_captured: bool,
    pending: bool,
    phase: u8,
    completed_at: Option<f64>,
    finished: f32,
    submitted: Option<serde_json::Value>,
    gates: Vec<serde_json::Value>,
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
struct PartialShot;
#[derive(Component)]
struct CompleteShot;
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w, 's> {
    game: Res<'w, Session>,
    time: Res<'w, Time<Real>>,
    world: Res<'w, sc_world::terrain::Terrain>,
    display: Res<'w, sc_render::block_debris_view::Presentation>,
    hand: Query<'w, 's, &'static Transform, (With<sc_render::first_person::Hand>, Without<Player>)>,
    cracks: Query<'w, 's, &'static Visibility, With<sc_render::first_person::DiggingCracks>>,
}
fn pose(view: &View, exit: &mut MessageWriter<AppExit>) -> Option<serde_json::Value> {
    let hand =
        sc_client::capture_output::require_result(exit, "Read the miner hand", view.hand.single())?;
    let cracks =
        sc_client::capture_output::require_result(exit, "Read the miner cracks", view.cracks.single())?;
    Some(
        serde_json::json!({"clock":view.game.game_time,"poking":view.game.poking,"dig_time":view.game.dig_time,"cracks_visible":*cracks!=Visibility::Hidden,"mining":view.game.mining.map(|(p,n)|(p.to_array(),n)),"hand_translation":hand.translation.to_array(),"hand_rotation":hand.rotation.to_array(),"display":view.display.report()}),
    )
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
        "Production miner capture timed out"
    );
    if !sc_client::capture_output::scene_ready(&view.game) {
        return;
    }
    camera.1.yaw = 0.;
    camera.1.pitch = 0.;
    camera.0.rotation = Quat::IDENTITY;
    client.input = Input {
        active: true,
        yaw: 0.,
        pitch: 0.,
        ..Default::default()
    };
    if state.phase > 0 {
        if view.time.elapsed_secs() - state.finished > 5. {
            let report = view.display.report();
            assert_eq!(report["active_particles"], 0);
            assert_eq!(report["systems"], 0);
            assert_eq!(view.display.partial_hits, 12);
            assert_eq!(view.display.partial_particles, 204);
            assert_eq!(view.display.completed_breaks, 1);
            assert_eq!(view.display.completed_particles, 50);
            assert_eq!(view.game.poking, 0.);
            assert!(state.partial_captured);
            let path = "validation/miner-world-report.json";
            let Some(mut data): Option<serde_json::Value> =
                sc_client::capture_output::read_report(&mut exit, path)
            else {
                return;
            };
            let Some(pose) = pose(&view, &mut exit) else {
                return;
            };
            data["final"] = pose;
            data["crack_visibility_samples"] =
                serde_json::Value::Array(std::mem::take(&mut state.gates));
            if !sc_client::capture_output::json(&mut exit, path, &data) {
                return;
            }
            client.queue(Intent::Save);
            exit.write(AppExit::Success);
            state.enabled = false;
        }
        return;
    }
    let target = IVec3::new(0, 66, 1);
    let value = view.world.value(target);
    if view.time.elapsed_secs() > 4. && value & 1023 == 15 {
        client.input.dig = true;
        client.input.target = Some(Target {
            cell: target.to_array(),
            value,
            revision: client.revision(sc_world::terrain::key(target)),
        });
    }
    if !state.partial_pending
        && !state.partial_captured
        && view.display.partial_hits > 0
        && value & 1023 == 15
        && view.game.poking > 0.5
        && view.game.poking < 0.9
    {
        state.partial_pending = true;
        commands
            .spawn((Screenshot::primary_window(), PartialShot))
            .observe(partial_captured);
    }
    if view.display.completed_breaks == 1 && state.completed_at.is_none() {
        state.completed_at = Some(view.game.game_time);
    }
    if !state.pending
        && state
            .completed_at
            .is_some_and(|t| view.game.game_time - t > 0.2)
        && value == 0
        && view.display.active_particles() > 20
    {
        let Some(pose) = pose(&view, &mut exit) else {
            return;
        };
        state.pending = true;
        state.submitted = Some(
            serde_json::json!({"pose":pose,"camera":camera.0.translation.to_array(),"direction":camera.0.forward().to_array(),"target_removed":true}),
        );
        commands
            .spawn((Screenshot::primary_window(), CompleteShot))
            .observe(completed_captured);
    }
}
/// Observe actual ECS presentation after FirstPerson's deferred visibility writes.
pub fn observe_gate(
    mut state: ResMut<Audit>,
    game: Res<Session>,
    cracks: Single<&Visibility, With<sc_render::first_person::DiggingCracks>>,
) {
    if !state.enabled {
        return;
    }
    let Some((_, progress)) = game.mining else {
        return;
    };
    if state
        .gates
        .last()
        .is_none_or(|s| s["clock"].as_f64() != Some(game.game_time))
    {
        state.gates.push(serde_json::json!({"clock":game.game_time,"dig_time":game.dig_time,"progress":progress,"visible":**cracks!=Visibility::Hidden}));
    }
}
fn partial_captured(
    event: On<ScreenshotCaptured>,
    shots: Query<(), With<PartialShot>>,
    mut state: ResMut<Audit>,
    view: View,
    mut exit: MessageWriter<AppExit>,
) {
    if !shots.contains(event.entity) {
        return;
    }
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode miner ui screenshot",
        event.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save miner ui screenshot",
        image.save("validation/miner-partial.png"),
    )
    .is_none()
    {
        return;
    }
    let Some(mut report) = pose(&view, &mut exit) else {
        return;
    };
    report["production_authority"] = serde_json::json!(true);
    report["render_injection"] = serde_json::json!(false);
    report["target_still_present"] =
        serde_json::json!(view.world.value(IVec3::new(0, 66, 1)) & 1023 == 15);
    if !sc_client::capture_output::json(&mut exit, "validation/miner-partial-report.json", &report) {
        return;
    }
    state.partial_captured = true;
    state.partial_pending = false;
}
fn completed_captured(
    event: On<ScreenshotCaptured>,
    shots: Query<(), With<CompleteShot>>,
    mut state: ResMut<Audit>,
    view: View,
    mut exit: MessageWriter<AppExit>,
) {
    if !shots.contains(event.entity) {
        return;
    }
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode miner ui screenshot",
        event.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save miner ui screenshot",
        image.save("validation/miner-world.png"),
    )
    .is_none()
    {
        return;
    }
    let Some(pose) = pose(&view, &mut exit) else {
        return;
    };
    if !sc_client::capture_output::json(
        &mut exit,
        "validation/miner-world-report.json",
        &serde_json::json!({"production_authority":true,"render_injection":false,"post_transfer_position_injection":false,"actions":"normal Input/Save; initial course state before Runtime ownership","scope":"Original miner phase and first-person poke increment, not full first-person animation or original GPU pixels","submission":state.submitted,"capture":pose,"size":[image.width(),image.height()]}),
    ) {
        return;
    }
    state.phase = 1;
    state.pending = false;
    state.finished = view.time.elapsed_secs();
}
