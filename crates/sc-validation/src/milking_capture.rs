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
#[expect(
    clippy::too_many_arguments,
    reason = "ordinary controls, read-only camera and world readiness"
)]
pub fn drive(
    mut s: ResMut<Capture>,
    game: Res<Session>,
    client: Res<Client>,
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
        "milking native timeout stage {}",
        s.stage
    );
    if !game.playing || !ready.status().ready {
        return;
    }
    s.frame += 1;
    {
        let Some(cow) = client.creatures.iter().find(|a| a.id == 900) else {
            return;
        };
        let d = Vec3::from_array(cow.position) + Vec3::Y * 0.9 - camera.0.translation;
        let (yaw, pitch) = ((-d.x).atan2(-d.z), (d.y / d.length()).asin());
        let yaw_delta = (yaw - camera.1.yaw + std::f32::consts::PI)
            .rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        motion.delta =
            Vec2::new(-yaw_delta, -(pitch - camera.1.pitch)) / (0.002 * game.sensitivity);
    }
    if s.stage == 3 {
        if s.frame == 2 {
            keys.press(KeyCode::Digit2);
        }
        if s.frame == 4 {
            keys.release(KeyCode::Digit2);
        }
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
    reason = "read-only state and save/snapshot barriers"
)]
pub fn observe(
    mut commands: Commands,
    mut s: ResMut<Capture>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    ready: Res<sc_render::world_ready::Bridge>,
    locale: Res<sc_i18n::i18n::I18n>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<&Transform, With<sc_client::player::Player>>,
) {
    if !s.enabled || s.pending || s.frame < 30 || !ready.status().ready {
        return;
    }
    let expected = if s.stage == 0 { 90 } else { 110 };
    if game.inventory.slot(0).value & 1023 != expected
        || (s.stage == 3 && (game.inventory.slot(1).value & 1023 != 90 || game.selected != 1))
    {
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
        "milking-native-{}-{}-dpi{}-{stage}.png",
        if game.survival {
            "Survival"
        } else {
            "Creative"
        },
        locale.code(),
        window.scale_factor()
    );
    s.states.push(serde_json::json!({"stage":stage,"tick":client.tick,"snapshot_after_save":snapshot,"camera_position":camera.translation.to_array(),"target":client.input.target,"inventory":game.inventory,"selected":game.selected,"creatures":client.creatures,"render":ready.status(),"image":file}));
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
    if s.stage == 4 {
        if !sc_client::capture_output::json(
            &mut exit,
            format!(
                "validation/milking-native-{}-{}-dpi{}.json",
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
