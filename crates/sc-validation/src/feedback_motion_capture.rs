//! Private native regression: ordinary Input/keyboard/Save and read-only views.
use sc_client::{
    Page,
    Session,
    client::Client,
};
use sc_world::protocol::{Input, Intent, Target};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};

pub fn prepare(core: &mut sc_sim::authority::Core) -> Result<(), String> {
    core.simulation.set_natural_spawning(false);
    let elapsed = core.simulation.time().elapsed;
    let season = core.simulation.time().calendar.view(elapsed).season;
    core.simulation.time_mut().weather.enabled = true;
    core.simulation
        .time_mut()
        .weather
        .manual_precipitation_start(elapsed - 20.);
    core.simulation
        .time_mut()
        .weather
        .update(elapsed, 1., season);
    let cell = IVec3::new(2, 65, 2);
    core.edit(cell, 45);
    core.add_chest(cell)?.add(0, 9, 32);
    core.save()
}
#[derive(Resource, Default)]
pub struct Capture {
    enabled: bool,
    phase: u8,
    started: Option<f64>,
    until: f64,
    pending: bool,
    frames: Vec<(f64, u64, [f32; 3])>,
    bob_frames: Vec<f32>,
    records: Vec<serde_json::Value>,
    save: Option<u64>,
}
impl Capture {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..default()
        }
    }
}
#[derive(Component)]
struct Shot(String);
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    options: Res<'w, crate::client_options_capture::Capture>,
    game: Res<'w, Session>,
    time: Res<'w, Time<Real>>,
    world: Res<'w, sc_world::terrain::Terrain>,
    rain: Res<'w, sc_render::weather_view::Presentation>,
    icons: Res<'w, sc_render::item_models::Icons>,
    images: Res<'w, Assets<Image>>,
    atlas: Res<'w, sc_render::world_texture::WorldAtlas>,
}
pub fn drive(
    mut state: ResMut<Capture>,
    view: View,
    mut client: ResMut<Client>,
    camera: Single<&Transform, With<sc_client::Player>>,
    mut keys: ResMut<crate::client_options_capture::ReplayKeys>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    if !state.enabled || !view.options.finished() {
        return;
    }
    let now = view.time.elapsed_secs_f64();
    let started = *state.started.get_or_insert(now);
    assert!(
        now - started < 45.,
        "Movement/weather capture timeout phase {}",
        state.phase
    );
    let key = |keys: &mut crate::client_options_capture::ReplayKeys, code, pressed| {
        keys.0.push((code, pressed));
    };
    client.input = Input {
        active: view.game.playing || view.game.page == Page::Craft,
        ..default()
    };
    if state.pending {
        return;
    }
    if state.phase == 7 || (state.phase == 8 && !view.game.bench.chest) {
        let cell = IVec3::new(2, 65, 2);
        let delta = cell.as_vec3() + Vec3::splat(0.5) - camera.translation;
        client.input.yaw = (-delta.x).atan2(-delta.z);
        client.input.pitch = delta.y.atan2(delta.xz().length());
        client.input.use_item = true;
        client.input.target = Some(Target {
            cell: cell.to_array(),
            value: view.world.value(cell),
            revision: client.revision(sc_world::terrain::key(cell)),
        });
        state.phase = 8;
        return;
    }
    match state.phase {
        0 => {
            state.until = now + 1.;
            state.phase = 1;
        }
        1 => {
            client.input.axes = [0., 0., 1.];
            if now >= state.until {
                client.input.axes = [0.; 3];
                state.until = now + 0.5;
                state.phase = 2;
            }
        }
        2 if now < state.until => (),
        2 | 4 | 8 => {
            if state.phase == 4 {
                key(&mut keys, KeyCode::Escape, false);
                if view.game.page != Page::Pause {
                    return;
                }
            }
            if state.phase == 8 && (!view.game.bench.chest || view.game.page != Page::Craft) {
                return;
            }
            if view.rain.vertices[0] < 10 {
                return;
            }
            let stage = match state.phase {
                2 => "playing",
                4 => "pause",
                _ => "chest",
            };
            let mut icon_sizes = Vec::new();
            for value in [9, 29] {
                let Some(handle) = view.icons.image(value) else {
                    return;
                };
                let Some(image) = view.images.get(handle.id()) else {
                    return;
                };
                let size = image.texture_descriptor.size;
                assert_eq!((size.width, size.height), (192, 192));
                icon_sizes.push([value, size.width, size.height]);
            }
            let Some(source) = sc_client::capture_output::require_option(
                &mut exit,
                "Cannot get source for feedback motion capture",
                view.images.get(view.icons.blocks.id()),
            ) else {
                return;
            };
            let Some(filtered) = sc_client::capture_output::require_option(
                &mut exit,
                "Cannot get filtered for feedback motion capture",
                view.images.get(view.atlas.image.id()),
            ) else {
                return;
            };
            assert_ne!(view.icons.blocks.id(), view.atlas.image.id());
            assert_eq!(source.texture_descriptor.mip_level_count, 1);
            assert_eq!(filtered.texture_descriptor.mip_level_count, 5);
            let path = format!("validation/motion-icons-rain-{stage}.png");
            state.records.push(serde_json::json!({"stage":stage,"page":format!("{:?}",view.game.page),
                "rain_vertices":view.rain.vertices[0],"source_mips":1,"terrain_mips":5,"icon_sizes":icon_sizes,
                "playing":view.game.playing,"chest":view.game.bench.chest,"image":path}));
            state.pending = true;
            commands
                .spawn((Screenshot::primary_window(), Shot(path)))
                .observe(captured);
        }
        3 => {
            key(&mut keys, KeyCode::Escape, true);
            state.phase = 4;
        }
        5 => {
            key(&mut keys, KeyCode::Enter, true);
            state.phase = 6;
        }
        6 => {
            key(&mut keys, KeyCode::Enter, false);
            if !view.game.playing {
                return;
            }
            state.phase = 7;
        }
        7 => {
            let cell = IVec3::new(2, 65, 2);
            let delta = cell.as_vec3() + Vec3::splat(0.5) - camera.translation;
            client.input.yaw = (-delta.x).atan2(-delta.z);
            client.input.pitch = delta.y.atan2(delta.xz().length());
            client.input.use_item = true;
            client.input.target = Some(Target {
                cell: cell.to_array(),
                value: view.world.value(cell),
                revision: client.revision(sc_world::terrain::key(cell)),
            });
            state.phase = 8;
        }
        9 => {
            let Some(save) = sc_client::capture_output::require_option(
                &mut exit,
                "Queue motion capture save",
                client.queue_tracked(Intent::Save),
            ) else {
                return;
            };
            state.save = Some(save);
            state.phase = 10;
        }
        10 => {
            let Some(sequence) = sc_client::capture_output::require_option(
                &mut exit,
                "Cannot get sequence for feedback motion capture",
                state.save,
            ) else {
                return;
            };
            if client.tracked_result(sequence) != Some(true)
                || client.snapshot_acknowledged < sequence
            {
                return;
            }
            let sub_tick = state
                .frames
                .windows(2)
                .filter(|w| {
                    w[0].1 == w[1].1
                        && Vec3::from_array(w[0].2)
                            .xz()
                            .distance_squared(Vec3::from_array(w[1].2).xz())
                            > 1e-10
                })
                .count();
            assert!(
                sub_tick >= 3,
                "Camera must move between authoritative snapshots: {sub_tick}"
            );
            if !sc_client::capture_output::json(
                &mut exit,
                "validation/motion-icons-rain.json",
                &serde_json::json!({
                    "records":state.records,"motion_frames":state.frames,"bob_offsets":state.bob_frames,"sub_tick_moving_pairs":sub_tick,
                    "ordinary_input_and_save":true,"post_runtime_core_session_camera_injection":false,
                    "physical_input_claimed":false,"saved":true,
                }),
            ) {
                return;
            }
            state.enabled = false;
            exit.write(AppExit::Success);
        }
        _ => unreachable!(),
    }
}
pub fn observe(
    mut state: ResMut<Capture>,
    time: Res<Time<Real>>,
    client: Res<Client>,
    camera: Single<(&Transform, &sc_client::Player)>,
) {
    if state.enabled && state.phase == 1 {
        state.frames.push((
            time.elapsed_secs_f64(),
            client.tick,
            camera.0.translation.to_array(),
        ));
        state.bob_frames.push(camera.1.bob.offset);
    }
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut state: ResMut<Capture>,
    rain: Res<sc_render::weather_view::Presentation>,
    visibility: Query<&Visibility>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(shot) = shots.get(event.entity) else {
        return;
    };
    if rain
        .rain_entity()
        .and_then(|entity| visibility.get(entity).ok())
        != Some(&Visibility::Visible)
    {
        sc_client::capture_output::fail(
            &mut exit,
            "Rain must remain rendered in gameplay, pause and chest screens",
        );
        return;
    }
    if !sc_client::capture_output::screenshot(&mut exit, &shot.0, &event.image) {
        return;
    }
    state.pending = false;
    state.phase += 1;
}
