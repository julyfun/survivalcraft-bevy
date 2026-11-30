//! Private native acceptance: initial scene before Runtime, ordinary keyboard/picking thereafter.
use crate::{Page, Session, client::Client, protocol::Intent};
use bevy::{
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
        mouse::MouseButtonInput,
    },
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::{CursorMoved, PrimaryWindow, WindowEvent},
};

#[derive(Resource, Default)]
pub struct Capture {
    enabled: bool,
    phase: u8,
    frames: u32,
    pending: bool,
    sequence: u64,
    accepted: bool,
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
struct Shot(&'static str);

pub fn prepare(core: &mut crate::authority::Core) -> Result<(), String> {
    crate::hotbar_capture::prepare(core)?;
    let actor = core.players.get_mut(&core.local_owner.unwrap()).unwrap();
    actor
        .view
        .inventory
        .slots
        .fill(crate::inventory::Slot::default());
    actor.view.selected = 0;
    // The normal server must collect this original-valued drop; no replica slot injection.
    core.pickables
        .add(9, 3, [0.5, 65.75, 0.5], Some([0.; 3]), None, -1.);
    core.save()
}

type Target<'w, 's> = Query<
    'w,
    's,
    (
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
    ),
    With<crate::survival_hud::InventoryButton>,
>;
#[allow(clippy::too_many_arguments)]
pub fn drive(
    mut state: ResMut<Capture>,
    time: Res<Time<Real>>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    mut commands: Commands,
    window: Single<(Entity, &Window), With<PrimaryWindow>>,
    targets: Target,
    mut events: MessageWriter<WindowEvent>,
    mut keys: MessageWriter<KeyboardInput>,
    icons: Res<crate::item_models::Icons>,
    mut exit: MessageWriter<AppExit>,
) {
    if !state.enabled {
        return;
    }
    assert!(
        time.elapsed_secs() < 55.,
        "HUD feedback capture timeout phase {}",
        state.phase
    );
    if state.pending || time.elapsed_secs() < 4. {
        return;
    }
    state.frames += 1;
    if state.frames < 8 {
        return;
    }
    let key = |keys: &mut MessageWriter<KeyboardInput>, code, pressed| {
        keys.write(KeyboardInput {
            window: window.0,
            key_code: code,
            logical_key: Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified),
            text: None,
            state: if pressed {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
            repeat: false,
        });
    };
    let shot = |commands: &mut Commands, name| {
        commands
            .spawn((Screenshot::primary_window(), Shot(name)))
            .observe(captured);
    };
    match state.phase {
        0 => {
            if game.inventory.item(0) != Some(9) || icons.image(9).is_none() {
                return;
            }
            assert!(game.playing);
            shot(&mut commands, "hotbar");
            state.pending = true;
        }
        1 => key(&mut keys, KeyCode::AltLeft, true),
        2 | 6 => {
            let (_, transform, _) = targets
                .iter()
                .find(|(n, _, v)| v.get() && n.size().min_element() > 1.)
                .expect("Visible inventory entry");
            events.write(WindowEvent::CursorMoved(CursorMoved {
                window: window.0,
                position: transform.translation / window.1.scale_factor(),
                delta: None,
            }));
        }
        3 | 7 | 4 | 8 => {
            events.write(WindowEvent::MouseButtonInput(MouseButtonInput {
                window: window.0,
                button: MouseButton::Left,
                state: if state.phase == 3 || state.phase == 7 {
                    ButtonState::Pressed
                } else {
                    ButtonState::Released
                },
            }));
        }
        5 => {
            assert_eq!(game.page, Page::Craft);
            assert!(!game.playing);
            if game.survival {
                assert_eq!(game.crafting.size, 2);
            }
            shot(&mut commands, "inventory");
            state.pending = true;
        }
        9 => {
            assert!(game.playing, "Same HUD button closes inventory");
            key(&mut keys, KeyCode::AltLeft, false);
            state.sequence = client
                .queue_tracked(Intent::Save)
                .expect("Save queue available");
        }
        10 => {
            state.accepted |= client.tracked_result(state.sequence) == Some(true);
            if !state.accepted || client.snapshot_acknowledged < state.sequence {
                return;
            }
            shot(&mut commands, "returned");
            state.pending = true;
        }
        11 => {
            state.enabled = false;
            exit.write(AppExit::Success);
        }
        _ => unreachable!(),
    }
    if !state.pending {
        state.phase += 1;
    }
    state.frames = 0;
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut state: ResMut<Capture>,
    game: Res<Session>,
) {
    let Ok(shot) = shots.get(event.entity) else {
        return;
    };
    let name = format!(
        "validation/hud-feedback-{}-{}",
        if game.survival {
            "survival"
        } else {
            "creative"
        },
        shot.0
    );
    event
        .image
        .clone()
        .try_into_dynamic()
        .unwrap()
        .save(format!("{name}.png"))
        .unwrap();
    std::fs::write(format!("{name}.json"),serde_json::to_string_pretty(&serde_json::json!({
        "inventory":game.inventory,"page":format!("{:?}",game.page),"playing":game.playing,
        "health":game.health,"food":game.food,"image":format!("{name}.png"),
        "normal_keyboard_and_picking":true,"physical_input_claimed":false,"original_pixel_parity":false
    })).unwrap()).unwrap();
    state.pending = false;
    state.phase += 1;
    state.frames = 0;
}
