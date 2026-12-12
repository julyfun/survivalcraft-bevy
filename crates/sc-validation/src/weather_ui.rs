//! Isolated weather integration course and native captures.
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
pub fn prepare_course(
    core: &mut sc_sim::authority::Core,
    year: f32,
    mode: u8,
) -> Result<(), String> {
    crate::calendar_ui::prepare_course(core, year, mode)?;
    core.simulation
        .reset_weather_blast_effects(core.simulation.seed())?;
    drop(core.simulation.take_explosion_terrain_changes());
    for x in -4..=18 {
        for z in -4..=14 {
            for y in 65..=76 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    for x in 5..=9 {
        for z in 2..=8 {
            core.edit(IVec3::new(x, 69, z), 3);
        }
    }
    for (x, z) in [(5, 2), (9, 2), (5, 8), (9, 8)] {
        for y in 65..69 {
            core.edit(IVec3::new(x, y, z), 9);
        }
    }
    for (x, z) in [(-2, 1), (7, 4)] {
        core.edit(IVec3::new(x, 64, z), 3);
        core.edit(IVec3::new(x, 65, z), 209 | (15 << 14));
    }
    core.simulation
        .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 6.5]);
    let course_spawn = core.simulation.spawn_point();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |a| {
            a.view.position = course_spawn;
            a.view.yaw = 0.;
            a.view.pitch = -0.12;
            a.body = None;
        })?;
    }
    let elapsed = core.simulation.time().elapsed;
    let season = core.simulation.time().calendar.view(elapsed).season;
    core.simulation.time_mut().weather = sc_world::weather::State::new(core.simulation.seed());
    core.simulation
        .time_mut()
        .weather
        .manual_precipitation_start(elapsed - 1.);
    core.simulation
        .time_mut()
        .weather
        .update(elapsed, 1., season);
    core.simulation.terrain_mut().weather = core.simulation.time().weather.view();
    core.save()
}
#[derive(Resource, Default)]
pub struct Audit {
    enabled: bool,
    effects: bool,
    pending: bool,
    phase: u8,
    roof_until: f64,
    finish: Option<f64>,
}
impl Audit {
    pub fn new(enabled: bool, effects: bool) -> Self {
        Self {
            enabled,
            effects,
            ..default()
        }
    }
}
#[derive(Component)]
struct Shot(bool);
pub fn audit(
    mut commands: Commands,
    mut audit: ResMut<Audit>,
    time: Res<Time<Real>>,
    view: AuditView,
    mut client: ResMut<sc_client::client::Client>,
    mut exit: MessageWriter<AppExit>,
    camera: Single<&Transform, With<sc_client::Player>>,
) {
    let AuditView {
        game,
        display,
        effects,
    } = view;
    if !audit.enabled {
        return;
    }
    client.input.active = true;
    client.input.axes = [0.; 3];
    client.input.yaw = if audit.effects { 0.5 } else { 0. };
    client.input.pitch = if audit.effects { -0.35 } else { -0.12 };
    if audit.effects && audit.phase == 1 {
        if camera.translation.x < 13.3 {
            client.input.axes = [0.5_f32.cos(), 0., 0.5_f32.sin()];
        } else {
            audit.phase = 2;
            audit.roof_until = time.elapsed_secs_f64() + 2.2;
        }
    }
    let impacts_ready = !audit.effects
        || effects
            .pools
            .iter()
            .any(|p| p.particles.iter().any(|p| p.active && p.billboard == 2));
    if !audit.pending
        && game.elapsed > 308.25
        && display.vertices.iter().sum::<usize>() > 30
        && impacts_ready
    {
        audit.pending = true;
        commands
            .spawn((Screenshot::primary_window(), Shot(false)))
            .observe(captured);
    }
    if audit.effects
        && audit.phase == 2
        && time.elapsed_secs_f64() >= audit.roof_until
        && display.sound.volume < 0.7
    {
        audit.phase = 3;
        commands
            .spawn((Screenshot::primary_window(), Shot(true)))
            .observe(captured);
    }
    if audit.finish.is_some_and(|t| time.elapsed_secs_f64() > t) {
        exit.write(AppExit::Success);
        audit.enabled = false;
    }
    assert!(time.elapsed_secs_f64() < 60., "Weather capture timed out");
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct AuditView<'w> {
    game: Res<'w, sc_client::Session>,
    display: Res<'w, sc_render::weather_view::Presentation>,
    effects: Res<'w, sc_render::weather_splash_view::Presentation>,
}
#[derive(bevy::ecs::system::SystemParam)]
struct CaptureState<'w, 's> {
    shots: Query<'w, 's, &'static Shot>,
    game: Res<'w, sc_client::Session>,
    world: Res<'w, sc_world::terrain::Terrain>,
    display: Res<'w, sc_render::weather_view::Presentation>,
    effects: Res<'w, sc_render::weather_splash_view::Presentation>,
    sound: Query<'w, 's, &'static AudioSink, With<sc_render::weather_view::RainLoop>>,
    camera: Single<'w, 's, &'static Transform, With<sc_client::Player>>,
}
fn captured(
    capture: On<ScreenshotCaptured>,
    state: CaptureState,
    mut audit: ResMut<Audit>,
    time: Res<Time<Real>>,
    mut client: ResMut<sc_client::client::Client>,
    diagnostics: sc_render::world_fog_view::Diagnostics,
    mut exit: MessageWriter<AppExit>,
) {
    let CaptureState {
        shots,
        game,
        world,
        display,
        effects,
        sound,
        camera,
    } = state;
    let Ok(shot) = shots.get(capture.entity) else {
        return;
    };
    let stem = format!(
        "validation/weather-{}-{}{}",
        if audit.effects {
            "effects-native"
        } else {
            "native"
        },
        game.environment.season,
        if shot.0 { "-roof" } else { "" }
    );
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode weather ui screenshot",
        capture.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save weather ui screenshot",
        image.save(format!("{stem}.png")),
    )
    .is_none()
    {
        return;
    }
    let sinks: Vec<_> = sound
        .iter()
        .map(|s| serde_json::json!({"volume":s.volume().to_linear(),"paused":s.is_paused()}))
        .collect();
    let camera_shaft = sc_world::weather::column(
        &world,
        camera.translation.x.floor() as i32,
        camera.translation.z.floor() as i32,
    );
    let report = serde_json::json!({"world_materials":diagnostics.report(client.creatures.len()),"production_authority":true,"native_gpu_capture":true,"weather":game.weather,"environment":game.environment,"elapsed":game.elapsed,"vitals":game.vitals,"presentation":display.report(),"impacts":effects.report(),"audio_sinks":sinks,"camera":camera.translation.to_array(),"camera_shaft":camera_shaft,"ordinary_input_roof_route":shot.0,"open_campfire":world.value(IVec3::new(-2,65,1)),"roof_campfire":world.value(IVec3::new(7,65,4)),"open_shaft":sc_world::weather::column(&world,0,6),"roof_shaft":sc_world::weather::column(&world,7,6)});
    if !sc_client::capture_output::json(&mut exit, format!("{stem}.json"), &report) {
        return;
    }
    client.queue(sc_world::protocol::Intent::Save);
    if audit.effects && !shot.0 {
        audit.phase = 1;
    } else {
        audit.finish = Some(time.elapsed_secs_f64() + 0.8);
    }
}
