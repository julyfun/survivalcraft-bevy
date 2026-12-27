//! Shared target selection, input and dialog lifecycle.
pub mod device;
pub mod sign;
use crate::{
    piston_ui::{self, Field},
    ui::frontend::{self, SLIDER_THUMB_SIZE},
    voltage_ui,
};
use bevy::{
    input::ButtonState,
    prelude::*,
    window::{PrimaryWindow, WindowEvent},
};
use sc_client::{Session, client::Client, keybindings, options::Options};
use sc_core::piston;
use sc_i18n::i18n::I18n;
use sc_world::{
    electric_parameter::{Kind, Parameter},
    inventory::Slot,
    protocol::{EditTarget, Intent},
};

pub struct EditUiPlugin;
impl Plugin for EditUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<State>()
            .add_systems(
                Startup,
                setup.run_if(|stage: Option<Res<sc_client::bridge::PresentationStage>>| {
                    stage.is_none()
                }),
            )
            .add_systems(
                Update,
                (navigation, controls, update, device::update, sign::update)
                    .chain()
                    .run_if(sc_client::bridge::world_active)
                    .after(sc_client::client::receive)
                    .after(crate::messages_ui::input)
                    .before(crate::vital_stats_ui::navigation)
                    .before(crate::creative_ui::input)
                    .before(crate::weapon_ui::navigation)
                    .before(crate::inventory_ui::input)
                    .before(crate::player_input::move_player)
                    .before(sc_client::bridge::InputSet)
                    .before(sc_client::bridge::CursorSet)
                    .before(sc_client::client::send_input),
            );
    }
}
struct Draft {
    target: EditTarget,
    parameter: Parameter,
}
#[derive(Resource, Default)]
pub struct State {
    draft: Option<Draft>,
    program: device::Program,
    sign: sign::DraftText,
    pending: Option<u64>,
    cursor: Vec2,
    pub(crate) editable: bool,
    requested: bool,
    dragging: Option<Slider>,
    pressed: Option<Part>,
    closed: bool,
}
impl State {
    pub(crate) fn request(&mut self) {
        self.requested = true;
    }

    pub fn open(&self) -> bool {
        self.draft.is_some()
    }
    pub fn blocks(&self) -> bool {
        self.open() || self.closed
    }
    pub fn kind(&self) -> Option<Kind> {
        match self.draft.as_ref()?.parameter {
            Parameter::Scalar(kind, _) => Some(kind),
            _ => None,
        }
    }
    pub fn level(&self) -> Option<u8> {
        match self.draft.as_ref()?.parameter {
            Parameter::Scalar(_, level) => Some(level),
            _ => None,
        }
    }
    fn close(&mut self) {
        self.draft = None;
        self.dragging = None;
        self.pressed = None;
        self.closed = true;
    }
    fn programming(&self) -> bool {
        self.draft
            .as_ref()
            .is_some_and(|d| matches!(d.parameter, Parameter::Program(_)))
    }
    fn writing(&self) -> bool {
        self.draft.as_ref().is_some_and(|draft| draft.parameter == Parameter::Sign)
    }
}
#[derive(Component)]
pub struct Panel;
#[derive(Component)]
struct DialogSkin;
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Frame,
    Track,
    Thumb,
    Ok,
    Cancel,
    Title,
    Value,
    Rail,
    Minus,
    Plus,
}
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Slider {
    Scalar,
    Piston(Field),
}

pub(crate) struct SliderLayout {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub fraction: f32,
    pub value: Node,
}

impl SliderLayout {
    fn node(self, part: Part, current: &Node) -> Node {
        match part {
            Part::Track => rect(self.x, self.y, self.width, self.height),
            Part::Thumb => Node {
                left: Val::Px((self.width - SLIDER_THUMB_SIZE.x) * self.fraction),
                top: Val::Px(((self.height - SLIDER_THUMB_SIZE.y) / 2.).max(0.)),
                display: Display::Flex,
                ..current.clone()
            },
            Part::Rail => rect(10., (self.height - 6.) / 2., self.width - 20., 6.),
            Part::Value => self.value,
            _ => unreachable!(),
        }
    }
}

