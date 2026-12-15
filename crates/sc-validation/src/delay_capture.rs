//! Ordinary normalized desktop replay; authority, camera and replicas are observed only.
use sc_client::{
    Page,
    Session,
    client::Client,
};
use sc_world::{
    electric_parameter::Kind,
    protocol::Intent,
};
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
    reason = "ordinary input replay with read-only computed geometry"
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
    ui: Res<State>,
    mut exit: MessageWriter<AppExit>,
) {
    if !s.enabled || s.pending {
        return;
    }
    assert!(
        time.elapsed_secs() < 300.,
        "delay native timeout stage {} UI {:?} level {:?}",
        s.stage,
        ui.kind(),
        ui.level()
    );
    if !((game.playing || game.page == Page::Craft) && ready.status().ready) {
        return;
    }
    s.frame += 1;
    let f = s.frame;
    let key = match s.stage {
        0 | 7 | 13 | 18 | 21 | 24 | 28 | 32 => Some(KeyCode::KeyG),
        20 | 30 => Some(KeyCode::Escape),
        17 => Some(KeyCode::Digit7),
        26 => Some(KeyCode::Digit5),
        27 | 31 => Some(KeyCode::KeyE),
        _ => None,
    };
    if let Some(key) = key {
        if f == 1 {
            keys.press(key);
        } else if f == 3 {
            keys.release(key);
        }
    }
    if s.stage == 17 && f == 1 {
        motion.delta = Vec2::new(0., -600.);
    }
    if s.stage == 3 {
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
    let point = |part: Part, fraction: Option<f32>| {
        geometry
            .iter()
            .find(|(p, n, _)| **p == part && n.size().x > 0.)
            .map(|(_, n, t)| {
                let local = fraction.map_or(Vec2::ZERO, |fraction| {
                    Vec2::new((fraction - 0.5) * n.size().x, 0.)
                });
                t.transform_point2(local) / window.1.scale_factor()
            })
    };
    let mut position = None;
    let mut button = None;
    let click = match s.stage {
        1 | 9 | 11 => Some(Part::Minus),
        2 | 5 | 10 | 19 | 22 => Some(Part::Plus),
        6 => Some(Part::Cancel),
        12 | 15 | 23 | 25 | 34 => Some(Part::Ok),
        _ => None,
    };
    if let Some(part) = click
        && (f == 1 || f == 3)
    {
        position = point(part, None);
        button = Some(f == 1);
    }
    if s.stage == 3 && (f == 1 || f == 3) {
        position = point(Part::Track, Some(0.9));
        button = Some(f == 1);
    }
    let wanted = match s.stage {
        4 | 14 => Some(255.),
        8 => Some(0.),
        29 => Some(8.),
        33 => Some(7.),
        _ => None,
    };
    if let Some(wanted) = wanted {
        if f == 1 {
            position = point(Part::Thumb, None);
            button = Some(true);
        }
        if f == 5 {
            let Some(kind) = sc_client::capture_output::require_option(
                &mut exit,
                format!("Delay capture stage {} has no open editor", s.stage),
                ui.kind(),
            ) else {
                return;
            };
            let width = if kind == Kind::Delay { 540. } else { 320. };
            position = point(
                Part::Track,
                Some((15. + (width - 30.) * wanted / f32::from(kind.maximum())) / width),
            );
        }
        if f == 7 {
            button = Some(false);
        }
    }
    if let Some(position) = position {
        events.write(WindowEvent::CursorMoved(CursorMoved {
            window: window.0,
            position,
            delta: None,
        }));
    }
    if let Some(pressed) = button {
        if pressed {
            mouse.press(MouseButton::Left);
        } else {
            mouse.release(MouseButton::Left);
        }
        events.write(WindowEvent::MouseButtonInput(MouseButtonInput {
            window: window.0,
            button: MouseButton::Left,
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
    mut c: Commands,
    mut s: ResMut<Capture>,
    ui: Res<State>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    world: Res<sc_world::terrain::Terrain>,
    ready: Res<sc_render::world_ready::Bridge>,
    geometry: Query<(&Part, &ComputedNode, &UiGlobalTransform, Option<&Text>)>,
    locale: Res<sc_i18n::i18n::I18n>,
    window: Single<&Window, With<PrimaryWindow>>,
) {
    if !s.enabled || s.pending || s.frame < 12 || !ready.status().ready {
        return;
    }
    let expected = match s.stage {
        0 | 2 | 3 | 7 => Some(20),
        1 => Some(19),
        4 | 5 | 14 => Some(255),
        8 | 9 | 11 | 13 | 18 | 21 => Some(0),
        10 | 19 | 22 | 24 => Some(1),
        28 | 32 => Some(15),
        29 => Some(8),
        33 => Some(7),
        _ => None,
    };
    if ui.level() != expected {
        return;
    }
    let expected_kind = expected.map(|_| {
        if s.stage >= 28 {
            Kind::Voltage
        } else {
            Kind::Delay
        }
    });
    if ui.kind() != expected_kind {
        return;
    }
    let gate = world.value(IVec3::new(2, 65, 0));
    let parameter = sc_electric::delay_gates::parameter(gate);
    let expected_parameter = if s.stage < 12 {
        20
    } else if s.stage < 15 {
        0
    } else {
        255
    };
    let intensity = sc_electric::electricity::intensity(world.value(IVec3::new(4, 65, 0)));
    if parameter != expected_parameter || intensity != if s.stage == 15 { 0 } else { 15 } {
        return;
    }
    let item = game.inventory.slot(6);
    let item_level = if s.stage < 23 { 0 } else { 1 };
    if item.value != sc_electric::delay_gates::set_parameter(224, item_level)
        || item.count
            != if game.survival && s.stage >= 23 {
                1
            } else if game.survival {
                8
            } else {
                sc_world::creative::COUNT
            }
    {
        return;
    }
    let battery = game.inventory.slot(4);
    let battery_level = if s.stage < 34 { 15 } else { 7 };
    if battery.value != sc_electric::electricity::set_voltage(138, battery_level)
        || battery.count
            != if game.survival && s.stage >= 34 {
                1
            } else if game.survival {
                8
            } else {
                sc_world::creative::COUNT
            }
    {
        return;
    }
    if s.stage >= 17 && client.input.pitch <= 0. {
        return;
    }
    if (17..26).contains(&s.stage) && game.selected != 6 {
        return;
    }
    if s.stage >= 26 && game.selected != 4 {
        return;
    }
    if (27..31).contains(&s.stage) {
        if game.page != Page::Craft || game.playing {
            return;
        }
    } else if !game.playing {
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
    let rects:serde_json::Map<String,serde_json::Value>=geometry.iter().filter(|(_,n,..)|n.size().x > 0.).map(|(part,n,t,text)|{
        let name=match part {Part::Frame=>"frame",Part::Track=>"track",Part::Thumb=>"thumb",Part::Ok=>"ok",Part::Cancel=>"cancel",Part::Title=>"title",Part::Value=>"value",Part::Rail=>"rail",Part::Minus=>"minus",Part::Plus=>"plus"};
        (name.into(),serde_json::json!({"min":(t.translation-n.size()/2.).to_array(),"max":(t.translation+n.size()/2.).to_array(),"text":text.map(|t|sc_i18n::i18n::without_isolation(&t.0))}))
    }).collect();
    let stage = s.stage;
    let snapshot = s.snapshot;
    let file = format!(
        "delay-gates-native-{}-{}-dpi{}-{stage}.png",
        if game.survival {
            "Survival"
        } else {
            "Creative"
        },
        locale.code(),
        window.scale_factor()
    );
    s.states.push(serde_json::json!({"stage":stage,"tick":client.tick,"snapshot_after_save":snapshot,"ui_kind":ui.kind().map(|k|format!("{k:?}")),"ui_level":ui.level(),"ui_rects":rects,"gate":gate,"parameter":parameter,"lamp_intensity":intensity,"item":item,"battery":battery,"inventory":game.inventory,"page":format!("{:?}",game.page),"playing":game.playing,"render":ready.status(),"image":file}));
    s.pending = true;
    c.spawn((Screenshot::primary_window(), Shot(file)))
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
    if s.stage == 35 {
        if !sc_client::capture_output::json(
            &mut exit,
            format!(
                "validation/delay-gates-native-{}-{}-dpi{}.json",
                if game.survival {
                    "Survival"
                } else {
                    "Creative"
                },
                locale.code(),
                window.scale_factor()
            ),
            &serde_json::json!({"states":s.states,"normal_input_adapter":true,"physical_input_claimed":false,"post_runtime_authority_or_camera_writes":false,"legacy_voltage_in_inventory_regression":true}),
        ) {
            return;
        }
        s.enabled = false;
        exit.write(AppExit::Success);
    }
}
