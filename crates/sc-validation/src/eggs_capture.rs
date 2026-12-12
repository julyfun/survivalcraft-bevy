//! Native ordinary mouse/keyboard adapter. Running authority and camera are read only.
use sc_client::{
    Session,
    client::Client,
};
use sc_world::protocol::Intent;
use bevy::{
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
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
    reason = "ordinary keyboard/mouse replay and read-only state"
)]
pub fn drive(
    mut s: ResMut<Capture>,
    game: Res<Session>,
    client: Res<Client>,
    ready: Res<sc_render::world_ready::Bridge>,
    time: Res<Time<Real>>,
    window: Single<Entity, With<PrimaryWindow>>,
    camera: Single<(&Transform, &sc_client::player::Player)>,
    mut motion: ResMut<AccumulatedMouseMotion>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut keyboard: MessageWriter<KeyboardInput>,
    mut events: MessageWriter<WindowEvent>,
) {
    if !s.enabled || s.pending {
        return;
    }
    assert!(
        time.elapsed_secs() < 180.,
        "Egg native timeout stage {} frame {}",
        s.stage,
        s.frame
    );
    if !game.playing || !ready.status().ready {
        return;
    }
    s.frame += 1;
    let f = s.frame;
    if s.stage == 5 && (f == 1 || f == 3) {
        let pressed = f == 1;
        if pressed {
            keys.press(KeyCode::Digit2);
        } else {
            keys.release(KeyCode::Digit2);
        }
        keyboard.write(KeyboardInput {
            window: *window,
            key_code: KeyCode::Digit2,
            logical_key: Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified),
            text: None,
            state: if pressed {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
            repeat: false,
        });
    }
    let right = if (s.stage == 1 && f == 1) || (s.stage == 5 && f == 6) {
        Some(true)
    } else if matches!(s.stage, 2 | 6) && f == 1 {
        Some(false)
    } else {
        None
    };
    if let Some(pressed) = right {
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
    let laid = sc_world::eggs::laid_value(35);
    let has = game.inventory.counts().get(&laid).copied().unwrap_or(0) > 0;
    let target = if s.stage == 4 && !has {
        client
            .pickables
            .iter()
            .find(|p| p.value == laid && !p.removed)
            .map(|p| Vec3::from_array(p.position))
    } else if s.stage == 3 {
        client
            .creatures
            .iter()
            .find(|c| c.id == crate::eggs_course::BIRD)
            .map(|p| Vec3::from_array(p.position) + Vec3::Y * 0.7)
    } else {
        None
    };
    if s.stage == 4 && !has && target.is_some() {
        keys.press(KeyCode::KeyW);
    } else {
        keys.release(KeyCode::KeyW);
    }
    let (yaw, pitch) = if let Some(target) = target {
        let d = target - camera.0.translation;
        ((-d.x).atan2(-d.z), (d.y / d.length()).asin())
    } else {
        (0., -0.35)
    };
    let delta = (yaw - camera.1.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
        - std::f32::consts::PI;
    motion.delta = Vec2::new(-delta, -(pitch - camera.1.pitch)) / (0.002 * game.sensitivity);
}
#[expect(
    clippy::too_many_arguments,
    reason = "read-only evidence, save acknowledgements and GPU capture"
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
    if !s.enabled || s.pending || s.frame < 8 || !ready.status().ready {
        return;
    }
    let laid = sc_world::eggs::laid_value(35);
    let attacks = client.ranged.as_ref().map_or(0, |a| a.attacks);
    let complete = match s.stage {
        0 => {
            client.creatures.len() == 1
                && client
                    .pickables
                    .iter()
                    .any(|p| p.value == laid && !p.removed)
        }
        1 => client.aim.is_some(),
        2 => attacks == 1 && client.creatures.len() == 2 && client.projectiles.is_empty(),
        3 => client
            .pickables
            .iter()
            .any(|p| p.value == laid && !p.removed),
        4 => game.inventory.counts().get(&laid).copied().unwrap_or(0) > 0,
        5 => game.selected == 1 && client.aim.as_ref().is_some_and(|a| a.slot == 1),
        6 => attacks == 2 && client.creatures.len() == 2 && client.projectiles.is_empty(),
        _ => false,
    };
    if !complete {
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
    let file = format!(
        "eggs-native-{}-{}-dpi{}-{stage}.png",
        if game.survival {
            "Survival"
        } else {
            "Creative"
        },
        locale.code(),
        window.scale_factor()
    );
    let snapshot = s.snapshot;
    s.states.push(serde_json::json!({"stage":stage,"tick":client.tick,"snapshot_after_save":snapshot,"camera_position":camera.translation.to_array(),"selected":game.selected,"inventory":game.inventory,"aim":client.aim,"ranged":client.ranged,"creatures":client.creatures,"pickables":client.pickables,"projectiles":client.projectiles,"render":ready.status(),"image":file}));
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
    if s.stage == 7 {
        if !sc_client::capture_output::json(
            &mut exit,
            format!(
                "validation/eggs-native-{}-{}-dpi{}.json",
                if game.survival {
                    "Survival"
                } else {
                    "Creative"
                },
                locale.code(),
                window.scale_factor()
            ),
            &serde_json::json!({"states":s.states,"normal_input_adapter":true,"ordinary_mouse_aim_throw_and_walk":true,"physical_input_claimed":false,"post_runtime_authority_or_camera_writes":false}),
        ) {
            return;
        }
        s.enabled = false;
        exit.write(AppExit::Success);
    }
}
