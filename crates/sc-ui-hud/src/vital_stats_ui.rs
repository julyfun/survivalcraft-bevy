//! Client presentation and logical requests for the original vital stats panel.
use sc_client::{
    Page,
    Session,
};
use sc_world::{
    level_details::Reason,
    protocol::Intent,
    vital_stats::FactorView,
};
use crate::ui::panel_motion::{Backdrop, Motion};
use bevy::{
    image::ImageSampler,
    input::mouse::{AccumulatedMouseScroll, MouseScrollUnit},
    picking::{events::PointerDrag, pointer::PointerId},
    prelude::*,
    ui_widgets::{Activate, Button},
};
use fluent_bundle::FluentArgs;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Health,
    Stamina,
    Sleep,
    Food,
    Wetness,
    Temperature,
    Experience,
    Strength,
    Resilience,
    Speed,
    Hunger,
    Insulation,
}
impl Field {
    pub const ALL: [Self; 12] = [
        Self::Health,
        Self::Stamina,
        Self::Sleep,
        Self::Food,
        Self::Wetness,
        Self::Temperature,
        Self::Experience,
        Self::Strength,
        Self::Resilience,
        Self::Speed,
        Self::Hunger,
        Self::Insulation,
    ];
    pub fn slug(self) -> &'static str {
        match self {
            Self::Health => "health",
            Self::Stamina => "stamina",
            Self::Sleep => "sleep",
            Self::Food => "food",
            Self::Wetness => "wetness",
            Self::Temperature => "temperature",
            Self::Experience => "experience",
            Self::Strength => "strength",
            Self::Resilience => "resilience",
            Self::Speed => "speed",
            Self::Hunger => "hunger",
            Self::Insulation => "insulation",
        }
    }
    fn bar(self) -> Option<usize> {
        match self {
            Self::Health => Some(0),
            Self::Stamina => Some(1),
            Self::Food => Some(2),
            Self::Sleep => Some(3),
            Self::Temperature => Some(4),
            Self::Wetness => Some(5),
            Self::Experience => Some(6),
            _ => None,
        }
    }
    fn factor(self) -> Option<usize> {
        match self {
            Self::Strength => Some(0),
            Self::Resilience => Some(1),
            Self::Speed => Some(2),
            Self::Hunger => Some(3),
            _ => None,
        }
    }
    fn topic(self) -> &'static str {
        match self {
            Self::Food => "hunger",
            Self::Experience => "levels",
            Self::Insulation => "clothing",
            _ => self.slug(),
        }
    }
}
#[derive(Resource, Default)]
pub struct DialogState {
    pub topic: Option<Field>,
    pub detail: Option<FactorView>,
    reset_scroll: bool,
}
impl DialogState {
    pub fn open(&self) -> bool {
        self.topic.is_some()
    }
    fn close(&mut self) {
        self.topic = None;
        self.detail = None;
        self.reset_scroll = true;
    }
}
#[derive(Component)]
pub struct Panel;
#[derive(Component)]
pub struct Entry;
#[derive(Component, Clone, Copy)]
pub enum Action {
    Entry,
    Link(Field),
    Choke,
    Ok,
}
#[derive(Component)]
pub enum Label {
    Title,
    Hint,
    Field(Field),
    Value(Field),
    PopupTitle,
    Description,
    Names,
    Values,
    TotalName,
    TotalValue,
    Multipliers,
    Ok,
}
type Labels<'w, 's> = Query<
    'w,
    's,
    (&'static Label, &'static mut Text, &'static mut Node),
    (Without<DialogBox>, Without<FactorOnly>),
>;
#[derive(Component)]
pub struct BarFill {
    field: Field,
    index: u32,
}
type BarFills<'w, 's> = Query<
    'w,
    's,
    (&'static BarFill, &'static mut Node),
    (Without<Label>, Without<DialogBox>, Without<FactorOnly>),
>;
#[derive(Component)]
pub struct DialogRoot;
#[derive(Component)]
pub struct DialogBox;
#[derive(Component)]
pub struct Scroll;
#[derive(Component)]
pub struct FactorOnly;
fn bar_color(field: Field) -> Color {
    match field {
        Field::Health => Color::srgb_u8(160, 32, 0),
        Field::Stamina => Color::srgb_u8(0, 128, 0),
        Field::Food => Color::srgb_u8(112, 64, 0),
        Field::Sleep => Color::srgb_u8(112, 112, 136),
        Field::Temperature => Color::srgb_u8(0, 96, 255),
        Field::Wetness => Color::srgb_u8(0, 0, 128),
        _ => Color::srgb_u8(255, 208, 128),
    }
}
fn node(x: f32, y: f32, w: f32, h: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(x),
        top: Val::Px(y),
        width: Val::Px(w),
        height: Val::Px(h),
        ..default()
    }
}
fn text(p: &mut ChildSpawnerCommands, label: Label, font: u8, n: Node, anchor: Vec2, color: Color) {
    let justify = if anchor.x == 0.5 {
        Justify::Center
    } else if anchor.x == 1. {
        Justify::Right
    } else {
        Justify::Left
    };
    let height = match n.height {
        Val::Px(height) if anchor.y == 0.5 => bevy::text::LineHeight::Px(height),
        _ => default(),
    };
    p.spawn((
        label,
        crate::ui::text("", f32::from(font)),
        TextLayout::justify(justify),
        height,
        TextColor(color),
        n,
        Pickable::IGNORE,
    ));
}
fn button_skin(p: &mut ChildSpawnerCommands, skin: &'static str) {
    p.spawn((crate::inventory_skin::Skin(skin), Pickable::IGNORE));
}
pub fn button_styles(
    buttons: Query<Has<bevy::ui::Pressed>, With<Button>>,
    mut skins: Query<(&ChildOf, &mut crate::inventory_skin::Skin)>,
) {
    for (parent, mut skin) in &mut skins {
        if matches!(skin.0, "vital-button" | "vital-button-pressed") {
            let desired = if buttons.get(parent.parent()).unwrap_or(false) {
                "vital-button-pressed"
            } else {
                "vital-button"
            };
            if skin.0 != desired {
                skin.0 = desired;
            }
        }
    }
}
pub fn entry(p: &mut ChildSpawnerCommands, assets: &AssetServer) {
    p.spawn((Entry, Action::Entry, Button, node(29., 136., 70., 60.)))
        .with_children(|p| {
            button_skin(p, "vital-button");
            p.spawn((
                ImageNode {
                    image: assets.load("imported/Atlases/AtlasTexture.png"),
                    rect: Some(Rect::new(537., 463., 577., 503.)),
                    ..default()
                },
                node(15., 10., 40., 40.),
                Pickable::IGNORE,
            ));
        })
        .observe(activate);
}
#[derive(Resource)]
pub struct BarAtlas {
    source: Handle<Image>,
    linear: Handle<Image>,
}

