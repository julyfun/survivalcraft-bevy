//! A fresh initial world and a normal client-input audit; never mutates Runtime/Core.
use sc_client::{
    Player,
    Session,
};
use sc_sim::authority::Core;
use sc_world::protocol::{Input, Intent};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
pub fn prepare_course(core: &mut Core) -> Result<(), String> {
    if !core.simulation.flat() {
        return Err("Level course requires flat terrain".into());
    }
    core.simulation
        .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 0.5]);
    core.simulation.clear_creatures();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().calendar.mode = 1;
    core.simulation.set_naked_spawn(false);
    for x in -1..=1 {
        for z in -1..=1 {
            core.simulation.terrain_mut().ensure(IVec2::new(x, z));
        }
    }
    for x in -8..=18 {
        for z in -8..=14 {
            core.edit(IVec3::new(x, 64, z), 3);
        }
    }
    for x in 2..=12 {
        for z in 0..=2 {
            core.edit(IVec3::new(x, 65, z), 3);
        }
    }
    // An ordinary raycast/mining target for independent server probes.
    core.edit(IVec3::new(0, 66, -2), 15);
    Ok(())
}
#[derive(Resource, Default)]
pub struct Audit {
    enabled: bool,
    phase: u8,
    shoe_peak: f32,
    bare_peak: f32,
    blocked: f32,
    finished: f32,
    image_ready: bool,
    saves: u64,
    changes: u8,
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
    let p = camera.0.translation;
    let base = 65. + sc_world::locomotion::EYE;
    assert!(
        now < 60.,
        "Level native input route timed out phase {} at {p:?}",
        state.phase
    );
    let mut input = Input {
        active: true,
        yaw: -std::f32::consts::FRAC_PI_2,
        pitch: -0.12,
        ..default()
    };
    if now > 4. {
        match state.phase {
            0 => {
                assert_eq!(view.game.clothes.movement, 1.2);
                state.phase = 1;
            }
            1 => {
                input.jump = true;
                if p.y > base + 0.1 {
                    state.phase = 2;
                    state.finished = now;
                }
            }
            2 => {
                state.shoe_peak = state.shoe_peak.max(p.y);
                if now - state.finished > 1.2 && (p.y - base).abs() < 0.01 {
                    client.queue(Intent::ClothingMove {
                        from: 51,
                        to: 16,
                        source: view.game.clothes.slot(3),
                        target: view.game.inventory.slot(16),
                        single: false,
                        split: false,
                    });
                    state.phase = 3;
                }
            }
            3 => {
                if view.game.clothes.movement == 1. && view.game.inventory.slot(16).count == 1 {
                    state.changes += 1;
                    state.phase = 4;
                }
            }
            4 => {
                input.jump = true;
                if p.y > base + 0.1 {
                    state.phase = 5;
                    state.finished = now;
                }
            }
            5 => {
                state.bare_peak = state.bare_peak.max(p.y);
                if now - state.finished > 1.2 && (p.y - base).abs() < 0.01 {
                    assert!(
                        state.shoe_peak - state.bare_peak > 0.08,
                        "Shoe speed factor did not increase native jump"
                    );
                    client.queue(Intent::ClothingMove {
                        from: 16,
                        to: 51,
                        source: view.game.inventory.slot(16),
                        target: view.game.clothes.slot(3),
                        single: false,
                        split: false,
                    });
                    state.phase = 6;
                }
            }
            6 => {
                if view.game.clothes.movement == 1.2 && view.game.inventory.slot(16).count == 0 {
                    state.changes += 1;
                    state.phase = 7;
                }
            }
            7 => {
                input.axes = [0., 0., -1.];
                if p.x > 1.745 {
                    assert!((p.y - base).abs() < 0.01);
                    state.blocked = now;
                    state.phase = 8;
                }
            }
            8 => {
                input.axes = [0., 0., -1.];
                assert!(
                    p.x < 1.76 && (p.y - base).abs() < 0.01,
                    "Walk bypassed one-metre wall"
                );
                if now - state.blocked > 0.5 {
                    state.phase = 9;
                }
            }
            9 => {
                input.axes = [0., 0., -1.];
                input.jump = true;
                if p.y > base + 0.1 {
                    state.phase = 10;
                    state.finished = now;
                }
            }
            10 => {
                if p.x < 3.8 {
                    input.axes = [0., 0., -1.];
                }
                if now - state.finished > 1.2 && p.x > 2.5 && (p.y - (base + 1.)).abs() < 0.015 {
                    state.phase = 11;
                    state.finished = now;
                    commands
                        .spawn((Screenshot::primary_window(), Shot))
                        .observe(captured);
                }
            }
            11 => {
                if now - state.finished > 0.5 {
                    // Pause through normal Input before Save so the acknowledged
                    // replica and the final on-exit save cannot drift by coasting.
                    input.active = false;
                    client.queue(Intent::Input(input.clone()));
                    state.saves = client.saves_received;
                    client.queue(Intent::Save);
                    state.phase = 12;
                }
            }
            12 if client.saves_received > state.saves && state.image_ready => {
                #[derive(serde::Deserialize)]
                struct MoveFrame {
                    position: [f32; 3],
                }
                #[derive(serde::Deserialize)]
                struct MoveCase {
                    name: String,
                    frames: Vec<MoveFrame>,
                }
                #[derive(serde::Deserialize)]
                struct Reference {
                    cases: Vec<MoveCase>,
                }
                let Some(source): Option<Reference> = sc_client::capture_output::require_result(
                    &mut exit,
                    "Load level movement fixture",
                    serde_json::from_reader(flate2::read::GzDecoder::new(
                        &sc_core::test_fixtures::include_fixture_bytes!("level24/movement.json.gz")[..],
                    )),
                ) else {
                    return;
                };
                let peak = |name: &str| {
                    source
                        .cases
                        .iter()
                        .find(|case| case.name == name)
                        .map(|case| {
                            case.frames
                                .iter()
                                .map(|frame| frame.position[1])
                                .fold(65., f32::max)
                                + sc_world::locomotion::EYE
                        })
                };
                let Some((expected_shoes, expected_bare)) = sc_client::capture_output::require_option(
                    &mut exit,
                    "Missing starter and bare jump cases in movement fixture",
                    peak("starter-flat-jump").zip(peak("bare-flat-jump")),
                ) else {
                    return;
                };
                assert!(
                    (state.shoe_peak - expected_shoes).abs() < 0.025
                        && (state.bare_peak - expected_bare).abs() < 0.025
                );
                let report = serde_json::json!({"protocol":sc_world::protocol::VERSION,"production_authority":true,"initial_course_before_runtime":true,"post_transfer_pose_injection":false,"render_injection":false,"actions":"ordinary Input jump/walk + ClothingMove unequip/equip + acknowledged Save","shoe_peak_camera_y":state.shoe_peak,"bare_peak_camera_y":state.bare_peak,"source_shoe_peak_camera_y":expected_shoes,"source_bare_peak_camera_y":expected_bare,"native_snapshot_peak_tolerance":0.025,"clothing_transfers":state.changes,"blocked_at_one_metre":true,"blocked_seconds":0.5,"climbed_one_metre":true,"landed":p.to_array(),"save_acknowledged":true,"original_gpu_pixel_comparison":false});
                if !sc_client::capture_output::json(
                    &mut exit,
                    "validation/level-world-report.json",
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
    if state.phase == 12 {
        input.active = false;
    }
    camera.1.yaw = input.yaw;
    camera.1.pitch = input.pitch;
    camera.0.rotation = Quat::from_euler(EulerRot::YXZ, input.yaw, input.pitch, 0.);
    client.input = input;
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<(), With<Shot>>,
    mut state: ResMut<Audit>,
    mut exit: MessageWriter<AppExit>,
) {
    if shots.contains(event.entity) {
        if !sc_client::capture_output::screenshot(&mut exit, "validation/level-world.png", &event.image)
        {
            return;
        }
        state.image_ready = true;
    }
}
