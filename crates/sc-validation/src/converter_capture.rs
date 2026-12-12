//! Ordinary native mouse/keyboard replay. Authority, camera and replicas are read only.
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
    walk_stopped: Option<u32>,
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
const INPUTS: [[i32; 3]; 4] = [[0, 67, 1], [1, 66, 1], [0, 65, 1], [-1, 66, 1]];
const LAMPS: [[i32; 3]; 4] = [[0, 67, -1], [-1, 66, -1], [0, 65, -1], [1, 66, -1]];
fn mask(stage: usize) -> u8 {
    match stage {
        0..=15 => (stage ^ (stage >> 1)) as u8,
        16 => 0,
        17 => 1,
        18 => 3,
        19 => 7,
        20..=22 => 15,
        _ => unreachable!(),
    }
}
fn target(stage: usize) -> Vec3 {
    if stage >= 21 {
        return Vec3::new(0.5, 66.5, -0.025);
    }
    let index = if stage == 0 {
        0
    } else {
        (mask(stage) ^ mask(stage - 1)).trailing_zeros() as usize
    };
    IVec3::from_array(INPUTS[index]).as_vec3() + Vec3::new(0.5, 0.5, 0.025)
}
#[expect(
    clippy::too_many_arguments,
    reason = "ordinary controls, read-only camera and world readiness"
)]
pub fn drive(
    mut s: ResMut<Capture>,
    game: Res<Session>,
    ready: Res<sc_render::world_ready::Bridge>,
    time: Res<Time<Real>>,
    window: Single<Entity, With<PrimaryWindow>>,
    camera: Single<(&Transform, &sc_client::player::Player)>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut motion: ResMut<AccumulatedMouseMotion>,
    mut events: MessageWriter<WindowEvent>,
) {
    if !s.enabled || s.pending {
        return;
    }
    assert!(
        time.elapsed_secs() < 300.,
        "converter native timeout stage {}",
        s.stage
    );
    if !game.playing || (!ready.status().ready && s.stage != 21) {
        return;
    }
    s.frame += 1;
    let walking = s.stage == 21 && s.walk_stopped.is_none();
    let mut aim_now = s.frame == 1;
    if walking {
        if camera.0.translation.z > -3. {
            keys.press(KeyCode::KeyW);
        } else {
            keys.release(KeyCode::KeyW);
            s.walk_stopped = Some(s.frame);
            aim_now = true;
        }
    }
    if aim_now {
        let (yaw, pitch) = if walking && s.walk_stopped.is_none() {
            (0., 0.)
        } else {
            let d = target(s.stage) - camera.0.translation;
            ((-d.x).atan2(-d.z), (d.y / d.length()).asin())
        };
        let yaw_delta = (yaw - camera.1.yaw + std::f32::consts::PI)
            .rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        motion.delta =
            Vec2::new(-yaw_delta, -(pitch - camera.1.pitch)) / (0.002 * game.sensitivity);
    }
    if s.stage > 0 && s.stage != 21 && matches!(s.frame, 8 | 10) {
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
    reason = "read-only state and save/snapshot barriers"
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
    camera: Single<&Transform, With<sc_client::player::Player>>,
) {
    if !s.enabled || s.pending || s.frame < 30 || !ready.status().ready {
        return;
    }
    if s.stage == 21 && s.walk_stopped.is_none_or(|f| s.frame < f + 30) {
        return;
    }
    let levels = LAMPS.map(|p| sc_electric::electricity::intensity(world.value(IVec3::from_array(p))));
    let expected = std::array::from_fn(|i| if mask(s.stage) & (1 << i) != 0 { 15 } else { 0 });
    if levels != expected {
        return;
    }
    let words = [
        IVec3::new(0, 66, 1),
        IVec3::new(0, 66, -1),
        IVec3::new(0, 66, 0),
    ]
    .map(|p| world.value(p));
    if words[1] >> 14 & 3 != u32::from(s.stage == 22) {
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
        "converters-native-{}-{}-dpi{}-{stage}.png",
        if game.survival {
            "Survival"
        } else {
            "Creative"
        },
        locale.code(),
        window.scale_factor()
    );
    s.states.push(serde_json::json!({"stage":stage,"mask":mask(stage),"levels":levels,"tick":client.tick,"snapshot_after_save":snapshot,"words":words,"camera_position":camera.translation.to_array(),"target":client.input.target,"inventory":game.inventory,"render":ready.status(),"image":file}));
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
    if s.stage == 23 {
        if !sc_client::capture_output::json(
            &mut exit,
            format!(
                "validation/converters-native-{}-{}-dpi{}.json",
                if game.survival {
                    "Survival"
                } else {
                    "Creative"
                },
                locale.code(),
                window.scale_factor()
            ),
            &serde_json::json!({"states":s.states,"normal_input_adapter":true,"physical_input_claimed":false,"post_runtime_authority_or_camera_writes":false,"normal_walk_to_other_side":true}),
        ) {
            return;
        }
        s.enabled = false;
        exit.write(AppExit::Success);
    }
}
