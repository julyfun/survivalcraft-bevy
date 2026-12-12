//! Ordinary mining course and capture driver; no post-transfer world or pose setters.
use sc_client::{
    Player,
    Session,
};
use sc_sim::authority::Core;
use sc_world::protocol::{Input, Intent, Target};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
pub fn prepare_course(core: &mut Core) -> Result<(), String> {
    if !core.simulation.flat() {
        return Err("Fragment course requires flat terrain".into());
    }
    core.simulation
        .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 4.5]);
    core.simulation.clear_creatures();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().calendar.mode = 1;
    for x in -2..=2 {
        for z in -2..=2 {
            core.simulation.terrain_mut().ensure(IVec2::new(x, z));
        }
    }
    core.edit(IVec3::new(0, 66, 1), 15);
    core.edit(IVec3::new(2, 66, 1), 21 | (17 << 14));
    core.edit(IVec3::new(-2, 66, 1), 256 | (10 << 14));
    Ok(())
}
#[derive(Resource, Default)]
pub struct Audit {
    enabled: bool,
    pending: bool,
    phase: u8,
    submitted: Option<serde_json::Value>,
    finished: f32,
    appeared: Option<f64>,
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
    display: Res<'w, sc_render::block_debris_view::Presentation>,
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
        view.time.elapsed_secs() < 40.,
        "Production fragment capture timed out"
    );
    if !sc_client::capture_output::scene_ready(&view.game) {
        return;
    }
    camera.1.yaw = 0.;
    camera.1.pitch = 0.;
    camera.0.rotation = Quat::from_euler(EulerRot::YXZ, 0., 0., 0.);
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
            let path = "validation/block-debris-world-report.json";
            let Some(mut saved): Option<serde_json::Value> =
                sc_client::capture_output::read_report(&mut exit, path)
            else {
                return;
            };
            saved["final"] = report;
            if !sc_client::capture_output::json(&mut exit, path, &saved) {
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
    if view.display.received > 0 && state.appeared.is_none() {
        state.appeared = Some(view.game.game_time);
    }
    if !state.pending
        && state
            .appeared
            .is_some_and(|t| view.game.game_time - t > 0.2)
        && view.display.active_particles() > 20
        && view.world.value(target) == 0
    {
        let display = view.display.report();
        state.submitted = Some(
            serde_json::json!({"clock":view.game.game_time,"display":display,"target_removed":true,"camera":camera.0.translation.to_array(),"direction":camera.0.forward().to_array()}),
        );
        state.pending = true;
        commands
            .spawn((Screenshot::primary_window(), Shot))
            .observe(captured);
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
        "Cannot decode block debris ui screenshot",
        event.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save block debris ui screenshot",
        image.save("validation/block-debris-world.png"),
    )
    .is_none()
    {
        return;
    }
    if !sc_client::capture_output::json(
        &mut exit,
        "validation/block-debris-world-report.json",
        &serde_json::json!({"production_authority":true,"render_injection":false,"post_transfer_position_injection":false,"actions":"normal look and dig Input; initial course state before Runtime ownership","submission":state.submitted,"capture":view.display.report(),"size":[image.width(),image.height()]}),
    ) {
        return;
    }
    state.phase = 1;
    state.pending = false;
    state.finished = view.time.elapsed_secs();
}