pub(crate) fn rect(x: f32, y: f32, w: f32, h: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(x),
        top: Val::Px(y),
        width: Val::Px(w),
        height: Val::Px(h),
        ..default()
    }
}
pub fn setup(mut c: Commands, assets: Res<AssetServer>) {
    c.spawn((
        sc_client::bridge::WorldScoped,
        Panel,
        crate::ui::panel_motion::Motion::dialog(),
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
                DialogSkin,
                crate::inventory_skin::Skin("vital-dialog"),
                crate::inventory_skin::SkinSize(Vec2::new(500., 300.)),
                Pickable::IGNORE,
            ));
            p.spawn((
                Part::Title,
                crate::ui::centered_text("", 32., 39.),
                TextColor(Color::WHITE),
                rect(0., 20., 500., 45.),
                Pickable::IGNORE,
            ));
            sign::editor(p);
            for slider in [
                Slider::Scalar,
                Slider::Piston(Field::Extension),
                Slider::Piston(Field::Pull),
                Slider::Piston(Field::Speed),
            ] {
                if let Slider::Piston(field) = slider {
                    p.spawn((
                        field,
                        sc_i18n::i18n::Localized(field.label()),
                        crate::ui::centered_text("", 18., 22.),
                        TextColor(Color::WHITE),
                        Node::default(),
                        Pickable::IGNORE,
                    ));
                }
                let mut track = p.spawn((slider, Part::Track, Node::default(), Pickable::IGNORE));
                track.with_children(|s| {
                    s.spawn((
                        slider,
                        Part::Rail,
                        Node::default(),
                        BackgroundColor(Color::srgb_u8(24, 112, 0)),
                        Pickable::IGNORE,
                    ));
                    s.spawn((slider, Part::Thumb, frontend::slider_thumb()));
                });
                p.spawn((
                    slider,
                    Part::Value,
                    crate::ui::centered_text("", 18., 22.),
                    TextColor(Color::WHITE),
                    Node::default(),
                    Pickable::IGNORE,
                ));
            }
            for (part, left) in [(Part::Minus, 375.), (Part::Plus, 341.)] {
                p.spawn((
                    part,
                    Node {
                        display: Display::None,
                        ..rect(0., 0., 70., 60.)
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|b| {
                    b.spawn((
                        crate::inventory_skin::Skin("vital-button"),
                        Pickable::IGNORE,
                    ));
                    b.spawn((
                        ImageNode {
                            image: assets.load("imported/Atlases/AtlasTexture.png"),
                            rect: Some(Rect::new(left, 661., left + 32., 693.)),
                            ..default()
                        },
                        rect(19., 14., 32., 32.),
                        Pickable::IGNORE,
                    ));
                });
            }
            for (part, x) in [(Part::Ok, 70.), (Part::Cancel, 270.)] {
                p.spawn((part, rect(x, 225., 160., 60.), Pickable::IGNORE))
                    .with_children(|b| {
                        b.spawn((crate::inventory_skin::Skin("vital-ok"), Pickable::IGNORE));
                        b.spawn((
                            sc_i18n::i18n::Localized(if part == Part::Ok {
                                "ui-voltage-ok"
                            } else {
                                "ui-voltage-cancel"
                            }),
                            crate::ui::centered_text("", 24., 60.),
                            TextColor(Color::WHITE),
                            rect(0., 0., 160., 60.),
                            Pickable::IGNORE,
                        ));
                    });
            }
        });
    });
}
enum Editor {
    Parameter(Draft),
    Weapon,
}

pub(crate) fn can_edit_item(index: usize, item: Slot) -> bool {
    held(index, item).is_some()
}

fn held(slot: usize, expected: Slot) -> Option<Editor> {
    if expected.count == 0 {
        return None;
    }
    if sc_world::weapon_editor::supported(expected.value) {
        return Some(Editor::Weapon);
    }
    Some(Editor::Parameter(Draft {
        parameter: Parameter::read(expected.value)?,
        target: EditTarget::Item {
            slot: slot as u8,
            expected,
        },
    }))
}

