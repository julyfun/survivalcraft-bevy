//! Isolated seasonal climate course; presentation uses ordinary authority snapshots.
use sc_client::{
    Session,
    client::Client,
};
use sc_sim::authority::Core;
use sc_world::{
    calendar,
    terrain::Terrain,
};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};

pub fn prepare_course(core: &mut Core, year: f32, mode: u8) -> Result<(), String> {
    crate::movement_parity::prepare_course(core);
    if core.simulation.player_count() == 0 {
        let (id, _) = core.join("Calendar owner".into(), None)?;
        core.disconnect(id);
        core.local_owner = Some(id);
    }
    for x in -4..=18 {
        for z in -4..=14 {
            core.edit(IVec3::new(x, 64, z), 8);
            for y in 65..=76 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    // The same raw climate and foliage data in every run isolate the seasonal
    // temperature curve. Deciduous phenology is a separate, unfinished behavior.
    for (x, leaf) in [(-2, 12), (1, 13), (4, 14), (7, 225), (10, 263)] {
        for y in 65..=67 {
            core.edit(IVec3::new(x, y, -1), 9);
        }
        for dx in -1..=1 {
            for dz in -1..=1 {
                core.edit(IVec3::new(x + dx, 68, -1 + dz), leaf);
            }
        }
        core.edit(IVec3::new(x, 69, -1), leaf);
    }
    for x in -3..=-1 {
        for z in 1..=3 {
            core.edit(IVec3::new(x, 64, z), 18 | (16 << 14));
        }
    }
    core.edit(IVec3::new(3, 65, -1), 3);
    core.edit(IVec3::new(3, 65, 0), 120);
    for chunk in core.simulation.terrain_mut().chunks.values_mut() {
        chunk.climate.fill((12, 12));
    }
    core.simulation
        .set_spawn_point([3.5, 65. + sc_world::locomotion::EYE, 6.5]);
    let course_spawn = core.simulation.spawn_point();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |actor| {
            actor.view.position = course_spawn;
            actor.view.yaw = 0.;
            actor.view.pitch = -0.12;
            actor.body = None;
            actor.view.inventory = sc_world::inventory::Inventory::default();
            actor.view.inventory.add_slot(0, 9, 8);
            actor.view.selected = 0;
        })?;
    }
    core.simulation.time_mut().calendar = calendar::State {
        year,
        mode,
        ..Default::default()
    };
    core.simulation.time_mut().calendar.reload();
    let environment = core
        .simulation
        .time()
        .calendar
        .view(core.simulation.time().elapsed);
    core.simulation.terrain_mut().set_environment(environment);
    core.update_meters();
    core.save()
}

#[derive(Resource, Default)]
pub struct Audit {
    enabled: bool,
    pending: bool,
    captured: bool,
    finish_at: f64,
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
struct CalendarShot;
pub fn audit(
    mut commands: Commands,
    mut audit: ResMut<Audit>,
    time: Res<Time<Real>>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    world: Res<Terrain>,
    mut exit: MessageWriter<AppExit>,
) {
    if !audit.enabled {
        return;
    }
    client.input.active = true;
    client.input.axes = [0.; 3];
    client.input.jump = false;
    client.input.yaw = 0.;
    client.input.pitch = -0.12;
    if !audit.pending
        && time.elapsed_secs_f64() > 4.
        // A single original gauge polls every four simulation seconds. Wait
        // beyond that boundary to observe its ordinary periodic recalculation.
        && game.elapsed > 304.25
        && client.thermometers.iter().any(|m| m.cell == [3, 65, 0])
        && world.chunks.len() >= 40
        && !world
            .dirty
            .iter()
            .chain(&world.meshing)
            .any(|k| k.abs().max_element() <= 1)
    {
        audit.pending = true;
        commands
            .spawn((Screenshot::primary_window(), CalendarShot))
            .observe(captured);
    }
    if audit.captured && time.elapsed_secs_f64() > audit.finish_at {
        exit.write(AppExit::Success);
        audit.enabled = false;
    }
    assert!(time.elapsed_secs_f64() < 60., "Calendar capture timed out");
}
#[derive(bevy::ecs::system::SystemParam)]
struct CaptureState<'w, 's> {
    shots: Query<'w, 's, &'static CalendarShot>,
    game: Res<'w, Session>,
    world: Res<'w, Terrain>,
    camera: Single<'w, 's, (&'static Transform, &'static DistanceFog), With<sc_client::Player>>,
    ambient: Res<'w, GlobalAmbientLight>,
}
fn captured(
    capture: On<ScreenshotCaptured>,
    state: CaptureState,
    mut audit: ResMut<Audit>,
    time: Res<Time<Real>>,
    mut client: ResMut<Client>,
    mut exit: MessageWriter<AppExit>,
) {
    if state.shots.get(capture.entity).is_err() {
        return;
    }
    let game = &state.game;
    let stem = format!(
        "validation/calendar-native-{}-{}",
        game.environment.season, game.environment.mode
    );
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode calendar ui screenshot",
        capture.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save calendar ui screenshot",
        image.save(format!("{stem}.png")),
    )
    .is_none()
    {
        return;
    }
    let expected = sc_world::thermal::calculate(
        &sc_world::thermal::TerrainWorld {
            world: &state.world,
            time: game.elapsed,
        },
        IVec3::new(3, 65, 0),
        0.,
        0.,
    );
    let colors: Vec<_> = [8, 12, 13, 14, 225, 263, 18].into_iter().map(|id| {
        serde_json::json!({"id":id,"linear":state.world.tint_at(IVec3::new(3,64,3),id,true)})
    }).collect();
    let report = serde_json::json!({
        "native_gpu_capture":true, "production_authority":true,
        "environment":game.environment, "replica_environment_matches":game.environment==state.world.environment,
        "elapsed":game.elapsed, "body_vitals":game.vitals,
        "thermometers":client.thermometers, "expected_gauge":expected.environment.round_ties_even() as i32,
        "ambient_brightness":state.ambient.brightness,
        "camera":state.camera.0.translation.to_array(), "tints":colors,
        "window_pixels":[image.width(),image.height()],
    });
    if !sc_client::capture_output::json(&mut exit, format!("{stem}.json"), &report) {
        return;
    }
    client.queue(sc_world::protocol::Intent::Save);
    audit.captured = true;
    audit.finish_at = time.elapsed_secs_f64() + 0.8;
}
