//! Native circuit replay through ordinary desktop mouse input.
//! Camera, replica, terrain and inventory are observed only.
use sc_client::{
    Session,
    client::Client,
};
use sc_world::protocol::Intent;
use bevy::{
    input::{
        ButtonState,
        mouse::{AccumulatedMouseMotion, MouseButtonInput},
    },
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::{PrimaryWindow, WindowEvent},
};
#[derive(Resource, Default)]
pub struct Capture {
    enabled: bool,
    stage: usize,
    frame: u32,
    pending: bool,
    saved: Option<u64>,
    snapshot: Option<u64>,
    states: Vec<serde_json::Value>,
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
fn step(stage: usize) -> ([i32; 3], [u8; 3]) {
    let (x, z, levels) = match stage {
        0 => (0, 0, [13, 0, 0]),
        1 => (1, 0, [15, 0, 0]),
        2 => (1, 0, [0, 15, 0]),
        3 => (-1, 0, [15, 15, 0]),
        4 => (-1, 0, [13, 0, 0]),
        5 => (5, 0, [13, 0, 0]),
        6 => (6, 2, [13, 0, 15]),
        7 => (7, 0, [13, 0, 15]),
        8 => (6, 2, [13, 0, 15]),
        9 => (6, 2, [13, 0, 0]),
        10 => (7, 0, [13, 0, 0]),
        11 => (6, 2, [13, 0, 0]),
        12 => (6, 2, [13, 0, 15]),
        13 => (6, 2, [13, 0, 15]),
        14 => (5, 0, [13, 0, 15]),
        15 => (0, 0, [0, 0, 15]),
        16 => (6, 0, [0, 0, 0]),
        _ => unreachable!(),
    };
    ([x, 65, z], levels)
}
#[expect(
    clippy::too_many_arguments,
    reason = "ordinary input replay and read-only camera"
)]
pub fn drive(
    mut s: ResMut<Capture>,
    game: Res<Session>,
    ready: Res<sc_render::world_ready::Bridge>,
    time: Res<Time<Real>>,
    window: Single<Entity, With<PrimaryWindow>>,
    camera: Single<(&Transform, &sc_client::player::Player)>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut motion: ResMut<AccumulatedMouseMotion>,
    mut events: MessageWriter<WindowEvent>,
) {
    if !s.enabled || s.pending {
        return;
    }
    assert!(
        time.elapsed_secs() < 220.,
        "stateful native timeout stage {}",
        s.stage
    );
    if !(game.playing && ready.status().ready) {
        return;
    }
    s.frame += 1;
    if s.frame == 1 {
        let p = step(s.stage).0;
        let height = if s.stage == 0 || s.stage >= 15 {
            0.025
        } else {
            0.1
        };
        let d = IVec3::from_array(p).as_vec3() + Vec3::new(0.5, height, 0.5) - camera.0.translation;
        let yaw = (-d.x).atan2(-d.z);
        let pitch = (d.y / d.length()).asin();
        let delta = (yaw - camera.1.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        motion.delta = Vec2::new(-delta, -(pitch - camera.1.pitch)) / (0.002 * game.sensitivity);
    }
    if s.stage > 0 && matches!(s.frame, 8 | 10) {
        let pressed = s.frame == 8;
        if pressed {
            mouse.press(MouseButton::Right);
        } else {
            mouse.release(MouseButton::Right);
        }
        events.write(WindowEvent::MouseButtonInput(MouseButtonInput {
            window: *window,
            button: MouseButton::Right,
            state: if pressed {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
        }));
    }
}
#[expect(
    clippy::too_many_arguments,
    reason = "read-only replicas, rendering and save/snapshot barriers"
)]
pub fn observe(
    mut commands: Commands,
    mut s: ResMut<Capture>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    world: Res<sc_world::terrain::Terrain>,
    ready: Res<sc_render::world_ready::Bridge>,
    locale: Res<sc_i18n::i18n::I18n>,
    window: Single<&Window, With<PrimaryWindow>>,
) {
    if !s.enabled || s.pending || s.frame < 30 || !ready.status().ready {
        return;
    }
    let levels = [
        IVec3::new(0, 65, -2),
        IVec3::new(0, 65, 2),
        IVec3::new(6, 65, -2),
    ]
    .map(|p| sc_electric::electricity::intensity(world.value(p)));
    if levels != step(s.stage).1 {
        return;
    }
    if let Some(saved) = s.saved {
        if client.saves_received <= saved {
            return;
        }
    } else {
        s.saved = Some(client.saves_received);
        client.queue(Intent::Save);
        return;
    }
    if let Some(tick) = s.snapshot {
        if client.tick <= tick {
            return;
        }
    } else {
        s.snapshot = Some(client.tick);
        return;
    }
    let stage = s.stage;
    let snapshot = s.snapshot;
    let file = format!(
        "stateful-electric-native-{}-{}-dpi{}-{stage}.png",
        if game.survival {
            "Survival"
        } else {
            "Creative"
        },
        locale.code(),
        window.scale_factor()
    );
    let values = [IVec3::new(0, 65, 0), IVec3::new(6, 65, 0)].map(|p| world.value(p));
    s.states.push(serde_json::json!({"stage":stage,"tick":client.tick,"snapshot_after_save":snapshot,"levels":levels,"values":values,"target":client.input.target,"inventory":game.inventory,"render":ready.status(),"image":file}));
    s.pending = true;
    commands
        .spawn((Screenshot::primary_window(), Shot(file)))
        .observe(captured);
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut s: ResMut<Capture>,
    game: Res<Session>,
    locale: Res<sc_i18n::i18n::I18n>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(captured_shot) = shots.get(event.entity) else {
        sc_client::capture_output::fail(&mut exit, "Screenshot destination is missing");
        return;
    };
    if !sc_client::capture_output::screenshot(
        &mut exit,
        format!("validation/{}", captured_shot.0),
        &event.image,
    ) {
        return;
    }
    s.pending = false;
    s.stage += 1;
    s.frame = 0;
    s.saved = None;
    s.snapshot = None;
    if s.stage == 17 {
        if !sc_client::capture_output::json(
            &mut exit,
            format!(
                "validation/stateful-electric-native-{}-{}-dpi{}.json",
                if game.survival {
                    "Survival"
                } else {
                    "Creative"
                },
                locale.code(),
                window.scale_factor()
            ),
            &serde_json::json!({"states":s.states,"normal_input_adapter":true,"physical_input_claimed":false,"post_runtime_authority_or_camera_writes":false}),
        ) {
            return;
        }
        s.enabled = false;
        exit.write(AppExit::Success);
    }
}
