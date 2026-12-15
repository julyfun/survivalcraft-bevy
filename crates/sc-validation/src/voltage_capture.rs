//! Native adapter replay: ordinary normalized inputs and read-only observations.
use sc_client::{
    Session,
    client::Client,
};
use sc_world::protocol::Intent;
use sc_ui_hud::edit_ui::{Part, State};
use bevy::{
    input::{
        ButtonState,
        mouse::{AccumulatedMouseMotion, MouseButtonInput},
    },
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::{CursorMoved, PrimaryWindow, WindowEvent},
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
    reason = "ordinary normalized input replay with read-only computed UI geometry"
)]
pub fn drive(
    mut s: ResMut<Capture>,
    game: Res<Session>,
    ready: Res<sc_render::world_ready::Bridge>,
    time: Res<Time<Real>>,
    window: Single<(Entity, &Window), With<PrimaryWindow>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut motion: ResMut<AccumulatedMouseMotion>,
    mut events: MessageWriter<WindowEvent>,
    geometry: Query<(&Part, &ComputedNode, &UiGlobalTransform)>,
) {
    if !s.enabled || s.pending {
        return;
    }
    assert!(
        time.elapsed_secs() < 240.,
        "voltage native timeout stage {} level {:?}",
        s.stage,
        game.inventory.slot(4)
    );
    if !(game.playing && ready.status().ready) {
        return;
    }
    s.frame += 1;
    let f = s.frame;
    let key = match s.stage {
        0 | 4 | 8 | 12 | 15 | 18 => Some(KeyCode::KeyG),
        14 => Some(KeyCode::Escape),
        11 => Some(KeyCode::Digit5),
        _ => None,
    };
    if let Some(key) = key {
        if f == 1 {
            keys.press(key);
        } else if f == 3 {
            keys.release(key);
        }
    }
    if s.stage == 11 && f == 1 {
        motion.delta = Vec2::new(0., -600.);
    }
    // A modal dialog must block ordinary movement, drop, number selection and dig.
    if s.stage == 1 {
        for key in [
            KeyCode::KeyW,
            KeyCode::KeyQ,
            KeyCode::Digit2,
            KeyCode::Space,
        ] {
            if f == 1 {
                keys.press(key);
            } else if f == 3 {
                keys.release(key);
            }
        }
    }
    let point = |part: Part, offset: Option<Vec2>| {
        geometry
            .iter()
            .find(|(p, n, _)| **p == part && n.size().x > 0.)
            .map(|(_, n, t)| {
                if let Some(p) = offset {
                    t.transform_point2((p - Vec2::new(160., 28.785332)) * n.size().x / 320.)
                        / window.1.scale_factor()
                } else {
                    t.translation / window.1.scale_factor()
                }
            })
    };
    let mut position = None;
    let mut button = None;
    match s.stage {
        1 => {
            if f == 1 || f == 3 {
                position = point(Part::Track, Some(Vec2::new(45., 28.)));
                button = Some((MouseButton::Left, f == 1));
            }
        }
        2 | 5 | 9 | 13 | 16 => {
            if f == 1 {
                position = point(Part::Thumb, None);
                button = Some((MouseButton::Left, true));
            }
            if f == 5 {
                let level = if s.stage == 9 || s.stage == 16 {
                    8.
                } else {
                    7.
                };
                position = point(Part::Track, Some(Vec2::new(15. + 290. * level / 15., 28.)));
            }
            if f == 7 {
                button = Some((MouseButton::Left, false));
            }
        }
        3 | 6 | 10 | 17 | 19 => {
            if f == 1 || f == 3 {
                position = point(if s.stage == 3 { Part::Cancel } else { Part::Ok }, None);
                button = Some((MouseButton::Left, f == 1));
            }
        }
        7 if f == 1 || f == 3 => {
            button = Some((MouseButton::Right, f == 1));
        }
        _ => {}
    }
    if let Some(position) = position {
        events.write(WindowEvent::CursorMoved(CursorMoved {
            window: window.0,
            position,
            delta: None,
        }));
    }
    if let Some((button, pressed)) = button {
        if pressed {
            mouse.press(button);
        } else {
            mouse.release(button);
        }
        events.write(WindowEvent::MouseButtonInput(MouseButtonInput {
            window: window.0,
            button,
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
    reason = "read-only UI, replica and save-barrier observation"
)]
pub fn observe(
    mut c: Commands,
    mut s: ResMut<Capture>,
    ui: Res<State>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    world: Res<sc_world::terrain::Terrain>,
    ready: Res<sc_render::world_ready::Bridge>,
    lights: Query<&PointLight, With<sc_render::lamp_view::Light>>,
    geometry: Query<(&Part, &ComputedNode, &UiGlobalTransform)>,
    locale: Res<sc_i18n::i18n::I18n>,
    window: Single<&Window, With<PrimaryWindow>>,
) {
    if !s.enabled || s.pending || s.frame < 12 || !ready.status().ready {
        return;
    }
    let switch = world.value(IVec3::new(0, 65, 0));
    let level = sc_electric::electricity::voltage_level(switch);
    let intensity = sc_electric::electricity::intensity(world.value(IVec3::new(3, 65, 0)));
    let expected_ui = match s.stage {
        0 | 1 | 4 | 12 | 15 => Some(15),
        2 | 5 | 8 | 13 => Some(7),
        9 | 16 | 18 => Some(8),
        _ => None,
    };
    if ui.level() != expected_ui {
        return;
    }
    let expected_world = if s.stage < 6 {
        15
    } else if s.stage < 10 {
        7
    } else {
        8
    };
    if level != expected_world || intensity != if s.stage >= 10 { 1 } else { 0 } {
        return;
    }
    if s.stage >= 11 && (game.selected != 4 || client.input.pitch <= 0.) {
        return;
    }
    let item = game.inventory.slot(4);
    if s.stage < 17
        && (item.value != 138
            || item.count
                != if game.survival {
                    8
                } else {
                    sc_world::creative::COUNT
                })
    {
        return;
    }
    if s.stage >= 17
        && (item.value != sc_electric::electricity::set_voltage(138, 8)
            || item.count
                != if game.survival {
                    1
                } else {
                    sc_world::creative::COUNT
                })
    {
        return;
    }
    if ui.open() {
        assert_eq!(client.input.axes, [0.; 3]);
        assert!(!client.input.dig && !client.input.use_item && !client.input.aim);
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
        "voltage-editor-native-{}-{}-dpi{}-{stage}.png",
        if game.survival {
            "Survival"
        } else {
            "Creative"
        },
        locale.code(),
        window.scale_factor()
    );
    let ui_rects:serde_json::Map<String,serde_json::Value>=geometry.iter().filter(|(_,n,..)|n.size().x > 0.).map(|(part,n,t)| {
        let name=match part {Part::Frame=>"frame",Part::Track=>"track",Part::Thumb=>"thumb",Part::Ok=>"ok",Part::Cancel=>"cancel",Part::Title=>"title",Part::Value=>"value",Part::Rail=>"rail",Part::Minus=>"minus",Part::Plus=>"plus"};
        (name.into(),serde_json::json!({"min":(t.translation-n.size()/2.).to_array(),"max":(t.translation+n.size()/2.).to_array()}))
    }).collect();
    let snapshot = s.snapshot;
    s.states.push(serde_json::json!({"stage":stage,"tick":client.tick,"snapshot_after_save":snapshot,"ui_level":ui.level(),"ui_rects":ui_rects,"switch":switch,"switch_level":level,"lamp_intensity":intensity,"point_lights":lights.iter().count(),"item":item,"inventory":game.inventory,"render":ready.status(),"image":file}));
    s.pending = true;
    c.spawn((Screenshot::primary_window(), Shot(file)))
        .observe(captured);
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut state: ResMut<Capture>,
    game: Res<Session>,
    locale: Res<sc_i18n::i18n::I18n>,
    mut exit: MessageWriter<AppExit>,
    window: Single<&Window, With<PrimaryWindow>>,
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
    if state.stage == 20 {
        if !sc_client::capture_output::json(
            &mut exit,
            format!(
                "validation/voltage-editor-native-{}-{}-dpi{}.json",
                if game.survival {
                    "Survival"
                } else {
                    "Creative"
                },
                locale.code(),
                window.scale_factor()
            ),
            &serde_json::json!({"states":state.states,"normal_input_adapter":true,"synthetic_keyboard_and_accumulated_mouse_motion":true,"physical_input_claimed":false,"post_runtime_authority_or_camera_writes":false}),
        ) {
            return;
        }
        state.enabled = false;
        exit.write(AppExit::Success);
    }
}
