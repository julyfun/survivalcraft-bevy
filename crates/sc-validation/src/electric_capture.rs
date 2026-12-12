//! Functional native smoke test through ordinary normalized mouse input.
//! Read-only client/terrain observations; no authority or camera mutations.
use sc_client::{
    Session,
    client::Client,
};
use sc_world::protocol::Intent;
use bevy::{
    input::{ButtonState, mouse::MouseButtonInput},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::{PrimaryWindow, WindowEvent},
};
#[derive(Resource, Default)]
pub struct Capture {
    pub enabled: bool,
    inverted: bool,
    stage: usize,
    frame: u32,
    pending: bool,
    saved: Option<u64>,
    snapshot: Option<u64>,
    states: Vec<serde_json::Value>,
}
impl Capture {
    pub fn new(enabled: bool, inverted: bool) -> Self {
        Self {
            enabled,
            inverted,
            ..default()
        }
    }
}
#[derive(Component)]
struct Shot(String);
pub fn drive(
    mut state: ResMut<Capture>,
    game: Res<Session>,
    ready: Res<sc_render::world_ready::Bridge>,
    time: Res<Time<Real>>,
    window: Single<Entity, With<PrimaryWindow>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut events: MessageWriter<WindowEvent>,
) {
    if !state.enabled || state.pending {
        return;
    }
    assert!(
        time.elapsed_secs() < 120.,
        "electricity native timeout at stage {}",
        state.stage
    );
    if !(game.playing && ready.status().ready) {
        return;
    }
    state.frame += 1;
    if state.stage > 0 && matches!(state.frame, 1 | 3) {
        let pressed = state.frame == 1;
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
pub fn observe(
    mut commands: Commands,
    mut state: ResMut<Capture>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    world: Res<sc_world::terrain::Terrain>,
    ready: Res<sc_render::world_ready::Bridge>,
    lights: Query<&PointLight, With<sc_render::lamp_view::Light>>,
) {
    if !state.enabled || state.pending || state.frame < 20 || !ready.status().ready {
        return;
    }
    let bulb = world.value(IVec3::new(3, 65, 0));
    let level = sc_electric::electricity::intensity(bulb);
    let lit = (state.stage == 1) ^ state.inverted;
    if level != if lit { 15 } else { 0 } || (lights.iter().count() > 0) != lit {
        return;
    }
    if let Some(saved) = state.saved {
        if client.saves_received <= saved {
            return;
        }
    } else {
        state.saved = Some(client.saves_received);
        client.queue(Intent::Save);
        return;
    }
    if let Some(tick) = state.snapshot {
        if client.tick <= tick {
            return;
        }
    } else {
        state.snapshot = Some(client.tick);
        return;
    }
    let stage = state.stage;
    let prefix = if state.inverted {
        "logic-gates"
    } else {
        "electricity"
    };
    let file = format!(
        "{prefix}-native-{}-{stage}.png",
        if game.survival {
            "Survival"
        } else {
            "Creative"
        }
    );
    let snapshot = state.snapshot;
    state.states.push(serde_json::json!({"stage":stage,"tick":client.tick,"snapshot_after_save":snapshot,"bulb":bulb,"intensity":level,"point_lights":lights.iter().count(),"target":client.input.target,"inventory":game.inventory,"render":ready.status(),"image":file}));
    state.pending = true;
    commands
        .spawn((Screenshot::primary_window(), Shot(file)))
        .observe(captured);
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut state: ResMut<Capture>,
    game: Res<Session>,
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
    state.pending = false;
    state.stage += 1;
    state.frame = 0;
    state.saved = None;
    state.snapshot = None;
    if state.stage == 3 {
        let prefix = if state.inverted {
            "logic-gates"
        } else {
            "electricity"
        };
        if !sc_client::capture_output::json(
            &mut exit,
            format!(
                "validation/{prefix}-native-{}.json",
                if game.survival {
                    "Survival"
                } else {
                    "Creative"
                }
            ),
            &serde_json::json!({"states":state.states,"normal_mouse_adapter":true,"physical_input_claimed":false,"post_runtime_authority_or_camera_writes":false}),
        ) {
            return;
        }
        state.enabled = false;
        exit.write(AppExit::Success);
    }
}
