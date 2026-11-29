//! Desktop voltage dialog adapter. Only logical commands cross the authority boundary.
use crate::{
    Session,
    bitmap_ui::BitmapText,
    client::Client,
    protocol::{Intent, VoltageTarget},
};
use bevy::{
    input::ButtonState,
    prelude::*,
    window::{PrimaryWindow, WindowEvent},
};
use fluent_bundle::FluentArgs;

pub struct VoltageUiPlugin;
impl Plugin for VoltageUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<State>()
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (navigation, controls, update)
                    .chain()
                    .after(crate::client::receive)
                    .before(crate::vital_stats_ui::navigation)
                    .before(crate::creative_ui::input)
                    .before(crate::weapon_ui::navigation)
                    .before(crate::inventory_ui::input)
                    .before(crate::player::move_player)
                    .before(crate::input)
                    .before(crate::cursor)
                    .before(crate::bitmap_ui::update)
                    .before(crate::client::send_input),
            );
    }
}
#[derive(Clone)]
struct Draft {
    target: VoltageTarget,
    level: u8,
}
#[derive(Resource, Default)]
pub struct State {
    draft: Option<Draft>,
    pending: Option<u64>,
    cursor: Vec2,
    dragging: bool,
    pressed: Option<Part>,
    closed: bool,
}
impl State {
    pub fn open(&self) -> bool {
        self.draft.is_some()
    }
    pub fn blocks(&self) -> bool {
        self.open() || self.closed
    }
    pub fn level(&self) -> Option<u8> {
        self.draft.as_ref().map(|d| d.level)
    }
    fn close(&mut self) {
        self.draft = None;
        self.dragging = false;
        self.pressed = None;
        self.closed = true;
    }
}
#[derive(Component)]
pub struct Panel;
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Frame,
    Track,
    Thumb,
    Ok,
    Cancel,
    Title,
    Value,
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(x),
        top: Val::Px(y),
        width: Val::Px(w),
        height: Val::Px(h),
        ..default()
    }
}
fn setup(mut c: Commands) {
    c.spawn((
        Panel,
        Visibility::Hidden,
        ZIndex(50),
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.),
            height: Val::Percent(100.),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0., 0., 0., 0.35)),
    ))
    .with_children(|r| {
        r.spawn((
            Part::Frame,
            Node {
                width: Val::Px(500.),
                height: Val::Px(300.),
                ..default()
            },
        ))
        .with_children(|p| {
            p.spawn((
                crate::inventory_skin::Skin("vital-dialog"),
                crate::inventory_skin::SkinSize(Vec2::new(500., 300.)),
                Pickable::IGNORE,
            ));
            p.spawn((
                Part::Title,
                BitmapText::centered("", 32),
                TextColor(Color::WHITE),
                rect(0., 20., 500., 45.),
                Pickable::IGNORE,
            ));
            p.spawn((
                Part::Track,
                rect(40., 109.85867, 320., 57.570663),
                Pickable::IGNORE,
            ))
            .with_children(|s| {
                s.spawn((
                    rect(10., 25.785332, 300., 6.),
                    BackgroundColor(Color::srgb_u8(24, 112, 0)),
                    Pickable::IGNORE,
                ));
                s.spawn((
                    Part::Thumb,
                    rect(0., 6.285335, 30., 45.),
                    BorderColor::all(Color::srgb_u8(180, 180, 180)),
                    BackgroundColor(Color::srgb_u8(96, 96, 96)),
                    Pickable::IGNORE,
                ));
            });
            p.spawn((
                Part::Value,
                BitmapText::centered("", 18),
                TextColor(Color::WHITE),
                rect(360., 127.90001, 100., 21.488),
                Pickable::IGNORE,
            ));
            for (part, x) in [(Part::Ok, 70.), (Part::Cancel, 270.)] {
                p.spawn((part, rect(x, 225., 160., 60.), Pickable::IGNORE))
                    .with_children(|b| {
                        b.spawn((crate::inventory_skin::Skin("vital-ok"), Pickable::IGNORE));
                        b.spawn((
                            crate::i18n::Localized(if part == Part::Ok {
                                "ui-voltage-ok"
                            } else {
                                "ui-voltage-cancel"
                            }),
                            BitmapText::centered("", 24),
                            TextColor(Color::WHITE),
                            rect(0., 0., 160., 60.),
                            Pickable::IGNORE,
                        ));
                    });
            }
        });
    });
}
pub fn rejection(reason: &str, locale: &crate::i18n::I18n) -> Option<String> {
    Some(locale.text(match reason {
        "voltage:changed" => "ui-voltage-changed",
        "voltage:reach" => "ui-voltage-reach",
        "voltage:invalid" => "ui-voltage-invalid",
        _ => return None,
    }))
}
#[expect(
    clippy::too_many_arguments,
    reason = "read-only replica, modal contexts and normal desktop input"
)]
pub fn navigation(
    mut state: ResMut<State>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    world: Res<crate::terrain::Terrain>,
    catalog: Res<crate::catalog::Catalog>,
    camera: Single<&Transform, With<crate::Player>>,
    dialog: Res<crate::creative_ui::CategoryDialog>,
    stats: Res<crate::vital_stats_ui::DialogState>,
) {
    state.closed = false;
    if let Some(seq) = state.pending
        && client.tracked_result(seq).is_some()
    {
        state.pending = None;
    }
    if !client.connected
        || !game.started
        || game.health <= 0.
        || !(game.playing || matches!(game.page, crate::Page::Craft | crate::Page::Stats))
        || game.intro.is_some()
        || game.sleep.as_ref().is_some_and(|s| s.blocked())
    {
        if state.open() {
            state.close();
        }
        return;
    }
    if state.open()
        || state.pending.is_some()
        || dialog.open
        || stats.open()
        || !keys.just_pressed(KeyCode::KeyG)
    {
        return;
    }
    let hit = crate::raycast::cast(
        &world,
        camera.translation,
        *camera.forward(),
        crate::raycast::Mode::Digging,
        3.,
    )
    .filter(|h| h.distance < 3.);
    // Read-only reconstruction of snapshot body bounds. The server repeats the query.
    let bodies = client
        .others
        .iter()
        .map(|v| crate::locomotion::Body {
            position: (Vec3::from_array(v.position)
                - crate::locomotion::eye_offset(v.crouch, v.yaw))
            .to_array(),
            profile: catalog.bodies.get("Player").copied().unwrap_or_default(),
            crouch: v.crouch,
            ..default()
        })
        .chain(client.creatures.iter().map(|v| crate::locomotion::Body {
            position: v.position,
            profile: catalog.bodies.get(&v.model).copied().unwrap_or_default(),
            ..default()
        }));
    let nearest = bodies
        .filter_map(|b| {
            let (min, max) = b.bounds();
            crate::raycast::body_distance(camera.translation, *camera.forward(), min, max, 3.)
        })
        .min_by(f32::total_cmp);
    let (hit, _) = crate::raycast::select(hit, nearest);
    let target =
        if let Some(hit) = hit.filter(|h| crate::voltage_editor::editable(world.value(h.cell))) {
            keys.clear_just_pressed(KeyCode::KeyG);
            let value = world.value(hit.cell);
            if !crate::voltage_editor::supported(value) {
                return;
            }
            VoltageTarget::Block(crate::protocol::Target {
                cell: hit.cell.to_array(),
                value,
                revision: client.revision(crate::terrain::key(hit.cell)),
            })
        } else {
            let expected = game.inventory.slot(game.selected);
            if expected.count == 0 || !crate::voltage_editor::supported(expected.value) {
                return;
            }
            keys.clear_just_pressed(KeyCode::KeyG);
            VoltageTarget::Item {
                slot: game.selected as u8,
                expected,
            }
        };
    let value = match &target {
        VoltageTarget::Block(t) => t.value,
        VoltageTarget::Item { expected, .. } => expected.value,
    };
    state.draft = Some(Draft {
        target,
        level: crate::electricity::voltage_level(value),
    });
    client.input.axes = [0.; 3];
    client.input.dig = false;
    client.input.use_item = false;
    client.input.jump = false;
    client.input.aim = false;
    client.input.aim_started = false;
    client.input.cancel_aim = true;
}
#[expect(
    clippy::too_many_arguments,
    reason = "ordered native input with DPI-correct computed geometry and localized authority errors"
)]
pub fn controls(
    mut state: ResMut<State>,
    mut events: MessageReader<WindowEvent>,
    keys: Res<ButtonInput<KeyCode>>,
    window: Single<&Window, With<PrimaryWindow>>,
    geometry: Query<(&Part, &ComputedNode, &UiGlobalTransform)>,
    mut client: ResMut<Client>,
    world: Res<crate::terrain::Terrain>,
    mut game: ResMut<Session>,
    locale: Res<crate::i18n::I18n>,
    mut commands: Commands,
    assets: Res<AssetServer>,
    capture: Res<crate::CaptureWindow>,
) {
    let mut accept = false;
    let mut cancel = false;
    for e in events.read() {
        if let WindowEvent::CursorMoved(e) = e {
            state.cursor = e.position;
        }
        if !state.open() {
            continue;
        }
        let hit = |part: Part, point: Vec2| {
            geometry
                .iter()
                .find(|(p, _, _)| **p == part)
                .is_some_and(|(_, n, t)| n.contains_point(*t, point * window.scale_factor()))
        };
        if let WindowEvent::MouseButtonInput(e) = e
            && e.button == MouseButton::Left
        {
            if e.state == ButtonState::Pressed {
                state.dragging = hit(Part::Thumb, state.cursor);
                state.pressed = [Part::Ok, Part::Cancel]
                    .into_iter()
                    .find(|p| hit(*p, state.cursor));
            } else {
                if let Some(p) = state.pressed.take()
                    && hit(p, state.cursor)
                {
                    accept |= p == Part::Ok;
                    cancel |= p == Part::Cancel;
                }
                state.dragging = false;
            }
        }
        if state.dragging
            && let Some((_, node, transform)) = geometry.iter().find(|(p, _, _)| **p == Part::Track)
        {
            let x = state.cursor.x * window.scale_factor()
                - (transform.translation.x - node.size().x / 2.);
            let level =
                crate::voltage_editor::dragged(x, node.size().x, node.size().x * 30. / 320.);
            let draft = state.draft.as_mut().unwrap();
            if draft.level != level {
                draft.level = level;
                if game.sound {
                    crate::player::sound(
                        &mut commands,
                        &assets,
                        "imported/Audio/UI/ButtonClick.wav",
                    );
                }
            }
        }
    }
    if accept && let Some(mut draft) = state.draft.clone() {
        let valid = if let VoltageTarget::Block(t) = &mut draft.target {
            let cell = IVec3::from_array(t.cell);
            if world.value(cell) == t.value {
                t.revision = client.revision(crate::terrain::key(cell));
                true
            } else {
                false
            }
        } else {
            true
        };
        if valid {
            state.pending = client.queue_tracked(Intent::EditVoltage {
                target: draft.target,
                level: draft.level,
            });
        } else {
            game.notice = locale.text("ui-voltage-changed");
        }
        state.close();
    }
    if state.open()
        && (cancel || keys.just_pressed(KeyCode::Escape) || !window.focused && !capture.0)
    {
        state.close();
    }
}
fn update(
    state: Res<State>,
    locale: Res<crate::i18n::I18n>,
    mut panel: Single<&mut Visibility, With<Panel>>,
    mut parts: Query<(&Part, &mut Node, Option<&mut BitmapText>)>,
) {
    panel.set_if_neq(if state.open() {
        Visibility::Visible
    } else {
        Visibility::Hidden
    });
    if !state.open() {
        return;
    }
    let level = state.level().unwrap_or(0);
    for (part, mut node, text) in &mut parts {
        if *part == Part::Thumb {
            let left = Val::Px(290. * f32::from(level) / 15.);
            if node.left != left {
                node.left = left;
            }
        }
        if let Some(mut text) = text {
            let value = match part {
                Part::Title => locale.text("ui-voltage-title"),
                Part::Value => {
                    let mut args = FluentArgs::new();
                    args.set(
                        "volts",
                        format!("{:.1}", crate::voltage_editor::volts(level)),
                    );
                    args.set(
                        "state",
                        locale.text(if level >= 8 {
                            "ui-voltage-high"
                        } else {
                            "ui-voltage-low"
                        }),
                    );
                    locale.format("ui-voltage-value", Some(&args))
                }
                _ => continue,
            };
            if text.value != value {
                text.value = value;
            }
        }
    }
}
