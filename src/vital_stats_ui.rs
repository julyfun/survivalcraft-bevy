//! Client presentation and logical requests for the original vital stats panel.
use crate::{
    Page, Session, bitmap_ui::BitmapText, level_details::Reason, protocol::Intent,
    vital_stats::FactorView,
};
use bevy::{
    input::mouse::{AccumulatedMouseScroll, MouseScrollUnit},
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
    (&'static Label, &'static mut BitmapText, &'static mut Node),
    (Without<DialogBox>, Without<FactorOnly>),
>;
#[derive(Component)]
pub(crate) struct Half {
    field: Field,
    index: usize,
}
#[derive(Component)]
pub(crate) struct DialogRoot;
#[derive(Component)]
pub(crate) struct DialogBox;
#[derive(Component)]
pub(crate) struct Scroll;
#[derive(Component)]
pub(crate) struct FactorOnly;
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
    p.spawn((
        label,
        BitmapText {
            anchor,
            autosize: false,
            ..BitmapText::new("", font)
        },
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
pub fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    commands
        .spawn((
            Panel,
            Visibility::Hidden,
            ZIndex(12),
            Node {
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                position_type: PositionType::Absolute,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.025, 0.02, 0.55)),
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
                            BitmapText {
                                underlined: true,
                                anchor: Vec2::new(1., 0.5),
                                autosize: false,
                                ..BitmapText::new("", 18)
                            },
                            TextColor(Color::srgb_u8(64, 192, 64)),
                            node(0., 0., 110., 21.488),
                            Pickable::IGNORE,
                        ));
                    })
                    .observe(activate);
                    p.spawn(node(x + 120., y, 148., 36.)).with_children(|p| {
                        button_skin(p, "vital-frame");
                        if field.bar().is_some() {
                            for (index, quad) in crate::value_bar::halves(
                                0.,
                                10,
                                Vec2::new(14., 28.),
                                Vec2::splat(4.),
                                [Vec2::new(567., 51.), Vec2::new(583., 83.)],
                                [255; 4],
                                [48, 48, 48, 80],
                            )
                            .into_iter()
                            .enumerate()
                            {
                                p.spawn((
                                    Half { field, index },
                                    ImageNode {
                                        image: assets.load("imported/Atlases/AtlasTexture.png"),
                                        rect: Some(Rect::from_corners(quad.uv[0], quad.uv[2])),
                                        color: Color::srgba_u8(
                                            quad.color[0],
                                            quad.color[1],
                                            quad.color[2],
                                            quad.color[3],
                                        ),
                                        ..default()
                                    },
                                    node(
                                        quad.position[0].x,
                                        quad.position[0].y,
                                        quad.position[2].x - quad.position[0].x,
                                        quad.position[2].y - quad.position[0].y,
                                    ),
                                    Pickable::IGNORE,
                                ));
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
            p.spawn(Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(0.),
                ..default()
            })
            .with_children(|p| {
                for i in 0..10 {
                    crate::inventory_ui::cell(p, i, 72.);
                }
            });
        });
    commands
        .spawn((
            DialogRoot,
            Button,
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
            BackgroundColor(Color::srgba(0., 0., 0., 192. / 255.)),
        ))
        .with_children(|p| {
            p.spawn((
                DialogBox,
                Node {
                    width: Val::Px(700.),
                    height: Val::Px(360.),
                    ..default()
                },
            ))
            .with_children(|p| {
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
                .with_children(|p| {
                    p.spawn((
                        Label::Description,
                        BitmapText {
                            wrap_width: Some(640.),
                            anchor: Vec2::new(0.5, 0.),
                            ..BitmapText::new("", 18)
                        },
                        TextColor(Color::srgb_u8(128, 128, 128)),
                        Node {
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
                                BitmapText {
                                    wrap_width: Some(200.),
                                    anchor: Vec2::new(1., 0.),
                                    autosize: true,
                                    ..BitmapText::new("", 18)
                                },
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
                                BitmapText {
                                    wrap_width: Some(200.),
                                    anchor: Vec2::new(0.5, 0.),
                                    ..BitmapText::new("", 18)
                                },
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
        });
}
fn activate(
    event: On<Activate>,
    actions: Query<&Action>,
    mut game: ResMut<Session>,
    mut client: ResMut<crate::client::Client>,
    mut dialog: ResMut<DialogState>,
    mut gesture: ResMut<crate::inventory_ui::Gesture>,
    voltage: Option<Res<crate::voltage_ui::State>>,
) {
    if voltage.as_ref().is_some_and(|v| v.blocks()) {
        return;
    }
    let Ok(action) = actions.get(event.entity) else {
        return;
    };
    if matches!(action, Action::Entry) && game.page == Page::Craft && game.clothing_open {
        game.page = Page::Stats;
        game.clothing_open = false;
        game.playing = false;
        game.stats = None;
        *gesture = Default::default();
        dialog.close();
        client.queue(Intent::CloseCrafting);
        client.queue(Intent::InspectStats);
        return;
    }
    if game.page != Page::Stats {
        return;
    }
    if matches!(action, Action::Ok) {
        dialog.close();
        return;
    }
    if dialog.open() {
        return;
    }
    match *action {
        Action::Link(field) => {
            if let Some(stats) = &game.stats {
                dialog.topic = Some(field);
                dialog.detail = field.factor().map(|i| stats.details[i].clone());
                dialog.reset_scroll = true;
            }
        }
        Action::Choke => client.queue(Intent::Choke),
        _ => {}
    }
}
pub fn navigation(
    mut game: ResMut<Session>,
    mut client: ResMut<crate::client::Client>,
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
    if game.health <= 0. || game.sleep.as_ref().is_some_and(super::sleep::View::blocked) {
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
        let maximum = ((viewport.0.content_size().y - viewport.0.size().y)
            * viewport.0.inverse_scale_factor())
        .max(0.);
        viewport.1.0.y = (viewport.1.0.y - scroll.delta.y * step).clamp(0., maximum);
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
fn format(locale: &crate::i18n::I18n, key: &str, args: &[(&str, String)]) -> String {
    let mut values = FluentArgs::new();
    for (k, v) in args {
        values.set(*k, v.as_str());
    }
    crate::i18n::without_isolation(&locale.format(key, Some(&values)))
}
fn number(value: Option<f32>) -> String {
    crate::source_numbers::fixed(value.unwrap_or(f32::INFINITY), 2)
}
fn reason(locale: &crate::i18n::I18n, r: &Reason) -> String {
    match *r {
        Reason::Class(f) => locale.text(if f {
            "ui-vitals-female"
        } else {
            "ui-vitals-male"
        }),
        Reason::Level(v) => format(
            locale,
            "ui-vitals-factor-level",
            &[("level", crate::source_numbers::fixed(v, 0))],
        ),
        Reason::Stamina(v) => format(
            locale,
            "ui-vitals-factor-stamina",
            &[("percent", crate::source_numbers::fixed(v, 0))],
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
            let name = crate::clothing::garment(v).map_or("", |garment| garment.name.as_str());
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
    locale: Res<crate::i18n::I18n>,
    dialog: Res<DialogState>,
    mut panel: Single<&mut Visibility, (With<Panel>, Without<DialogRoot>)>,
    mut popup: Single<&mut Visibility, (With<DialogRoot>, Without<Panel>)>,
    mut box_node: Single<(Entity, &mut Node), With<DialogBox>>,
    mut labels: Labels,
    mut halves: Query<(&Half, &mut ImageNode)>,
    mut factors: Single<&mut Node, (With<FactorOnly>, Without<DialogBox>)>,
    mut skin: Query<(&ChildOf, &mut crate::inventory_skin::Skin)>,
) {
    **panel = if game.page == Page::Stats {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    **popup = if game.page == Page::Stats && dialog.open() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let width = if dialog.detail.is_some() { 600. } else { 700. };
    let height = if dialog.detail.is_some() { 380. } else { 360. };
    box_node.1.width = Val::Px(width);
    box_node.1.height = Val::Px(height);
    factors.display = if dialog.detail.is_some() {
        Display::Flex
    } else {
        Display::None
    };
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
    for (kind, mut text, mut label_node) in &mut labels {
        let value = match kind {
            Label::Title => game.stats.as_ref().map_or_else(String::new, |s| {
                format(
                    &locale,
                    "ui-vitals-title",
                    &[
                        ("name", s.name.clone()),
                        ("level", crate::source_numbers::fixed(s.level.floor(), 0)),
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
                locale.text(&if f.factor().is_some() {
                    format!("ui-vitals-{}-description", f.slug())
                } else {
                    format!("ui-vitals-help-{}-body", f.topic())
                })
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
        if matches!(kind, Label::PopupTitle) {
            label_node.width = Val::Px(width - 60.);
        }
        if matches!(kind, Label::Description) {
            let desired = Some(width - 60.);
            if text.wrap_width != desired {
                text.wrap_width = desired;
            }
        }
        if text.value != value {
            text.value = value;
        }
    }
    for (half, mut image) in &mut halves {
        let value = game
            .stats
            .as_ref()
            .and_then(|s| half.field.bar().map(|index| s.bars[index]))
            .unwrap_or(0.);
        let lit = match half.field {
            Field::Health => [160, 32, 0, 255],
            Field::Stamina => [0, 128, 0, 255],
            Field::Food => [112, 64, 0, 255],
            Field::Sleep => [112, 112, 136, 255],
            Field::Temperature => [0, 96, 255, 255],
            Field::Wetness => [0, 0, 128, 255],
            _ => [255, 208, 128, 255],
        };
        let color = if crate::value_bar::lit(value, 10, half.index as u32) {
            lit
        } else {
            [48, 48, 48, 80]
        };
        image.color = Color::srgba_u8(color[0], color[1], color[2], color[3]);
        image.rect = Some(Rect::new(
            if half.index % 2 == 0 { 567. } else { 575. },
            51.,
            if half.index % 2 == 0 { 575. } else { 583. },
            83.,
        ));
    }
}
