//! Normal protocol input driver and native screenshots. No pose/world/render overrides.
use crate::{
    Player, Session,
    protocol::{Input, Intent, Target},
};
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
    world: Res<'w, crate::terrain::Terrain>,
    display: Res<'w, crate::block_debris_view::Presentation>,
    hand: Query<'w, 's, &'static Transform, (With<crate::first_person::Hand>, Without<Player>)>,
    cracks: Query<'w, 's, &'static Visibility, With<crate::first_person::DiggingCracks>>,
}
fn pose(view: &View) -> serde_json::Value {
    let hand = view.hand.single().unwrap();
    serde_json::json!({"clock":view.game.game_time,"poking":view.game.poking,"dig_time":view.game.dig_time,"cracks_visible":*view.cracks.single().unwrap()!=Visibility::Hidden,"mining":view.game.mining.map(|(p,n)|(p.to_array(),n)),"hand_translation":hand.translation.to_array(),"hand_rotation":hand.rotation.to_array(),"display":view.display.report()})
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
        view.time.elapsed_secs() < 45.,
        "Production miner capture timed out"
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
            let mut data: serde_json::Value =
                serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            data["final"] = pose(&view);
            data["crack_visibility_samples"] = serde_json::to_value(&state.gates).unwrap();
            std::fs::write(path, serde_json::to_vec_pretty(&data).unwrap()).unwrap();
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
            revision: client.revision(crate::terrain::key(target)),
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
        && view.display.report()["active_particles"].as_u64().unwrap() > 20
    {
        state.pending = true;
        state.submitted = Some(
            serde_json::json!({"pose":pose(&view),"camera":camera.0.translation.to_array(),"direction":camera.0.forward().to_array(),"target_removed":true}),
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
    cracks: Single<&Visibility, With<crate::first_person::DiggingCracks>>,
) {
    if !state.enabled || game.mining.is_none() {
        return;
    }
    if state
        .gates
        .last()
        .is_none_or(|s| s["clock"].as_f64() != Some(game.game_time))
    {
        state.gates.push(serde_json::json!({"clock":game.game_time,"dig_time":game.dig_time,"progress":game.mining.unwrap().1,"visible":**cracks!=Visibility::Hidden}));
    }
}
fn partial_captured(
    event: On<ScreenshotCaptured>,
    shots: Query<(), With<PartialShot>>,
    mut state: ResMut<Audit>,
    view: View,
) {
    if !shots.contains(event.entity) {
        return;
    }
    let image = event.image.clone().try_into_dynamic().unwrap();
    image.save("validation/miner-partial.png").unwrap();
    let mut report = pose(&view);
    report["production_authority"] = serde_json::json!(true);
    report["render_injection"] = serde_json::json!(false);
    report["target_still_present"] =
        serde_json::json!(view.world.value(IVec3::new(0, 66, 1)) & 1023 == 15);
    std::fs::write(
        "validation/miner-partial-report.json",
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    state.partial_captured = true;
    state.partial_pending = false;
}
fn completed_captured(
    event: On<ScreenshotCaptured>,
    shots: Query<(), With<CompleteShot>>,
    mut state: ResMut<Audit>,
    view: View,
) {
    if !shots.contains(event.entity) {
        return;
    }
    let image = event.image.clone().try_into_dynamic().unwrap();
    image.save("validation/miner-world.png").unwrap();
    std::fs::write("validation/miner-world-report.json",serde_json::to_vec_pretty(&serde_json::json!({"production_authority":true,"render_injection":false,"post_transfer_position_injection":false,"actions":"normal Input/Save; initial course state before Runtime ownership","scope":"Original miner phase and first-person poke increment, not full first-person animation or original GPU pixels","submission":state.submitted,"capture":pose(&view),"size":[image.width(),image.height()]})).unwrap()).unwrap();
    state.phase = 1;
    state.pending = false;
    state.finished = view.time.elapsed_secs();
}