pub fn setup(mut commands: Commands, assets: Res<AssetServer>, images: Res<Assets<Image>>) {
    let atlas = images.reserve_handle();
    commands.insert_resource(BarAtlas {
        source: assets.load("imported/Atlases/AtlasTexture.png"),
        linear: atlas.clone(),
    });
    commands
        .spawn((
            Panel,
            Visibility::Hidden,
            crate::ui::INVENTORY_PANEL,
            Pickable::IGNORE,
            crate::ui::inventory_panel_root(),
        ))
        .with_children(|p| {
            p.spawn(Node {
                width: Val::Px(614.),
                height: Val::Px(382.),
                ..default()
            })
            .with_children(|p| {
                button_skin(p, "vital-panel");
                text(
                    p,
                    Label::Title,
                    24,
                    node(10., 12., 594., 32.),
                    Vec2::new(0.5, 0.),
                    Color::WHITE,
                );
                text(
                    p,
                    Label::Hint,
                    18,
                    node(10., 43., 594., 25.),
                    Vec2::new(0.5, 0.),
                    Color::srgb_u8(160, 160, 160),
                );
                for (i, field) in Field::ALL.into_iter().enumerate() {
                    let x = if i < 6 { 24. } else { 322. };
                    let y = 95.964 + 44. * (i % 6) as f32;
                    p.spawn((
                        Action::Link(field),
                        Button,
                        node(x, y + 7.256, 110., 21.488),
                    ))
                    .with_children(|p| {
                        p.spawn((
                            Label::Field(field),
                            crate::ui::text("", 18.),
                            TextLayout::justify(Justify::Right),
                            bevy::text::Underline,
                            TextColor(Color::srgb_u8(64, 192, 64)),
                            node(0., 0., 110., 21.488),
                            Pickable::IGNORE,
                        ));
                    })
                    .observe(activate);
                    p.spawn(node(x + 120., y, 148., 36.)).with_children(|p| {
                        button_skin(p, "vital-frame");
                        if field.bar().is_some() {
                            for index in 0..10 {
                                let icon = |color| ImageNode {
                                    image: atlas.clone(),
                                    rect: Some(Rect::new(567., 51., 583., 83.)),
                                    color,
                                    ..default()
                                };
                                p.spawn((
                                    icon(Color::srgba_u8(48, 48, 48, 80)),
                                    node(4. + index as f32 * 14., 4., 14., 28.),
                                    Pickable::IGNORE,
                                ))
                                .with_children(|p| {
                                    p.spawn((
                                        BarFill { field, index },
                                        Node {
                                            overflow: Overflow::clip(),
                                            ..node(0., 0., 0., 28.)
                                        },
                                        Pickable::IGNORE,
                                    ))
                                    .with_children(|p| {
                                        p.spawn((
                                            icon(bar_color(field)),
                                            node(0., 0., 14., 28.),
                                            Pickable::IGNORE,
                                        ));
                                    });
                                });
                            }
                        } else {
                            text(
                                p,
                                Label::Value(field),
                                if field == Field::Insulation { 18 } else { 24 },
                                node(0., 0., 148., 36.),
                                Vec2::splat(0.5),
                                Color::WHITE,
                            );
                        }
                    });
                }
                p.spawn((Action::Choke, Button, node(535., 12., 70., 60.)))
                    .with_children(|p| {
                        button_skin(p, "vital-button");
                        p.spawn((
                            ImageNode {
                                image: assets.load("imported/Atlases/AtlasTexture.png"),
                                rect: Some(Rect::new(265., 623., 305., 663.)),
                                ..default()
                            },
                            node(15., 10., 40., 40.),
                            Pickable::IGNORE,
                        ));
                    })
                    .observe(activate);
            });
        });
    commands
        .spawn((
            DialogRoot,
            Visibility::Hidden,
            ZIndex(100),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|p| {
            let mut popup = p.spawn((
                DialogBox,
                Motion::dialog(),
                Node {
                    width: Val::Px(700.),
                    height: Val::Px(360.),
                    ..default()
                },
            ));
            let dialog = popup.id();
            popup.with_children(|p| {
                p.spawn((
                    crate::inventory_skin::Skin("vital-dialog"),
                    Pickable::IGNORE,
                ));
                text(
                    p,
                    Label::PopupTitle,
                    32,
                    node(30., 15., 640., 40.),
                    Vec2::new(0.5, 0.),
                    Color::WHITE,
                );
                p.spawn((
                    Scroll,
                    ScrollPosition::default(),
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(30.),
                        right: Val::Px(30.),
                        top: Val::Px(60.),
                        bottom: Val::Px(80.),
                        overflow: Overflow::scroll_y(),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                ))
                .observe(drag_description)
                .with_children(|p| {
                    p.spawn((
                        Label::Description,
                        crate::ui::text("", 18.),
                        TextLayout::justify(Justify::Center),
                        TextColor(Color::srgb_u8(128, 128, 128)),
                        Node {
                            width: Val::Px(640.),
                            flex_shrink: 0.,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                    p.spawn((
                        FactorOnly,
                        Node {
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            flex_shrink: 0.,
                            ..default()
                        },
                    ))
                    .with_children(|p| {
                        text(
                            p,
                            Label::Multipliers,
                            18,
                            Node {
                                margin: UiRect::top(Val::Px(20.)),
                                height: Val::Px(30.),
                                width: Val::Px(500.),
                                ..default()
                            },
                            Vec2::new(0.5, 0.),
                            Color::WHITE,
                        );
                        p.spawn(Node {
                            width: Val::Px(400.),
                            ..default()
                        })
                        .with_children(|p| {
                            p.spawn((
                                Label::Names,
                                crate::ui::text("", 18.),
                                TextLayout::justify(Justify::Right),
                                TextColor(Color::srgb_u8(128, 128, 128)),
                                Node {
                                    width: Val::Px(200.),
                                    min_width: Val::Px(200.),
                                    ..default()
                                },
                                Pickable::IGNORE,
                            ));
                            p.spawn((
                                Label::Values,
                                crate::ui::text("", 18.),
                                TextLayout::justify(Justify::Center),
                                TextColor(Color::srgb_u8(128, 128, 128)),
                                Node {
                                    width: Val::Px(200.),
                                    min_width: Val::Px(200.),
                                    ..default()
                                },
                                Pickable::IGNORE,
                            ));
                        });
                        p.spawn((
                            Node {
                                width: Val::Px(350.),
                                height: Val::Px(2.),
                                margin: UiRect::vertical(Val::Px(4.)),
                                ..default()
                            },
                            BackgroundColor(Color::srgb_u8(64, 64, 64)),
                            Pickable::IGNORE,
                        ));
                        p.spawn(Node {
                            width: Val::Px(400.),
                            height: Val::Px(28.),
                            ..default()
                        })
                        .with_children(|p| {
                            text(
                                p,
                                Label::TotalName,
                                18,
                                node(0., 0., 200., 28.),
                                Vec2::new(1., 0.),
                                Color::WHITE,
                            );
                            text(
                                p,
                                Label::TotalValue,
                                18,
                                node(200., 0., 200., 28.),
                                Vec2::new(0.5, 0.),
                                Color::WHITE,
                            );
                        });
                    });
                });
                p.spawn((
                    Action::Ok,
                    Button,
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent(50.),
                        bottom: Val::Px(15.),
                        width: Val::Px(160.),
                        height: Val::Px(60.),
                        ..default()
                    },
                    UiTransform::from_translation(Val2::percent(-50., 0.)),
                ))
                .with_children(|p| {
                    button_skin(p, "vital-ok");
                    text(
                        p,
                        Label::Ok,
                        32,
                        node(0., 0., 160., 60.),
                        Vec2::splat(0.5),
                        Color::WHITE,
                    );
                })
                .observe(activate);
            });
            let root = p.target_entity();
            p.commands().entity(root).insert(Backdrop(dialog));
        });
}
#[expect(
    clippy::too_many_arguments,
    reason = "body details, inventory and UI audio"
)]
fn activate(
    event: On<Activate>,
    actions: Query<&Action>,
    mut game: ResMut<Session>,
    mut client: ResMut<sc_client::client::Client>,
    mut dialog: ResMut<DialogState>,
    mut gesture: ResMut<crate::inventory_ui::Gesture>,
    voltage: Option<Res<crate::voltage_ui::State>>,
    mut commands: Commands,
    assets: Option<Res<AssetServer>>,
) {
    if voltage.as_ref().is_some_and(|v| v.blocks()) {
        return;
    }
    let Ok(action) = actions.get(event.entity) else {
        return;
    };
    match (game.page, *action) {
        (Page::Craft, Action::Entry) if game.clothing_open => {
            game.page = Page::Stats;
            game.clothing_open = false;
            game.playing = false;
            game.stats = None;
            *gesture = Default::default();
            dialog.close();
            client.queue(Intent::CloseCrafting);
            client.queue(Intent::InspectStats);
        }
        (Page::Stats, Action::Ok) if dialog.open() => dialog.close(),
        (Page::Stats, Action::Link(field)) if !dialog.open() => {
            let Some(stats) = &game.stats else { return };
            dialog.topic = Some(field);
            dialog.detail = field.factor().map(|i| stats.details[i].clone());
            dialog.reset_scroll = true;
        }
        (Page::Stats, Action::Choke) if !dialog.open() => {
            client.queue(Intent::Choke);
            return;
        }
        _ => return,
    }
    if game.sound
        && let Some(assets) = assets
    {
        crate::ui::frontend::click(&mut commands, &assets);
    }
}
fn scroll_description(node: &ComputedNode, position: &mut ScrollPosition, delta: f32) {
    let maximum = ((node.content_size().y - node.size().y) * node.inverse_scale_factor()).max(0.);
    position.0.y = (position.0.y - delta).clamp(0., maximum);
}

fn drag_description(
    event: On<PointerDrag>,
    dialog: Res<DialogState>,
    scale: Res<UiScale>,
    mut viewport: Query<(&ComputedNode, &mut ScrollPosition), With<Scroll>>,
) {
    if dialog.open()
        && matches!(event.pointer.id, PointerId::Touch(_))
        && let Ok((node, mut position)) = viewport.get_mut(event.entity)
    {
        scroll_description(node, &mut position, event.delta.y / scale.0);
    }
}

pub fn navigation(
    mut game: ResMut<Session>,
    mut client: ResMut<sc_client::client::Client>,
    mut dialog: ResMut<DialogState>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    scroll: Res<AccumulatedMouseScroll>,
    mut viewport: Single<(&ComputedNode, &mut ScrollPosition), With<Scroll>>,
    voltage: Option<Res<crate::voltage_ui::State>>,
) {
    if game.page != Page::Stats {
        dialog.close();
        return;
    }
    if game.health <= 0. || game.sleep.as_ref().is_some_and(sc_world::sleep::View::blocked) {
        dialog.close();
        game.resume();
        client.queue(Intent::CloseCrafting);
        return;
    }
    if voltage.as_ref().is_some_and(|v| v.blocks()) {
        return;
    }
    if dialog.open() {
        if keys.just_pressed(KeyCode::Escape) || keys.just_pressed(KeyCode::Enter) {
            dialog.close();
            keys.clear_just_pressed(KeyCode::Escape);
            keys.clear_just_pressed(KeyCode::Enter);
            return;
        }
        if dialog.reset_scroll {
            viewport.1.0.y = 0.;
            dialog.reset_scroll = false;
        }
        let step = if scroll.unit == MouseScrollUnit::Line {
            40.
        } else {
            1.
        };
        let (node, position) = &mut *viewport;
        scroll_description(node, position, scroll.delta.y * step);
        return;
    }
    if keys.just_pressed(KeyCode::KeyC) {
        keys.clear_just_pressed(KeyCode::KeyC);
        game.open_bench(2);
        game.clothing_open = true;
        client.queue(Intent::CloseCrafting);
    } else if keys.just_pressed(KeyCode::KeyE) || keys.just_pressed(KeyCode::Escape) {
        keys.clear_just_pressed(KeyCode::KeyE);
        keys.clear_just_pressed(KeyCode::Escape);
        game.resume();
        client.queue(Intent::CloseCrafting);
    }
}
fn format(locale: &sc_i18n::i18n::I18n, key: &str, args: &[(&str, String)]) -> String {
    let mut values = FluentArgs::new();
    for (k, v) in args {
        values.set(*k, v.as_str());
    }
    sc_i18n::i18n::without_isolation(&locale.format(key, Some(&values)))
}
fn number(value: Option<f32>) -> String {
    sc_client::source_numbers::fixed(value.unwrap_or(f32::INFINITY), 2)
}
fn reason(locale: &sc_i18n::i18n::I18n, r: &Reason) -> String {
    match *r {
        Reason::Class(f) => locale.text(if f {
            "ui-vitals-female"
        } else {
            "ui-vitals-male"
        }),
        Reason::Level(v) => format(
            locale,
            "ui-vitals-factor-level",
            &[("level", sc_client::source_numbers::fixed(v, 0))],
        ),
        Reason::Stamina(v) => format(
            locale,
            "ui-vitals-factor-stamina",
            &[("percent", sc_client::source_numbers::fixed(v, 0))],
        ),
        Reason::Sickness(v) => locale.text(if v {
            "ui-vitals-factor-sick"
        } else {
            "ui-vitals-factor-healthy"
        }),
        Reason::Vomiting(v) => locale.text(if v {
            "ui-vitals-factor-vomiting"
        } else {
            "ui-vitals-factor-not-vomiting"
        }),
        Reason::Flu(v) => locale.text(if v {
            "ui-vitals-factor-flu"
        } else {
            "ui-vitals-factor-no-flu"
        }),
        Reason::Coughing(v) => locale.text(if v {
            "ui-vitals-factor-coughing"
        } else {
            "ui-vitals-factor-not-coughing"
        }),
        Reason::Mode(v) => format(
            locale,
            "ui-vitals-factor-mode",
            &[(
                "mode",
                locale.text(
                    [
                        "ui-mode-creative",
                        "ui-mode-harmless",
                        "ui-mode-survival",
                        "ui-mode-challenging",
                        "ui-mode-cruel",
                        "ui-mode-adventure",
                    ][v as usize],
                ),
            )],
        ),
        Reason::Clothing(v) => {
            let name = sc_world::clothing::garment(v).map_or("", |garment| garment.name.as_str());
            locale.item_name(v, name)
        }
    }
}
#[expect(
    clippy::too_many_arguments,
    reason = "independent client view resources and UI queries"
)]
pub fn update(
    game: Res<Session>,
    locale: Res<sc_i18n::i18n::I18n>,
    dialog: Res<DialogState>,
    mut panel: Single<&mut Visibility, (With<Panel>, Without<DialogRoot>)>,
    mut box_node: Single<(Entity, &mut Node, &mut Motion), With<DialogBox>>,
    mut labels: Labels,
    mut fills: BarFills,
    mut factors: Single<&mut Node, (With<FactorOnly>, Without<DialogBox>)>,
    mut skin: Query<(&ChildOf, &mut crate::inventory_skin::Skin)>,
    atlas: Res<BarAtlas>,
    mut images: ResMut<Assets<Image>>,
) {
    if !images.contains(&atlas.linear)
        && let Some(mut image) = images.get(&atlas.source).cloned()
    {
        image.sampler = ImageSampler::linear();
        let _ = images.insert(atlas.linear.id(), image);
    }
    **panel = if game.page == Page::Stats {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    if game.page != Page::Stats {
        box_node.2.hide();
    } else {
        box_node.2.open = dialog.open();
    }
    let width = if dialog.detail.is_some() { 600. } else { 700. };
    let height = if dialog.detail.is_some() { 380. } else { 360. };
    if dialog.open() {
        box_node
            .1
            .reborrow()
            .map_unchanged(|node| &mut node.width)
            .set_if_neq(Val::Px(width));
        box_node
            .1
            .reborrow()
            .map_unchanged(|node| &mut node.height)
            .set_if_neq(Val::Px(height));
        factors
            .reborrow()
            .map_unchanged(|node| &mut node.display)
            .set_if_neq(if dialog.detail.is_some() {
                Display::Flex
            } else {
                Display::None
            });
        for (parent, mut s) in &mut skin {
            if parent.parent() == box_node.0 {
                let name = if dialog.detail.is_some() {
                    "vital-factors"
                } else {
                    "vital-dialog"
                };
                if s.0 != name {
                    s.0 = name;
                }
            }
        }
    }
    for (kind, mut text, mut label_node) in &mut labels {
        if !dialog.open()
            && !matches!(
                kind,
                Label::Title | Label::Hint | Label::Field(_) | Label::Value(_)
            )
        {
            continue;
        }
        let value = match kind {
            Label::Title => game.stats.as_ref().map_or_else(String::new, |s| {
                format(
                    &locale,
                    "ui-vitals-title",
                    &[
                        ("name", s.name.clone()),
                        ("level", sc_client::source_numbers::fixed(s.level.floor(), 0)),
                        (
                            "class",
                            locale.text(if s.female {
                                "ui-vitals-female"
                            } else {
                                "ui-vitals-male"
                            }),
                        ),
                    ],
                )
            }),
            Label::Hint => locale.text("ui-vitals-hint"),
            Label::Field(f) => locale.text(&format!("ui-vitals-{}", f.slug())),
            Label::Value(f) => game.stats.as_ref().map_or_else(String::new, |s| {
                if *f == Field::Insulation {
                    format!("{} clo", number(Some(s.insulation)))
                } else {
                    format!(
                        "x {}",
                        number(f.factor().and_then(|index| s.headline[index]))
                    )
                }
            }),
            Label::PopupTitle => dialog.topic.map_or_else(String::new, |f| {
                locale.text(&if f.factor().is_some() {
                    format!("ui-vitals-{}", f.slug())
                } else {
                    format!("ui-vitals-help-{}-title", f.topic())
                })
            }),
            Label::Description => dialog.topic.map_or_else(String::new, |f| {
                let key = if f.factor().is_some() {
                    format!("ui-vitals-{}-description", f.slug())
                } else {
                    format!("ui-vitals-help-{}-body", f.topic())
                };
                crate::ui::widen_word_spaces(locale.text(&key), &locale)
            }),
            Label::Names => dialog.detail.as_ref().map_or_else(String::new, |d| {
                d.rows
                    .iter()
                    .map(|r| reason(&locale, &r.reason))
                    .collect::<Vec<_>>()
                    .join("\n")
            }),
            Label::Values => dialog.detail.as_ref().map_or_else(String::new, |d| {
                d.rows
                    .iter()
                    .map(|r| format!("x {}", number(r.value)))
                    .collect::<Vec<_>>()
                    .join("\n")
            }),
            Label::TotalName => locale.text("ui-vitals-total"),
            Label::TotalValue => dialog
                .detail
                .as_ref()
                .map_or_else(String::new, |d| format!("x {}", number(d.total))),
            Label::Multipliers => locale.text("ui-vitals-multipliers"),
            Label::Ok => locale.text("ui-vitals-ok"),
        };
        if matches!(kind, Label::PopupTitle | Label::Description) {
            label_node
                .reborrow()
                .map_unchanged(|node| &mut node.width)
                .set_if_neq(Val::Px(width - 60.));
        }
        sc_i18n::native_fonts::set_text(&mut text, &value);
    }
    for (fill, mut node) in &mut fills {
        let value = game
            .stats
            .as_ref()
            .and_then(|s| fill.field.bar().map(|index| s.bars[index]))
            .unwrap_or(0.);
        let lit = |half| crate::value_bar::lit(value, 10, fill.index * 2 + half);
        node.reborrow()
            .map_unchanged(|node| &mut node.width)
            .set_if_neq(Val::Px(7. * (u8::from(lit(0)) + u8::from(lit(1))) as f32));
    }
}
