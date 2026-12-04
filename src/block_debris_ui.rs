//! Ordinary mining course and capture driver; no post-transfer world or pose setters.
use crate::{
    Player, Session,
    authority::Core,
    protocol::{Input, Intent, Target},
};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
pub fn prepare_course(core: &mut Core) -> Result<(), String> {
    if !core.config.flat {
        return Err("Fragment course requires flat terrain".into());
    }
    core.spawn = [0.5, 65. + crate::locomotion::EYE, 4.5];
    core.simulation.clear_creatures();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().calendar.mode = 1;
    for x in -2..=2 {
        for z in -2..=2 {
            core.world.ensure(IVec2::new(x, z));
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
    world: Res<'w, crate::terrain::Terrain>,
    display: Res<'w, crate::block_debris_view::Presentation>,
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
        view.time.elapsed_secs() < 40.,
        "Production fragment capture timed out"
    );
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
            let mut saved: serde_json::Value =
                serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            saved["final"] = report;
            std::fs::write(path, serde_json::to_vec_pretty(&saved).unwrap()).unwrap();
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
    let display = view.display.report();
    if display["received"].as_u64().unwrap() > 0 && state.appeared.is_none() {
        state.appeared = Some(view.game.game_time);
    }
    if !state.pending
        && state
            .appeared
            .is_some_and(|t| view.game.game_time - t > 0.2)
        && display["active_particles"].as_u64().unwrap() > 20
        && view.world.value(target) == 0
    {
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
) {
    if !shots.contains(event.entity) {
        return;
    }
    let image = event.image.clone().try_into_dynamic().unwrap();
    image.save("validation/block-debris-world.png").unwrap();
    std::fs::write("validation/block-debris-world-report.json",serde_json::to_vec_pretty(&serde_json::json!({"production_authority":true,"render_injection":false,"post_transfer_position_injection":false,"actions":"normal look and dig Input; initial course state before Runtime ownership","submission":state.submitted,"capture":view.display.report(),"size":[image.width(),image.height()]})).unwrap()).unwrap();
    state.phase = 1;
    state.pending = false;
    state.finished = view.time.elapsed_secs();
}
