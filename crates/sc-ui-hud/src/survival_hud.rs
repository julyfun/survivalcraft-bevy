//! Desktop HUD adapter. Slots and vital values are read from the server replica.
use crate::time_controls::MoreMenu;
use bevy::{
    prelude::*,
    ui_widgets::{Activate, Button},
};
use sc_client::{Page, Session, client::Client};
use sc_world::world_rules::Mode;

#[derive(Component)]
pub struct InventoryButton;
#[derive(Component)]
pub struct SelfViewButton;
#[derive(Component)]
pub struct ActionButton;
#[derive(Component)]
pub enum ControlLabel {
    Fixed(&'static str, &'static str),
    Action,
}

#[derive(Clone, Copy)]
enum Action {
    Edit,
    Crouch,
    Mount { mounted: bool },
}

fn action(editable: bool, client: Option<&Client>) -> Action {
    if editable {
        return Action::Edit;
    }
    match client {
        Some(c) if c.riding.is_some() || c.can_mount => Action::Mount {
            mounted: c.riding.is_some(),
        },
        _ => Action::Crouch,
    }
}

impl ControlLabel {
    fn key(&self, touch: bool, mode: Action) -> &'static str {
        let (mouse_key, touch_key) = match *self {
            Self::Fixed(mouse, touch) => (mouse, touch),
            Self::Action => match mode {
                Action::Edit => ("ui-action-edit", "ui-touch-action-edit"),
                Action::Mount { .. } => ("ui-action-mount", "ui-touch-action-mount"),
                Action::Crouch => ("ui-action-sneak", "ui-touch-action-sneak"),
            },
        };
        if touch { touch_key } else { mouse_key }
    }
}
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Back,
    Inventory,
    SelfView,
    More,
    Flight,
    Action,
}
#[derive(Component)]
pub struct RightPanel;

#[derive(Component)]
pub struct PanelChecked(pub bool);

#[derive(Component)]
pub struct InventoryIcon(pub Panel);

#[derive(Clone, Copy)]
enum Meter {
    Health,
    Food,
    Clothing(usize),
}

#[derive(Component)]
pub struct VitalHalf {
    meter: Meter,
    index: u8,
}

const HEART_PITCH: f32 = 14.;
const GEAR_CELLS: u8 = 3;

impl Meter {
    fn offset(self, index: u8) -> Vec2 {
        let i = f32::from(index);
        match self {
            Self::Food => Vec2::new(13.5 * i - 0.75, 0.),
            Self::Health => Vec2::new(HEART_PITCH * i - 0.5, 0.),
            Self::Clothing(slot) => {
                // Reserve all four groups. The second helmet is over the first heart.
                let column = slot as f32 * f32::from(GEAR_CELLS) + i - 1.;
                Vec2::new(HEART_PITCH * column - 0.5, -17.)
            }
        }
    }