fn resolve(
    world: &sc_world::terrain::Terrain,
    catalog: &sc_world::catalog::Catalog,
    camera: &Transform,
    client: &Client,
    game: &Session,
) -> Option<Editor> {
    let fallback = || held(game.selected, game.inventory.slot(game.selected));
    let Some(hit) = sc_world::raycast::cast(
        world,
        camera.translation,
        *camera.forward(),
        sc_world::raycast::Mode::Digging,
        3.,
    )
    .filter(|h| h.distance < 3.) else {
        return fallback();
    };
    let value = world.value(hit.cell);
    let parameter = if sc_world::electric_parameter::sign(value) {
        Parameter::Sign
    } else if let Some(parameter) = Parameter::read(value) {
        parameter
    } else {
        return fallback();
    };
    // Read-only reconstruction of snapshot body bounds. The server repeats the query.
    let bodies = client
        .others
        .iter()
        .map(|v| sc_world::locomotion::Body {
            position: (Vec3::from_array(v.position)
                - sc_world::locomotion::eye_offset(v.crouch, v.yaw))
            .to_array(),
            profile: catalog.creatures.bodies.get("Player").copied().unwrap_or_default(),
            crouch: v.crouch,
            ..default()
        })
        .chain(client.creatures.iter().map(|v| sc_world::locomotion::Body {
            position: v.position,
            profile: catalog.creatures.bodies.get(&v.model).copied().unwrap_or_default(),
            ..default()
        }));
    let nearest = bodies
        .filter_map(|b| {
            let (min, max) = b.bounds();
            sc_world::raycast::body_distance(camera.translation, *camera.forward(), min, max, 3.)
        })
        .min_by(f32::total_cmp);
    if sc_world::raycast::select(Some(hit), nearest).0.is_none() {
        return fallback();
    }
    Some(Editor::Parameter(Draft {
        parameter,
        target: EditTarget::Block(sc_world::protocol::Target {
            cell: hit.cell.to_array(),
            value,
            revision: client.revision(sc_world::terrain::key(hit.cell)),
        }),
    }))
}
#[expect(
    clippy::too_many_arguments,
    reason = "read-only replica, modal contexts and normal desktop input"
)]
pub fn navigation(
    mut state: ResMut<State>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    options: Res<Options>,
    mut game: ResMut<Session>,
    mut client: ResMut<Client>,
    world: Res<sc_world::terrain::Terrain>,
    catalog: Res<sc_world::catalog::Catalog>,
    camera: Single<&Transform, With<sc_client::Player>>,
    dialog: Res<crate::creative_ui::CategoryDialog>,
    stats: Res<crate::vital_stats_ui::DialogState>,
    chat: Res<sc_client::bridge::ChatInputState>,
) {
    state.closed = false;
    if let Some(seq) = state.pending
        && let Some(ok) = client.tracked_result(seq)
    {
        state.pending = None;
        if !ok && state.programming() {
            state.close();
        }
    }
    if let Some((target, data)) = client.program.take()
        && state
            .draft
            .as_ref()
            .is_some_and(|draft| draft.target == target)
        && sc_world::electric_parameter::program_size(target.value()) == Some(data.len())
    {
        state.program = device::Program::new(data);
    }
    let requested = std::mem::take(&mut state.requested);
    let edit = |keys: &mut ButtonInput<KeyCode>| {
        options.keybindings.consume(keybindings::EDIT, keys) || requested
    };
    state.editable = state.open();
    if !client.connected || !crate::survival_hud::available(&game) {
        if state.open() {
            state.close();
        }
        return;
    }
    if state.open() {
        if state.writing() {
            return;
        }
        // C and E are hexadecimal digits while a program is open.
        if !state.programming()
            && (options
                .keybindings
                .just_pressed(keybindings::EQUIPMENT, &keys)
                || options
                    .keybindings
                    .just_pressed(keybindings::INVENTORY, &keys))
        {
            state.close();
            state.closed = false; // The inventory handler owns this key.
        } else if edit(&mut keys) {
            state.close();
        }
        return;
    }
    if dialog.open || stats.open() || chat.blocks() {
        return;
    }
    let Some(target) = resolve(&world, &catalog, &camera, &client, &game) else {
        return;
    };
    state.editable = true;
    if state.pending.is_some() || !edit(&mut keys) {
        return;
    }
    client.input.toggle_crouch = false;
    let Editor::Parameter(draft) = target else {
        crate::weapon_ui::open(&mut game, &mut client);
        return;
    };
    if draft.parameter == Parameter::Sign && let EditTarget::Block(t) = &draft.target {
        state.sign = sign::DraftText::new(&client, t.cell);
    }
    if matches!(draft.parameter, Parameter::Program(_)) {
        let Some(seq) = client.queue_tracked(Intent::ReadProgram {
            target: draft.target.clone(),
        }) else {
            return;
        };
        state.program = default();
        state.pending = Some(seq);
    }
    if game.page.inventory_open() {
        game.close_crafting(&mut client);
    }
    state.draft = Some(draft);
    client.input.axes = [0.; 3];
    client.input.dig = false;
    client.input.use_item = false;
    client.input.jump = false;
    client.input.aim = false;
    client.input.aim_started = false;
    client.input.cancel_aim = true;
    client.input.zoom_steps = 0;
    client.input.fire_weapon = false;
}
#[expect(
    clippy::too_many_arguments,
    reason = "ordered native input with DPI-correct computed geometry and localized authority errors"
)]
pub fn controls(
    mut state: ResMut<State>,
    mut events: MessageReader<WindowEvent>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut sign_form: sign::Form,
    window: Single<&Window, With<PrimaryWindow>>,
    geometry: Query<(&Part, Option<&Slider>, &ComputedNode, &UiGlobalTransform)>,
    tiles: Query<(&device::Tile, &ComputedNode, &UiGlobalTransform)>,
    mut client: ResMut<Client>,
    world: Res<sc_world::terrain::Terrain>,
    mut game: ResMut<Session>,
    locale: Res<sc_i18n::i18n::I18n>,
    mut commands: Commands,
    assets: Res<AssetServer>,
    capture: Res<sc_client::CaptureWindow>,
) {
    let mut accept = false;
    let mut cancel = false;
    let mut minus = false;
    let mut plus = false;
    for e in events.read() {
        if let WindowEvent::CursorMoved(e) = e {
            state.cursor = e.position;
        }
        if !state.open() {
            continue;
        }
        let cursor = state.cursor;
        let hit = |part: Part| {
            geometry.iter().find(|(p, _, n, t)| {
                **p == part
                    && n.size().min_element() > 0.
                    && n.contains_point(**t, cursor * window.scale_factor())
            })
        };
        if let WindowEvent::KeyboardInput(e) = e
            && e.state == ButtonState::Pressed
            && state.programming()
        {
            state.program.key(e);
        }
        if let WindowEvent::MouseButtonInput(e) = e
            && e.button == MouseButton::Left
        {
            if e.state == ButtonState::Pressed {
                if state.writing() {
                    sign_form.press(&mut state.sign, cursor * window.scale_factor());
                }
                if let Some((tile, _, _)) = tiles
                    .iter()
                    .find(|(_, n, t)| n.contains_point(**t, cursor * window.scale_factor()))
                {
                    state.press(*tile);
                }
                state.dragging = hit(Part::Thumb).and_then(|(_, s, _, _)| s.copied());
                state.pressed = [Part::Ok, Part::Cancel, Part::Minus, Part::Plus]
                    .into_iter()
                    .find(|p| hit(*p).is_some());
            } else {
                if let Some(p) = state.pressed
                    && hit(p).is_some()
                {
                    accept |= p == Part::Ok;
                    cancel |= p == Part::Cancel;
                    minus |= p == Part::Minus;
                    plus |= p == Part::Plus;
                }
                state.pressed = None;
                state.dragging = None;
            }
        }
        if let Some(slider) = state.dragging
            && let Some((_, _, node, transform)) = geometry
                .iter()
                .find(|(p, s, _, _)| **p == Part::Track && *s == Some(&slider))
            && let Some(draft) = state.draft.as_mut()
        {
            let x =
                cursor.x * window.scale_factor() - (transform.translation.x - node.size().x / 2.);
            let old = draft.parameter;
            let width = node.size().x;
            let thumb = |logical_width| width * SLIDER_THUMB_SIZE.x / logical_width;
            match (&mut draft.parameter, slider) {
                (Parameter::Scalar(kind, level), Slider::Scalar) => {
                    *level = kind.dragged(x, width, thumb(voltage_ui::width(*kind)));
                }
                (Parameter::Piston(settings), Slider::Piston(field)) => {
                    field.drag(
                        settings,
                        sc_world::electric_parameter::drag_fraction(
                            x,
                            width,
                            thumb(piston_ui::WIDTH),
                        ),
                    );
                }
                _ => continue,
            }
            if draft.parameter != old && game.sound {
                frontend::click(&mut commands, &assets);
            }
        }
    }
    if let Some(Draft {
        parameter: Parameter::Scalar(kind @ Kind::Delay, level),
        ..
    }) = state.draft.as_mut()
    {
        *level = kind.adjusted(*level, minus, plus);
    }
    if state.writing() {
        accept = sign_form.input(&mut state.sign, &mut keys, accept);
    }
    if cancel || keys.just_pressed(KeyCode::Escape) || !window.focused && !capture.0 {
        if state.open() {
            state.close();
        }
    } else if accept
        && state.pending.is_none()
        && !(state.programming() && state.program.data.is_empty())
        && let Some(mut draft) = state.draft.take()
    {
        state.close();
        if let EditTarget::Block(t) = &mut draft.target {
            let cell = IVec3::from_array(t.cell);
            if world.value(cell) != t.value {
                game.notice = locale.text("ui-voltage-changed");
                return;
            }
            t.revision = client.revision(sc_world::terrain::key(cell));
        }
        let target = draft.target;
        state.pending = client.queue_tracked(match draft.parameter {
            Parameter::Scalar(Kind::Voltage, level) => Intent::EditVoltage { target, level },
            Parameter::Scalar(Kind::Delay, delay) => Intent::EditDelay { target, delay },
            Parameter::Piston(settings) => Intent::EditPiston { target, settings },
            Parameter::Sign => {
                let EditTarget::Block(target) = target else { return };
                let sign = std::mem::take(&mut state.sign);
                Intent::EditSign {
                    target,
                    expected: Box::new(sign.original),
                    text: Box::new(sign.text),
                }
            }
            Parameter::Program(_) => {
                let program = std::mem::take(&mut state.program);
                Intent::EditProgram {
                    target,
                    expected: program.original,
                    data: program.data,
                }
            }
            Parameter::Dispenser {
                shoot,
                accepts_drops,
            } => Intent::EditDispenser {
                target,
                shoot,
                accepts_drops,
            },
        });
    }
}