    fn spawn(self, parent: &mut ChildSpawnerCommands, atlas: &Handle<Image>) {
        let (count, x, y, tint) = match self {
            Self::Health => (10, 567., 201., Color::srgb_u8(224, 24, 0)),
            Self::Food => (10, 567., 183., Color::srgb_u8(150, 170, 190)),
            Self::Clothing(slot) => (GEAR_CELLS, slot as f32 * 15., 0., Color::NONE),
        };
        let sprite = |color| ImageNode {
            image: atlas.clone(),
            rect: Some(Rect::new(x, y, x + 15., y + 16.)),
            color,
            ..default()
        };
        for index in 0..count {
            let pos = self.offset(index);
            let bounds = Node {
                position_type: PositionType::Absolute,
                width: px(15.),
                height: px(16.),
                ..default()
            };
            // Keep the background whole under a clipped fill to avoid seams at fractional DPI.
            parent
                .spawn((
                    sprite(Color::srgb_u8(64, 64, 64)),
                    Node {
                        left: px(pos.x),
                        top: px(pos.y),
                        ..bounds.clone()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|icon| {
                    icon.spawn((
                        VitalHalf { meter: self, index },
                        Node {
                            overflow: Overflow::clip(),
                            ..bounds.clone()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_child((sprite(tint), bounds, Pickable::IGNORE));
                });
        }
    }
}

fn clothing_meter(value: u32) -> Option<(f32, Color)> {
    let garment = sc_world::clothing::garment(value)?;
    let base: [u8; 3] = match garment.index {
        0 | 1 | 37 => [214, 203, 185],                    // worn cloth
        2 => [163, 185, 208],                             // mail
        3 | 4 | 9 | 10 => [223, 236, 249],                // iron
        5 | 8 | 11 | 12 | 29 | 31 | 32 => [213, 138, 77], // leather
        6 | 7 | 18 => [192, 157, 122],                    // fur
        13..=17 | 24..=26 | 30 => [255, 248, 226],        // cotton
        19..=22 => [99, 205, 255],                        // diamond
        23 | 28 => [232, 185, 93],                        // wood
        27 => [136, 144, 159],                            // cavalry boots
        33..=36 => [249, 117, 75],                        // copper
        _ => return None,
    };
    let dye = sc_render::clothing_view::geometry()
        .ok()?
        .fabric_tint(value);
    // Lift dark dyes above the empty grey cells while preserving their hue.
    let [r, g, b] = std::array::from_fn(|i| {
        72_f32
            .lerp(f32::from(base[i]), f32::from(dye[i]) / 255.)
            .round() as u8
    });
    Some((
        crate::inventory_ui::durability(value)?,
        Color::srgb_u8(r, g, b),
    ))
}

fn fill_width(remaining: f32) -> Val {
    px(if remaining > 0.5 {
        15.
    } else if remaining > 0. {
        7.5
    } else {
        0.
    })
}

#[derive(Component)]
pub struct VitalRoot;
#[derive(Component)]
pub struct VitalRow;
#[derive(Component)]
pub struct LevelLabel;

fn ready(game: &Session) -> bool {
    game.started
        && game.health > 0.
        && game.intro.is_none()
        && !game
            .sleep
            .as_ref()
            .is_some_and(sc_world::sleep::View::blocked)
}

pub fn available(game: &Session) -> bool {
    ready(game) && (game.playing || game.page.inventory_open())
}

pub fn visible(game: &Session) -> bool {
    ready(game) && game.world_view_visible()
}

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub(crate) use crate::web_error_ui::blocks_input as input_blocked;
#[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
pub(crate) fn input_blocked() -> bool {
    false
}

/// Mouse release is shared by desktop HUD controls in every game mode.
pub fn pointer_requested(game: &Session, keys: &ButtonInput<KeyCode>) -> bool {
    input_blocked()
        || (available(game)
            && game.playing
            && (keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight)))
}

pub fn control_label(label: ControlLabel, justify: Justify, node: Node) -> impl Bundle {
    (
        Text::default(),
        sc_i18n::i18n::Localized(label.key(false, Action::Crouch)),
        label,
        TextFont {
            font_size: FontSize::Px(13.),
            ..default()
        },
        TextColor(Color::WHITE),
        crate::ui::text_effects::TextOutline,
        TextLayout::default().with_justify(justify),
        TextShadow {
            offset: Vec2::ONE,
            color: Color::BLACK,
        },
        node,
        Pickable::IGNORE,
    )
}

fn column(commands: &mut Commands, right: bool) -> Entity {
    commands
        .spawn((
            sc_client::bridge::WorldScoped,
            Node {
                position_type: PositionType::Absolute,
                left: if right { Val::Auto } else { px(0.) },
                right: if right { px(0.) } else { Val::Auto },
                top: px(8.),
                flex_direction: FlexDirection::Column,
                align_items: if right {
                    AlignItems::End
                } else {
                    AlignItems::Start
                },
                row_gap: px(6.),
                ..default()
            },
            Pickable::IGNORE,
            ZIndex(30),
        ))
        .id()
}

fn panel_button<'a>(
    commands: &'a mut Commands,
    parent: Entity,
    right: bool,
    label: Option<ControlLabel>,
) -> EntityCommands<'a> {
    let mut button = commands.spawn((
        ChildOf(parent),
        Button,
        Node {
            width: px(64.),
            height: px(64.),
            display: Display::None,
            ..default()
        },
    ));
    if let Some(label) = label {
        button.with_child(control_label(
            label,
            if right { Justify::Right } else { Justify::Left },
            Node {
                position_type: PositionType::Absolute,
                top: px(16.),
                left: if right { Val::Auto } else { px(72.) },
                right: if right { px(72.) } else { Val::Auto },
                width: px(240.),
                ..default()
            },
        ));
    }
    button
}

fn atlas_icon(atlas: &Handle<Image>, panel: Panel) -> impl Bundle {
    (
        InventoryIcon(panel),
        ImageNode::new(atlas.clone()).with_mode(NodeImageMode::Stretch),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100.),
            height: percent(100.),
            ..default()
        },
        Pickable::IGNORE,
    )
}