type PartText<'a> = (
    &'a mut Text,
    &'a mut TextFont,
    &'a mut bevy::text::LineHeight,
);

fn update(
    state: Res<State>,
    locale: Res<I18n>,
    mut panel: Single<&mut crate::ui::panel_motion::Motion, With<Panel>>,
    mut parts: Query<(&Part, Option<&Slider>, &mut Node, Option<PartText>)>,
    mut labels: Query<(&Field, &mut Node), Without<Part>>,
    mut skin: Single<&mut crate::inventory_skin::SkinSize, With<DialogSkin>>,
) {
    panel.open = state.open();
    let Some(draft) = &state.draft else { return };
    let mode = match draft.parameter {
        Parameter::Piston(_) => piston::mode(draft.target.value()),
        _ => None,
    };
    let delay = state.kind() == Some(Kind::Delay);
    let (w, h, title) = match draft.parameter {
        Parameter::Program(_) => (
            640.,
            450.,
            match state.program.data.len() {
                0 => "ui-program-loading",
                16 => "ui-truth-title",
                _ => "ui-bank-title",
            },
        ),
        Parameter::Dispenser { .. } => (500., 300., "ui-dispenser-title"),
        Parameter::Sign => (600., 420., if state.sign.url { "ui-sign-url-title" } else { "ui-sign-title" }),
        Parameter::Scalar(Kind::Voltage, _) => (500., 300., "ui-voltage-title"),
        Parameter::Scalar(Kind::Delay, _) => (600., 360., "ui-delay-title"),
        Parameter::Piston(_) => {
            let Some(mode) = mode else { return };
            (600., 420., piston_ui::title(mode))
        }
    };
    let size = Vec2::new(w, h);
    if skin.0 != size {
        skin.0 = size;
    }
    for (field, mut node) in &mut labels {
        if let Some(y) = mode.and_then(|m| field.center(m)) {
            node.set_if_neq(rect(15., y - 11., 180., 22.));
        } else {
            node.display = Display::None;
        }
    }
    for (part, slider, mut node, text) in &mut parts {
        let mut content = None;
        let layout = match part {
            Part::Frame => Node {
                width: Val::Px(w),
                height: Val::Px(h),
                ..default()
            },
            Part::Title => {
                content = Some(locale.text(title));
                if delay {
                    rect(0., 15., w, 37.92)
                } else {
                    rect(0., 20., w, 45.)
                }
            }
            Part::Ok if state.writing() => rect(40., 345., 160., 60.),
            Part::Cancel if state.writing() => rect(400., 345., 160., 60.),
            Part::Ok => rect(w / 2. - 180., h - 75., 160., 60.),
            Part::Cancel => rect(w / 2. + 20., h - 75., 160., 60.),
            Part::Minus | Part::Plus if delay => rect(
                if *part == Part::Minus { 128. } else { 402. },
                95.466,
                70.,
                60.,
            ),
            Part::Minus | Part::Plus => {
                node.display = Display::None;
                continue;
            }
            _ => {
                let layout = match (slider, draft.parameter) {
                    (Some(Slider::Scalar), Parameter::Scalar(kind, level)) => {
                        if *part == Part::Value {
                            content = Some(voltage_ui::value(&locale, kind, level));
                        }
                        Some(voltage_ui::layout(kind, level))
                    }
                    (Some(Slider::Piston(field)), Parameter::Piston(settings)) => {
                        if *part == Part::Value {
                            content = Some(field.value(&locale, settings));
                        }
                        mode.and_then(|m| field.layout(m, settings))
                    }
                    _ => None,
                };
                let Some(layout) = layout else {
                    node.display = Display::None;
                    continue;
                };
                layout.node(*part, &node)
            }
        };
        node.set_if_neq(layout);
        if let (Some(value), Some((mut text, font, mut height))) = (content, text) {
            if *part == Part::Value {
                font.map_unchanged(|font| &mut font.font_size)
                    .set_if_neq(FontSize::Px(if delay { 24. } else { 18. }));
                height.set_if_neq(bevy::text::LineHeight::Px(if delay { 50. } else { 21.488 }));
            }
            sc_i18n::native_fonts::set_text(&mut text, &value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piston_dialog_opens_with_clothing_loaded() {
        use crate::{inventory_skin::SkinSize, ui::panel_motion::Motion};

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .insert_resource(I18n::new(Some("en-US"), None).unwrap())
            .init_resource::<State>()
            .add_systems(Startup, (setup, crate::clothing_ui::setup))
            .add_systems(Update, (update, device::update).chain());
        app.update();

        let world = app.world_mut();
        let mut dialog = world.query_filtered::<&SkinSize, With<DialogSkin>>();
        let mut clothing = world.query_filtered::<&SkinSize, Without<DialogSkin>>();
        let mut panel = world.query_filtered::<&Motion, With<Panel>>();
        let dialog_size = dialog.single(world).unwrap().0;
        let clothing_size = clothing.single(world).unwrap().0;
        let piston = Slot {
            value: 237,
            count: 1,
        };
        let Some(Editor::Parameter(draft)) = held(0, piston) else {
            panic!("expected a piston draft");
        };
        world.resource_mut::<State>().draft = Some(draft);
        app.update();

        let world = app.world_mut();
        assert!(panel.single(world).unwrap().open);
        assert_ne!(dialog.single(world).unwrap().0, dialog_size);
        assert_eq!(clothing.single(world).unwrap().0, clothing_size);

        let mut tiles = world.query_filtered::<&Text, With<device::Tile>>();
        for (value, count) in [(186, 87), (188, 32), (216, 3)] {
            let Some(Editor::Parameter(draft)) = held(0, Slot { value, count: 1 }) else {
                panic!("expected device draft");
            };
            let mut state = app.world_mut().resource_mut::<State>();
            state.draft = Some(draft);
            if let Some(size) = sc_world::electric_parameter::program_size(value) {
                state.program = device::Program::new(vec![0; size]);
            }
            app.update();
            app.update();
            assert_eq!(tiles.iter(app.world()).count(), count);
            assert!(tiles.iter(app.world()).all(|t| !t.0.is_empty()));
            app.world_mut().resource_mut::<State>().close();
            app.update();
            assert_eq!(tiles.iter(app.world()).count(), 0);
        }
    }

    #[test]
    fn held_editor_requires_a_supported_nonempty_slot() {
        let editor = |value| held(2, Slot { value, count: 1 });
        let ids: Vec<_> = (0..1024).filter(|&id| editor(id).is_some()).collect();
        assert_eq!(ids, [138, 141, 142, 186, 188, 191, 200, 212, 216, 224, 237]);
        assert!(matches!(editor(191), Some(Editor::Weapon)));
        assert!(matches!(
            editor(237),
            Some(Editor::Parameter(Draft {
                target: EditTarget::Item { slot: 2, .. },
                parameter: Parameter::Piston(_)
            }))
        ));
        assert!(editor(237 | (3 << 15)).is_none());
        assert!(
            held(
                2,
                Slot {
                    value: 237,
                    count: 0
                }
            )
            .is_none()
        );
    }
}