// Build both states as complete sprites. Separate UI strips can overlap at fractional scales.
fn panel_frames(atlas: &Image) -> Option<Image> {
    use bevy::render::render_resource::{Extent3d, TextureDimension};
    let mut pixels = Vec::with_capacity(128 * 64 * 4);
    let data = atlas.data.as_deref()?;
    for pressed in [false, true] {
        let origin = icon_rect(Panel::More, pressed, Action::Crouch)
            .min
            .as_uvec2();
        for y in 0..64 {
            // The edge is straight through the three dots.
            let row = if (27..37).contains(&y) { 26 } else { y };
            let start = (((origin.y + row) * atlas.width() + origin.x) * 4) as usize;
            pixels.extend_from_slice(data.get(start..start + 64 * 4)?);
        }
    }
    Some(Image::new(
        Extent3d {
            width: 64,
            height: 128,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        atlas.texture_descriptor.format,
        default(),
    ))
}

pub fn right_button<'a>(
    commands: &'a mut Commands,
    parent: Entity,
    assets: &AssetServer,
    label: ControlLabel,
    glyph: ImageNode,
) -> EntityCommands<'a> {
    let atlas = assets.load("imported/Atlases/AtlasTexture.png");
    let mut button = panel_button(commands, parent, true, Some(label));
    button
        .insert(PanelChecked(false))
        .with_child(atlas_icon(&atlas, Panel::More))
        .with_child((
            glyph,
            Node {
                width: px(56.),
                height: px(56.),
                margin: UiRect::all(px(4.)),
                ..default()
            },
            Pickable::IGNORE,
        ));
    button
}

pub fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    let atlas = assets.load("imported/Atlases/AtlasTexture.png");
    let left = column(&mut commands, false);
    let right = column(&mut commands, true);
    for panel in [
        Panel::Back,
        Panel::SelfView,
        Panel::Inventory,
        Panel::More,
        Panel::Flight,
        Panel::Action,
    ] {
        let label = match panel {
            Panel::Back => Some(ControlLabel::Fixed("ui-hud-escape", "ui-touch-hud-escape")),
            Panel::SelfView => Some(ControlLabel::Fixed(
                "ui-self-view-entry",
                "ui-touch-self-view-entry",
            )),
            Panel::Inventory => Some(ControlLabel::Fixed(
                "ui-inventory-entry",
                "ui-touch-inventory-entry",
            )),
            Panel::Flight => Some(ControlLabel::Fixed(
                "ui-action-flight",
                "ui-touch-action-flight",
            )),
            Panel::Action => Some(ControlLabel::Action),
            Panel::More => None,
        };
        let parent = if matches!(panel, Panel::More | Panel::Flight | Panel::Action) {
            right
        } else {
            left
        };
        let mut button = panel_button(&mut commands, parent, parent == right, label);
        button
            .insert(panel)
            .with_child(atlas_icon(&atlas, panel))
            .observe(activate);
        match panel {
            Panel::SelfView => {
                button.insert(SelfViewButton);
            }
            Panel::Inventory => {
                button.insert(InventoryButton);
            }
            Panel::Action => {
                button.insert(ActionButton);
            }
            Panel::More => {
                button.insert(Name::new("More actions"));
            }
            Panel::Flight => {
                button.insert(Name::new("Creative flight"));
            }
            Panel::Back => {}
        }
    }
    commands.entity(right).insert(RightPanel);
    // Original centered StackPanel: health, temperature, level, food. Margins
    // belong to each widget; the complete measured row is centered together.
    let row = commands
        .spawn((
            sc_client::bridge::WorldScoped,
            VitalRow,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(50.),
                bottom: Val::Px(76.),
                height: Val::Px(16.),
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            UiTransform::from_translation(Val2::percent(-50., 0.)),
            ZIndex(15),
            Pickable::IGNORE,
        ))
        .id();
    let gear = assets.load("ui/armor_vitals.png");
    for food in [false, true] {
        let root = commands
            .spawn((
                VitalRoot,
                Node {
                    width: Val::Px(if food { 135. } else { 140. }),
                    height: Val::Px(16.),
                    margin: UiRect::horizontal(Val::Px(8.)),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|p| {
                if food {
                    Meter::Food.spawn(p, &atlas);
                } else {
                    Meter::Health.spawn(p, &atlas);
                    for slot in 0..4 {
                        Meter::Clothing(slot).spawn(p, &gear);
                    }
                }
            })
            .id();
        commands.entity(row).add_child(root);
        if !food {
            let level = commands
                .spawn((
                    LevelLabel,
                    crate::ui::text("", 12.),
                    TextColor(Color::WHITE),
                    crate::ui::text_effects::TextOutline::with_shadow(),
                    Node {
                        margin: UiRect::horizontal(Val::Px(8.)),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .id();
            commands.entity(row).add_child(level);
        }
    }
}

#[expect(clippy::too_many_arguments, reason = "HUD input and UI audio")]
pub fn activate(
    event: On<Activate>,
    buttons: Query<&Panel>,
    mut game: ResMut<Session>,
    mut client: ResMut<Client>,
    mut commands: Commands,
    assets: Option<Res<AssetServer>>,
    mut editor: Option<ResMut<crate::edit_ui::State>>,
    stats: Option<Res<crate::vital_stats_ui::DialogState>>,
    category: Option<Res<crate::creative_ui::CategoryDialog>>,
    more: Option<ResMut<MoreMenu>>,
) {
    let Ok(&panel) = buttons.get(event.entity) else {
        return;
    };
    if panel == Panel::Back
        && let Some(editor) = editor.as_deref_mut()
        && editor.external_block().is_some()
    {
        editor.request();
        return;
    }
    if (!available(&game) && !matches!(panel, Panel::More))
        || (matches!(panel, Panel::More) && !crate::time_controls::more_visible(&game))
        || editor.as_deref().is_some_and(crate::edit_ui::State::blocks)
        || stats.is_some_and(|s| s.open())
        || category.is_some_and(|d| d.open)
    {
        return;
    }
    match panel {
        Panel::More => {
            if let Some(mut more) = more
                && crate::time_controls::more_visible(&game)
            {
                more.open = !more.open;
            }
        }
        Panel::Flight => {
            client.input.toggle_flight |= game.playing && game.rules.mode == Mode::Creative;
        }
        Panel::Back => {
            if game.map_open {
                game.map_open = false;
            } else if game.page.inventory_open() {
                game.close_crafting(&mut client);
            } else {
                game.pause_world();
            }
        }
        Panel::Action => match action(editor.as_deref().is_some_and(|e| e.editable), Some(&client))
        {
            Action::Edit => {
                if let Some(mut editor) = editor {
                    editor.request();
                }
            }
            Action::Mount { .. } => client.input.toggle_mount |= game.playing,
            Action::Crouch => client.input.toggle_crouch |= game.playing,
        },
        Panel::Inventory | Panel::SelfView => {
            game.inventory_panel(&mut client, panel == Panel::SelfView);
        }
    }
    if game.sound
        && let Some(assets) = assets
    {
        crate::ui::frontend::click(&mut commands, &assets);
    }
}

type VitalRows<'w, 's> =
    Query<'w, 's, &'static mut Node, (With<VitalRow>, Without<Panel>, Without<VitalHalf>)>;
#[expect(
    clippy::too_many_arguments,
    reason = "replicated HUD controls and the original four-widget status row"
)]
pub fn update(
    game: Res<Session>,
    mut buttons: Query<(&Panel, &mut Node)>,
    states: Query<(Has<bevy::ui::Pressed>, Option<&PanelChecked>), With<Button>>,
    mut images: Query<(&ChildOf, &InventoryIcon, &mut ImageNode)>,
    mut textures: ResMut<Assets<Image>>,
    mut frames: Local<Option<Handle<Image>>>,
    mut bars: Query<(&VitalHalf, &mut Node, &ChildOf, &Children), Without<Panel>>,
    mut sprites: Query<(&mut Visibility, &mut ImageNode), Without<InventoryIcon>>,
    mut labels: Query<(&ControlLabel, &mut sc_i18n::i18n::Localized)>,
    mut row: VitalRows,
    mut level: Query<&mut Text, With<LevelLabel>>,
    locale: Res<sc_i18n::i18n::I18n>,
    client: Option<Res<Client>>,
    editor: Option<Res<crate::edit_ui::State>>,
    options: Option<Res<sc_client::options::Options>>,
    more: Option<Res<MoreMenu>>,
) {
    let ui_page = game.world_ui_page();
    let show_hud = visible(&game);
    let creative = game.rules.mode == Mode::Creative;
    // Reconciliation can roll a predicted toggle back while the input is in flight.
    let (flying, crouching) = client.as_ref().map_or((false, false), |client| {
        client.prediction.confirmed_stance()
    });
    for mut node in &mut row {
        node.reborrow()
            .map_unchanged(|node| &mut node.display)
            .set_if_neq(if show_hud && game.survival {
                Display::Flex
            } else {
                Display::None
            });
    }
    for mut label in &mut level {
        let mut args = fluent_bundle::FluentArgs::new();
        args.set("level", game.personal_crafting.level.floor() as u32);
        let value = locale.format("ui-hud-level", Some(&args));
        sc_i18n::native_fonts::set_text(&mut label, &value);
    }
    let mode = action(editor.is_some_and(|s| s.editable), client.as_deref());
    let touch =
        options.is_some_and(|options| options.controls == sc_client::options::Controls::Touch);
    let reload_key = matches!(mode, Action::Mount { .. })
        && client.as_deref().is_some_and(|c| c.reload_key(&game));
    for (kind, mut label) in &mut labels {
        let key = kind.key(
            touch || (reload_key && matches!(kind, ControlLabel::Action)),
            mode,
        );
        if label.0 != key {
            label.0 = key;
        }
    }
    for (panel, mut node) in &mut buttons {
        let show = match panel {
            Panel::More => crate::time_controls::more_visible(&game),
            Panel::Flight => show_hud && creative,
            _ => show_hud,
        };
        node.reborrow()
            .map_unchanged(|node| &mut node.display)
            .set_if_neq(if show { Display::Flex } else { Display::None });
    }
    for (parent, icon, mut image) in &mut images {
        let Ok((pressed, custom)) = states.get(parent.parent()) else {
            continue;
        };
        let checked = match icon.0 {
            Panel::SelfView => ui_page == Page::Craft && game.clothing_open,
            Panel::Inventory => ui_page == Page::Craft && !game.clothing_open,
            Panel::More => more.as_deref().is_some_and(|menu| menu.open),
            Panel::Flight => flying,
            Panel::Action => match mode {
                Action::Edit => false,
                Action::Mount { mounted } => mounted,
                Action::Crouch => crouching,
            },
            Panel::Back => false,
        };
        let rect = if let Some(custom) = custom {
            let handle = if let Some(handle) = frames.as_ref() {
                handle
            } else {
                let Some(sprites) = textures.get(&image.image).and_then(panel_frames) else {
                    continue;
                };
                frames.insert(textures.add(sprites))
            };
            if image.image != *handle {
                image.image = handle.clone();
            }
            let top = if pressed || custom.0 { 64. } else { 0. };
            Rect::new(0., top, 64., top + 64.)
        } else {
            icon_rect(icon.0, pressed || checked, mode)
        };
        image
            .reborrow()
            .map_unchanged(|image| &mut image.rect)
            .set_if_neq(Some(rect));
    }
    let clothing: [_; 4] = std::array::from_fn(|i| clothing_meter(game.clothes.slot(i).value));
    for (half, mut node, background, fill) in &mut bars {
        let cells = match half.meter {
            Meter::Health => game.health.clamp(0., 1.) * 10.,
            Meter::Food => game.food.clamp(0., 1.) * 10.,
            Meter::Clothing(slot) => {
                let Ok([(mut visibility, _), (_, mut sprite)]) =
                    sprites.get_many_mut([background.parent(), fill[0]])
                else {
                    continue;
                };
                let Some((remaining, color)) = clothing[slot] else {
                    visibility.set_if_neq(Visibility::Hidden);
                    continue;
                };
                visibility.set_if_neq(Visibility::Inherited);
                sprite
                    .reborrow()
                    .map_unchanged(|s| &mut s.color)
                    .set_if_neq(color);
                remaining * f32::from(GEAR_CELLS)
            }
        };
        node.reborrow()
            .map_unchanged(|node| &mut node.width)
            .set_if_neq(fill_width(cells - f32::from(half.index)));
    }
}
fn icon_rect(panel: Panel, pressed: bool, mode: Action) -> Rect {
    match (panel, pressed) {
        (Panel::Back, false) => Rect::new(199., 491., 263., 555.),
        (Panel::Back, true) => Rect::new(265., 491., 329., 555.),
        (Panel::Inventory, false) => Rect::new(1., 587., 65., 651.),
        (Panel::Inventory, true) => Rect::new(133., 491., 197., 555.),
        (Panel::SelfView, false) => Rect::new(67., 521., 131., 585.),
        (Panel::SelfView, true) => Rect::new(331., 529., 395., 593.),
        (Panel::More, false) => Rect::new(339., 463., 403., 527.),
        (Panel::More, true) => Rect::new(67., 455., 131., 519.),
        (Panel::Flight, false) => Rect::new(397., 529., 461., 593.),
        (Panel::Flight, true) => Rect::new(463., 529., 527., 593.),
        (Panel::Action, false) if matches!(mode, Action::Edit) => Rect::new(199., 557., 263., 621.),
        (Panel::Action, true) if matches!(mode, Action::Edit) => Rect::new(133., 557., 197., 621.),
        (Panel::Action, false) if matches!(mode, Action::Mount { .. }) => {
            Rect::new(1., 455., 65., 519.)
        }
        (Panel::Action, true) if matches!(mode, Action::Mount { .. }) => {
            Rect::new(207., 425., 271., 489.)
        }
        (Panel::Action, false) => Rect::new(273., 425., 337., 489.),
        (Panel::Action, true) => Rect::new(529., 529., 593., 593.),
    }
}

#[test]
fn clothing_palette_covers_the_catalog_and_respects_dye() {
    for garment in sc_world::clothing::garments() {
        let value = 203 | (garment.index << 14);
        assert!(clothing_meter(value).is_some(), "{}", garment.name);
    }
    let shirt = 203 | (13 << 14);
    assert_ne!(clothing_meter(shirt), clothing_meter(shirt | (9 << 26)));
    assert_eq!(Meter::Clothing(0).offset(1).x, Meter::Health.offset(0).x);
    assert_eq!(Meter::Clothing(3).offset(1).x, Meter::Health.offset(9).x);
}

#[test]
fn clothing_cells_follow_the_outer_layer_and_empty_from_the_right() {
    use bevy::ecs::system::RunSystemOnce;
    let mut world = World::new();
    let mut game = Session::from_welcome(&sc_client::client::Welcome::menu());
    let shirt = 203 | (13 << 14) | (9 << 26);
    let iron = 203 | (3 << 14);
    game.clothes.layers[1] = vec![shirt, iron];
    world.insert_resource(game);
    world.init_resource::<Assets<Image>>();
    world.insert_resource(sc_i18n::i18n::I18n::new(Some("en-US"), None).unwrap());
    world
        .run_system_once(|mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|p| {
                Meter::Clothing(1).spawn(p, &Handle::default());
            });
        })
        .unwrap();
    let check = |world: &mut World, expected: Option<Color>, halves: u32| {
        world.run_system_once(update).unwrap();
        let mut cells = world.query::<(&VitalHalf, &Node, &ChildOf, &Children)>();
        assert_eq!(cells.iter(world).count(), 3);
        for (half, clip, parent, fill) in cells.iter(world) {
            let visibility = world.get::<Visibility>(parent.parent()).unwrap();
            assert_eq!(*visibility == Visibility::Hidden, expected.is_none());
            if let Some(color) = expected {
                let visible = halves.saturating_sub(2 * u32::from(half.index)).min(2);
                assert_eq!(world.get::<ImageNode>(fill[0]).unwrap().color, color);
                assert_eq!(clip.width, px(visible as f32 * 7.5));
            }
        }
    };
    for damage in 0..=15 {
        world.resource_mut::<Session>().clothes.layers[1][1] =
            sc_world::item_damage::set(iron, damage);
        check(
            &mut world,
            Some(clothing_meter(iron).unwrap().1),
            ((15 - damage) * 6).div_ceil(15),
        );
    }
    world.resource_mut::<Session>().clothes.layers[1].pop();
    check(&mut world, Some(clothing_meter(shirt).unwrap().1), 6);
    world.resource_mut::<Session>().clothes.layers[1].pop();
    check(&mut world, None, 0);
}
