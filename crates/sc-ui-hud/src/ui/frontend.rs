use bevy::{
    audio::Volume,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    picking::{
        events::{PointerDrag, PointerState},
        hover::Hovered,
        pointer::{PointerAction, PointerButton, PointerId, PointerInput},
    },
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
    ui::{InteractionDisabled, Pressed, UiSystems},
    ui_render::prelude::UiMaterialPlugin,
};
use sc_client::{Page, Session};
use sc_i18n::i18n::Localized;

pub fn install(app: &mut App) {
    app.add_plugins(UiMaterialPlugin::<Panorama>::default())
        .add_systems(Startup, (setup, setup_panorama))
        .add_systems(Update, switch_page)
        .add_systems(Update, gameplay_click.after(super::refresh))
        .add_observer(invalidate_button_style)
        .add_systems(PostUpdate, style_buttons.before(UiSystems::Layout))
        .add_systems(Update, animate.after(super::refresh))
        .add_systems(Update, panorama_visibility.after(switch_page))
        .add_systems(Update, (scroll_motion, update_scrollbars).chain())
        .add_observer(drag_scroll_area);
}

pub fn screen() -> Node {
    Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.),
        height: Val::Percent(100.),
        ..default()
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Panorama {
    #[texture(0)]
    #[sampler(1)]
    image: Handle<Image>,
}

impl UiMaterial for Panorama {
    fn fragment_shader() -> ShaderRef {
        "shaders/frontend_panorama.wesl".into()
    }
}

fn setup_panorama(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut materials: ResMut<Assets<Panorama>>,
) {
    let image = assets
        .load_builder()
        .with_settings(|settings: &mut ImageLoaderSettings| {
            settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                ..ImageSamplerDescriptor::linear()
            });
        })
        .load("imported/Textures/Gui/Panorama.png");
    commands.spawn((
        screen(),
        MaterialNode(materials.add(Panorama { image })),
        Visibility::Hidden,
        GlobalZIndex(49),
        Pickable::IGNORE,
    ));
}

fn panorama_visibility(
    game: Res<Session>,
    mut panorama: Single<&mut Visibility, With<MaterialNode<Panorama>>>,
) {
    let visible = matches!(game.page, Page::Settings | Page::Help)
        || game.page.encyclopedia_open()
        || (!game.started && game.page != Page::Loading);
    panorama.set_if_neq(if visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum ButtonStyle {
    Neutral,
    Warm,
    Green,
    Brown,
}

fn bevel_colors(base: [u8; 3], hovered: bool, pressed: bool) -> (Color, BorderColor) {
    let scale = |k: f32| {
        Color::srgb_u8(
            (base[0] as f32 * k).round().clamp(0., 255.) as u8,
            (base[1] as f32 * k).round().clamp(0., 255.) as u8,
            (base[2] as f32 * k).round().clamp(0., 255.) as u8,
        )
    };
    let center = scale(0.60);
    let fill = if hovered && !pressed {
        center.mix(&Color::WHITE, 0.10)
    } else {
        center
    };
    let (top, left, right, bottom) = if pressed {
        (0.30, 0.45, 0.80, 1.00)
    } else {
        (1.00, 0.80, 0.45, 0.30)
    };
    (
        fill,
        BorderColor {
            top: scale(top),
            left: scale(left),
            right: scale(right),
            bottom: scale(bottom),
        },
    )
}

impl ButtonStyle {
    pub(crate) fn finish(self, hovered: bool, pressed: bool, disabled: bool) -> (Color, BorderColor) {
        let base = match self {
            Self::Neutral => [181, 172, 154],
            Self::Warm => [218, 178, 96],
            Self::Green => [50, 150, 35],
            Self::Brown => [120, 65, 30],
        };
        bevel_colors(base, hovered && !disabled, pressed && !disabled)
    }
}

pub fn button(width: f32, size: f32, style: ButtonStyle) -> impl Bundle {
    (
        style,
        Hovered::default(),
        bevel(
            Node {
                width: Val::Px(width),
                max_width: Val::Percent(100.),
                height: Val::Px(size),
                flex_shrink: 0.,
                padding: UiRect::horizontal(Val::Px(4.)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            style,
        ),
    )
}

pub const DISABLED_TEXT: Color = Color::srgb_u8(160, 160, 160);
pub const SLIDER_THUMB_SIZE: Vec2 = Vec2::new(30., 45.);

pub fn slider_thumb() -> impl Bundle {
    (
        bevel(
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(SLIDER_THUMB_SIZE.x),
                height: Val::Px(SLIDER_THUMB_SIZE.y),
                ..default()
            },
            ButtonStyle::Neutral,
        ),
        Pickable::IGNORE,
    )
}

pub(crate) fn bevel(node: Node, style: ButtonStyle) -> impl Bundle {
    let (fill, edges) = style.finish(false, false, false);
    (
        Node {
            border: UiRect::all(Val::Px(3.)),
            border_radius: BorderRadius::all(Val::Px(6.)),
            ..node
        },
        BackgroundColor(fill),
        edges,
        BoxShadow::new(
            Color::srgba_u8(0, 0, 0, 48),
            Val::Px(2.),
            Val::Px(2.),
            Val::Px(0.),
            Val::Px(0.),
        ),
    )
}

pub fn sidebar(
    parent: &mut ChildSpawnerCommands,
    title: impl Bundle,
    back: String,
    assets: &AssetServer,
) -> Entity {
    let green = ButtonStyle::Green;
    let mut back_button = Entity::PLACEHOLDER;
    parent
        .spawn(Node {
            width: Val::Px(70.),
            height: Val::Percent(100.),
            padding: UiRect::all(Val::Px(6.)),
            flex_shrink: 0.,
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(7.),
            ..default()
        })
        .with_children(|p| {
            let mut button = p.spawn((bevy::ui_widgets::Button, self::button(58., 58., green)));
            button
                .entry::<bevy::a11y::AccessibilityNode>()
                .and_modify(move |mut node| node.set_label(back));
            back_button = button.with_child(back_arrow(assets)).id();
            p.spawn((
                bevel(
                    Node {
                        flex_grow: 1.,
                        flex_basis: Val::Px(0.),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    green,
                ),
                Pickable::IGNORE,
            ))
            .with_child((
                title,
                TextFont::from_font_size(18.),
                TextLayout::no_wrap(),
                shadow(),
                UiTransform::from_rotation(Rot2::radians(-std::f32::consts::FRAC_PI_2)),
                Pickable::IGNORE,
            ));
        });
    back_button
}

#[derive(Component)]
pub struct AutoScrollbar {
    scroll: Entity,
    last_y: f32,
    visible_for: f32,
    initialized: bool,
}

pub struct ListDialog {
    pub root: Entity,
    pub backdrop: Entity,
    pub scroll: Entity,
}

pub struct ModalDialog {
    pub root: Entity,
    pub backdrop: Entity,
    pub panel: Entity,
}

pub fn dialog_frame(node: Node) -> impl Bundle {
    (
        Node {
            border: UiRect::all(Val::Px(3.)),
            border_radius: BorderRadius::all(Val::Px(6.)),
            ..node
        },
        BackgroundColor(Color::BLACK),
        BorderColor::all(Color::srgb_u8(160, 160, 160)),
    )
}

pub fn avatar_head_texture(assets: &AssetServer, skin_id: &str) -> Handle<Image> {
    let path = sc_world::player_profile::skin_texture_by_id(skin_id);
    assets.load(format!("imported/{path}"))
}

pub fn avatar_head(image: Handle<Image>, size: f32) -> (ImageNode, Node) {
    (
        ImageNode {
            image,
            rect: Some(Rect::new(7., 1., 15., 9.)),
            ..default()
        },
        Node {
            width: Val::Px(size),
            height: Val::Px(size),
            flex_shrink: 0.,
            ..default()
        },
    )
}

pub fn scroll_area(
    parent: &mut ChildSpawnerCommands,
    items: impl FnOnce(&mut ChildSpawnerCommands),
) -> Entity {
    scroll_area_with_padding(parent, UiRect::axes(Val::Px(12.), Val::Px(6.)), items)
}

pub fn scroll_area_with_padding(
    parent: &mut ChildSpawnerCommands,
    padding: UiRect,
    items: impl FnOnce(&mut ChildSpawnerCommands),
) -> Entity {
    let scroll = parent
        .spawn(Node {
            width: Val::Percent(100.),
            height: Val::Percent(100.),
            padding,
            flex_direction: FlexDirection::Column,
            overflow: Overflow::scroll_y(),
            ..default()
        })
        .with_children(items)
        .id();
    parent.spawn((
        AutoScrollbar {
            scroll,
            last_y: 0.,
            visible_for: 0.9,
            initialized: false,
        },
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(4.),
            top: Val::Px(6.),
            width: Val::Px(4.),
            height: Val::Px(0.),
            border_radius: BorderRadius::all(Val::Px(2.)),
            ..default()
        },
        BackgroundColor(Color::NONE),
        Pickable::IGNORE,
    ));
    scroll
}

#[derive(Component)]
struct ScrollMotion {
    pointer: PointerId,
    delta: f32,
    velocity: f32,
    overscroll: f32,
}

fn drag_scroll_area(
    mut event: On<PointerDrag>,
    scale: Res<UiScale>,
    active: super::panel_motion::ActivePanel,
    mut commands: Commands,
    parents: Query<&ChildOf>,
    pressed: Query<(), With<Pressed>>,
    scrollers: Query<(&Node, &ComputedNode)>,
) {
    if event.button == PointerButton::Primary
        && let Ok((node, computed)) = scrollers.get(event.entity)
        && node.overflow.y == OverflowAxis::Scroll
        && active.contains(event.entity)
    {
        let range = scroll_range(computed);
        if range <= 0. {
            return;
        }
        event.propagate(false);
        let pointer = event.pointer.id;
        let delta = event.delta.y / scale.0;
        commands
            .entity(event.entity)
            .entry::<ScrollMotion>()
            .or_insert(ScrollMotion {
                pointer,
                delta: 0.,
                velocity: 0.,
                overscroll: 0.,
            })
            .and_modify(move |mut motion| {
                motion.pointer = pointer;
                motion.delta -= delta;
            });
        if event.distance.length() > 8. {
            let target = event.original_event_target();
            for entity in std::iter::once(target)
                .chain(parents.iter_ancestors(target))
                .take_while(|&entity| entity != event.entity)
            {
                if pressed.contains(entity) {
                    commands.entity(entity).remove::<Pressed>();
                }
            }
        }
    }
}

fn scroll_motion(
    time: Res<Time<Real>>,
    pointers: Res<PointerState>,
    mut input: MessageReader<PointerInput>,
    active: super::panel_motion::ActivePanel,
    mut commands: Commands,
    mut panels: Query<(
        Entity,
        &ComputedNode,
        &InheritedVisibility,
        &Children,
        &mut ScrollPosition,
        &mut ScrollMotion,
    )>,
    mut transforms: Query<&mut UiTransform>,
) {
    let dt = time.delta_secs().min(0.1);
    let interrupt = input.read().any(|p| {
        matches!(
            p.action,
            PointerAction::Press(PointerButton::Primary)
                | PointerAction::Cancel
                | PointerAction::Scroll { .. }
        )
    });
    input.clear();
    for (entity, node, visible, children, mut scroll, mut motion) in &mut panels {
        let max = scroll_range(node);
        let dragging = pointers
            .get(motion.pointer, PointerButton::Primary)
            .is_some_and(|state| !state.dragging.is_empty());
        if interrupt {
            motion.velocity = 0.;
        }
        let mut y = scroll.y + motion.overscroll;
        if !visible.get() || !active.contains(entity) || max == 0. {
            motion.velocity = 0.;
            y = scroll.y;
        } else if dragging || motion.delta != 0. {
            let delta = std::mem::take(&mut motion.delta);
            y += delta;
            if dt > 0. {
                let speed = delta / dt;
                let rate = if speed.abs() >= motion.velocity.abs() {
                    16.
                } else {
                    20.
                };
                motion.velocity = motion.velocity.lerp(speed, (rate * dt).min(1.));
            }
        } else {
            motion.velocity *= 0.33_f32.powf(dt);
            if motion.velocity.abs() < 40. {
                motion.velocity = 0.;
            }
            y += motion.velocity * dt;
        }
        let position = y.clamp(0., max);
        let mut excess = (y - position).clamp(-50., 50.);
        if !dragging && excess != 0. {
            motion.velocity = 0.;
            excess = excess.signum() * (excess.abs() - 6. * dt * (excess.abs() + 5.)).max(0.);
        }
        scroll.y = position;
        // Bevy clamps layout scroll offsets. Translate only the excess inside the clip.
        if excess != motion.overscroll {
            for child in children {
                if let Ok(mut transform) = transforms.get_mut(*child) {
                    transform.translation.y = px(-excess);
                }
            }
            motion.overscroll = excess;
        }
        if !dragging && motion.velocity == 0. && excess == 0. {
            commands.entity(entity).remove::<ScrollMotion>();
        }
    }
}

fn scroll_range(node: &ComputedNode) -> f32 {
    ((node.content_size().y - node.size().y) * node.inverse_scale_factor()).max(0.)
}

fn list_dialog_contents(
    parent: &mut ChildSpawnerCommands,
    width: f32,
    max_list_height: f32,
    items: impl FnOnce(&mut ChildSpawnerCommands),
) -> Entity {
    let mut scroll = Entity::PLACEHOLDER;
    parent
        .spawn(dialog_frame(Node {
            width: Val::Px(width),
            max_width: Val::Percent(94.),
            max_height: Val::Vh(82.),
            flex_direction: FlexDirection::Column,
            overflow: Overflow::clip(),
            ..default()
        }))
        .with_children(|p| {
            p.spawn(Node {
                max_height: px(max_list_height),
                min_height: px(0.),
                ..default()
            })
            .with_children(|p| scroll = scroll_area(p, items));
        });
    scroll
}

/// Standalone animated modal dialog (fade/scale panel + backdrop, despawned on close).
pub fn modal_dialog(
    commands: &mut Commands,
    panel_bundle: impl Bundle,
    content: impl FnOnce(&mut ChildSpawnerCommands),
) -> ModalDialog {
    let mut backdrop = Entity::PLACEHOLDER;
    let mut panel = Entity::PLACEHOLDER;
    let root = commands
        .spawn((
            GlobalZIndex(110),
            bevy::input_focus::tab_navigation::TabGroup::modal(),
            super::panel_motion::DespawnWhenClosed,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|p| {
            backdrop = p.spawn(screen()).id();
            let mut motion = super::panel_motion::Motion::dialog();
            motion.open = true;
            panel = p.spawn((motion, panel_bundle)).with_children(content).id();
        })
        .id();
    commands
        .entity(root)
        .insert(super::panel_motion::Backdrop(panel));
    ModalDialog {
        root,
        backdrop,
        panel,
    }
}

pub fn modal_list_dialog(
    commands: &mut Commands,
    width: f32,
    height: f32,
    items: impl FnOnce(&mut ChildSpawnerCommands),
) -> ModalDialog {
    modal_dialog(
        commands,
        Node {
            max_width: Val::Percent(94.),
            max_height: Val::Percent(92.),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            ..default()
        },
        |p| {
            let scroll = list_dialog_contents(p, width, height, items);
            p.commands().entity(scroll).insert(bevy::ui_widgets::ScrollArea);
        },
    )
}

pub fn list_dialog(
    parent: &mut ChildSpawnerCommands,
    width: f32,
    height: f32,
    items: impl FnOnce(&mut ChildSpawnerCommands),
) -> ListDialog {
    let mut backdrop = Entity::PLACEHOLDER;
    let mut scroll = Entity::PLACEHOLDER;
    let root = parent
        .spawn((
            GlobalZIndex(110),
            bevy::input_focus::tab_navigation::TabGroup::modal(),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|p| {
            backdrop = p
                .spawn((BackgroundColor(Color::BLACK.with_alpha(0.52)), screen()))
                .id();
            scroll = list_dialog_contents(p, width, height, items);
        })
        .id();
    ListDialog {
        root,
        backdrop,
        scroll,
    }
}

fn update_scrollbars(
    time: Res<Time<Real>>,
    mut scrollers: Query<(&ComputedNode, &mut ScrollPosition)>,
    mut bars: Query<(&mut AutoScrollbar, &mut Node, &mut BackgroundColor)>,
) {
    let dt = time.delta_secs().min(0.1);
    for (mut bar, mut node, mut color) in &mut bars {
        let Ok((computed, mut scroll)) = scrollers.get_mut(bar.scroll) else {
            continue;
        };
        let inv = computed.inverse_scale_factor();
        let view_h = computed.size().y * inv;
        let content_h = computed.content_size().y * inv;
        let max_scroll = scroll_range(computed);
        if max_scroll <= 1. || view_h <= 12. {
            color.set_if_neq(BackgroundColor(Color::NONE));
            continue;
        }
        if scroll.y > max_scroll {
            scroll.y = max_scroll;
        }
        if !bar.initialized || (scroll.y - bar.last_y).abs() > 0.5 {
            bar.last_y = scroll.y;
            bar.visible_for = 0.9;
            bar.initialized = true;
        } else {
            bar.visible_for = (bar.visible_for - dt).max(0.);
        }
        let track = (view_h - 12.).max(1.);
        let thumb_h = (track * (view_h / content_h)).max(24.).min(track);
        let ratio = (scroll.y / max_scroll).clamp(0., 1.);
        let top = 6. + (track - thumb_h) * ratio;
        node.reborrow()
            .map_unchanged(|n| &mut n.top)
            .set_if_neq(Val::Px(top));
        node.reborrow()
            .map_unchanged(|n| &mut n.height)
            .set_if_neq(Val::Px(thumb_h));
        let alpha = 0.25 + (bar.visible_for / 0.3).clamp(0., 1.) * 0.4;
        color.set_if_neq(BackgroundColor(Color::srgba(1., 1., 1., alpha)));
    }
}

pub fn list_panel() -> impl Bundle {
    (
        Node {
            width: Val::Percent(100.),
            flex_grow: 1.,
            flex_basis: Val::Px(0.),
            flex_direction: FlexDirection::Column,
            overflow: Overflow::scroll_y(),
            border: UiRect::all(Val::Px(2.)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.05, 0.06, 0.04, 0.75)),
        BorderColor::all(Color::srgb_u8(100, 104, 100)),
    )
}

pub const ARROW_LEFT: Rect = Rect::new(497., 657., 529., 689.);
pub const ARROW_RIGHT: Rect = Rect::new(531., 657., 563., 689.);
pub const ARROW_UP: Rect = Rect::new(307., 661., 339., 693.);
pub const ARROW_DOWN: Rect = Rect::new(463., 657., 495., 689.);
pub const HELP_TOPIC_ICON: Rect = Rect::new(331., 595., 395., 659.);

pub fn arrow(assets: &AssetServer, rect: Rect) -> impl Bundle {
    arrow_sized(assets, rect, 30.)
}

pub fn arrow_sized(assets: &AssetServer, rect: Rect, size: f32) -> impl Bundle {
    (
        ImageNode {
            image: assets.load("imported/Atlases/AtlasTexture.png"),
            rect: Some(rect),
            ..default()
        },
        Node {
            width: Val::Px(size),
            height: Val::Px(size),
            ..default()
        },
        Pickable::IGNORE,
    )
}

pub fn back_arrow(assets: &AssetServer) -> impl Bundle {
    arrow(assets, ARROW_LEFT)
}

pub fn button_text(value: &str, size: f32) -> impl Bundle {
    (
        super::label(value, size),
        super::text_effects::TextOutline,
        TextLayout::no_wrap(),
    )
}

pub fn label(parent: &mut ChildSpawnerCommands, key: &'static str, size: f32) {
    parent.spawn((button_text("", size), Localized(key)));
}

pub fn shadow() -> TextShadow {
    TextShadow {
        color: Color::BLACK,
        offset: Vec2::ONE,
    }
}

type Buttons<'w, 's> = Query<
    'w,
    's,
    (
        &'static ButtonStyle,
        &'static Hovered,
        Has<Pressed>,
        Has<InteractionDisabled>,
        &'static mut BackgroundColor,
        &'static mut BorderColor,
        Option<&'static Children>,
    ),
    Or<(
        Changed<ButtonStyle>,
        Changed<Hovered>,
        Added<Pressed>,
        Added<InteractionDisabled>,
        Changed<Children>,
    )>,
>;

// Component removal must invalidate the cached appearance too.
fn invalidate_button_style(
    event: On<Remove<(Pressed, InteractionDisabled)>>,
    mut styles: Query<&mut ButtonStyle>,
) {
    if let Ok(mut style) = styles.get_mut(event.entity) {
        style.set_changed();
    }
}

fn style_buttons(
    mut buttons: Buttons,
    mut labels: Query<&mut TextColor>,
    mut icons: Query<&mut ImageNode>,
) {
    for (style, hovered, pressed, disabled, mut background, mut border, children) in &mut buttons {
        let (fill, edges) = style.finish(hovered.get(), pressed, disabled);
        background.set_if_neq(BackgroundColor(fill));
        border.set_if_neq(edges);
        if let Some(children) = children {
            let (text_color, icon_color) = if disabled {
                (DISABLED_TEXT, Color::srgb_u8(112, 112, 112))
            } else {
                (Color::WHITE, Color::WHITE)
            };
            for child in children.iter() {
                if let Ok(mut text) = labels.get_mut(child) {
                    text.set_if_neq(TextColor(text_color));
                }
                if let Ok(mut icon) = icons.get_mut(child) {
                    icon.reborrow()
                        .map_unchanged(|icon| &mut icon.color)
                        .set_if_neq(icon_color);
                }
            }
        }
    }
}

#[derive(Component)]
pub(super) struct Title;

#[derive(Component)]
struct Cover;

#[derive(Component, PartialEq, Eq)]
pub enum MenuSound {
    Music,
    Click,
}

const MENU_MUSIC: [&str; 6] = [
    "imported/Music/NativeAmericanFluteSpirit.ogg",
    "imported/Music/AloneForever.ogg",
    "imported/Music/NativeAmerican.ogg",
    "imported/Music/NativeAmericanHeart.ogg",
    "imported/Music/NativeAmericanPeaceFlute.ogg",
    "imported/Music/NativeIndianChant.ogg",
];
const BUTTON_CLICK: &str = "imported/Audio/UI/ButtonClick.wav";

pub fn click(commands: &mut Commands, assets: &AssetServer) {
    click_clip(commands, || assets.load(BUTTON_CLICK));
}

fn click_clip(commands: &mut Commands, clip: impl FnOnce() -> Handle<AudioSource>) {
    let volume = sc_audio::sound_settings::DEFAULT_VOLUME;
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    if sc_core::web_bridge::play_effect(BUTTON_CLICK, volume, 1., false) {
        return;
    }
    commands.spawn((
        MenuSound::Click,
        AudioPlayer::new(clip()),
        PlaybackSettings::DESPAWN.with_volume(Volume::Linear(volume)),
    ));
}

fn gameplay_click(
    mut commands: Commands,
    assets: Res<AssetServer>,
    game: Res<Session>,
    mut previous: Local<Option<usize>>,
) {
    let current = game.started.then_some(game.selected);
    if let (Some(selected), Some(next)) = (*previous, current)
        && game.sound
        && game.health > 0.
        && (game.playing || game.page == Page::Craft)
        && selected != next
    {
        click(&mut commands, &assets);
    }
    *previous = current;
}

#[derive(Resource)]
struct Audio {
    music: [Handle<AudioSource>; MENU_MUSIC.len()],
    click: Handle<AudioSource>,
}

fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(Audio {
        music: MENU_MUSIC.map(|path| assets.load(path)),
        click: assets.load(BUTTON_CLICK),
    });
    commands.spawn((
        Cover,
        screen(),
        BackgroundColor(Color::BLACK),
        Visibility::Hidden,
        GlobalZIndex(1100),
        Pickable::default(),
    ));
}

pub use sc_client::{MenuNavigation as Navigation, MenuSwitch as Switch};

pub fn navigate(game: &mut Session, to: Page) {
    navigate_with_click(game, to, true);
}

pub fn navigate_quietly(game: &mut Session, to: Page) {
    navigate_with_click(game, to, false);
}

fn navigate_with_click(game: &mut Session, to: Page, click: bool) {
    let settings_switch = game.started
        && matches!(
            (game.page, to),
            (Page::Pause, Page::Settings) | (Page::Settings, Page::Pause)
        );
    if (!game.started || settings_switch) && game.page != Page::Loading && to != Page::Loading {
        request_switch(game, to, click);
    } else {
        game.page = to;
    }
}

/// Wait for the cover to swap pages before releasing the loaded world.
pub fn fade_to(game: &mut Session, to: Page) -> bool {
    request_switch(game, to, false);
    game.page == to
}

fn request_switch(game: &mut Session, to: Page, click: bool) {
    let Some(nav) = game.menu_navigation.as_mut() else {
        game.page = to;
        return;
    };
    if let Some(switch) = &nav.switch {
        nav.queued = (switch.to != to).then_some((to, click));
    } else if game.page != to {
        nav.switch = Some(Switch {
            from: game.page,
            to,
            start: None,
            swapped: false,
            click,
        });
    }
}

fn active_switch(game: &Session) -> Option<&Switch> {
    game.menu_navigation.as_ref()?.switch.as_ref()
}

pub fn transitioning(game: &Session) -> bool {
    active_switch(game).is_some()
}

pub fn fading_out(game: &Session) -> bool {
    active_switch(game).is_some_and(|switch| !switch.swapped)
}

// Screen transitions advance at four times real time and swap at 50 percent.
const HALF_SWITCH: f32 = 0.125;

fn switch_page(
    mut commands: Commands,
    mut game: ResMut<Session>,
    time: Res<Time<Real>>,
    audio: Res<Audio>,
    mut cover: Single<(&mut Visibility, &mut BackgroundColor), With<Cover>>,
) {
    let now = time.elapsed_secs_f64();
    if game.menu_navigation.is_none() {
        game.menu_navigation = Some(Navigation::default());
    }
    if !transitioning(&game) {
        cover.0.set_if_neq(Visibility::Hidden);
        return;
    }
    let mut nav = game.menu_navigation.take().unwrap_or_default();
    let mut alpha = 0.;
    if nav.switch.as_ref().is_some_and(|switch| {
        game.page
            != if switch.swapped {
                switch.to
            } else {
                switch.from
            }
    }) {
        nav = Navigation::default();
    } else if let Some(switch) = &mut nav.switch {
        if switch.start.is_none() && switch.click && game.sound {
            click_clip(&mut commands, || audio.click.clone());
        }
        let elapsed = (now - *switch.start.get_or_insert(now)) as f32;
        if elapsed >= HALF_SWITCH && !switch.swapped {
            game.page = switch.to;
            switch.swapped = true;
            // Present the swap at full black even when a frame crosses the midpoint.
            switch.start = Some(now - f64::from(HALF_SWITCH));
            alpha = 1.;
        } else {
            alpha = (1. - (elapsed / HALF_SWITCH - 1.).abs()).max(0.);
            if switch.swapped && alpha <= 0. {
                nav.switch = None;
            }
        }
    }
    cover
        .1
        .set_if_neq(BackgroundColor(Color::srgba(0., 0., 0., alpha)));
    let queued = nav.switch.is_none().then(|| nav.queued.take()).flatten();
    game.menu_navigation = Some(nav);
    if let Some((to, click)) = queued {
        request_switch(&mut game, to, click);
    }
    // Block pointer input even on the first, fully transparent frame.
    cover.0.set_if_neq(if transitioning(&game) {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
}

const MENU_VOLUME: f32 = 0.36;
const MUSIC_FADE_SECONDS: f32 = 1.;

fn animate(
    mut commands: Commands,
    game: Res<Session>,
    time: Res<Time<Real>>,
    audio: Res<Audio>,
    mut titles: Query<&mut UiTransform, With<Title>>,
    mut sounds: Query<(
        Entity,
        &MenuSound,
        &mut PlaybackSettings,
        Option<&mut AudioSink>,
    )>,
    mut next_song: Local<usize>,
) {
    if !game.started && game.page == Page::Home {
        let phase = (time.elapsed_secs_f64() * 1.5).sin() as f32;
        for mut title in &mut titles {
            title.scale = Vec2::splat(1. + phase * 0.02);
        }
    }

    let mut has_track = false;
    for (entity, kind, mut settings, sink) in &mut sounds {
        if !game.sound {
            commands.entity(entity).despawn();
        } else if *kind == MenuSound::Music {
            let gain = if game.started {
                (settings.volume.to_linear() - MENU_VOLUME * time.delta_secs() / MUSIC_FADE_SECONDS)
                    .max(0.)
            } else {
                MENU_VOLUME
            };
            if gain > 0. {
                has_track = true;
                if settings.volume.to_linear() != gain {
                    let volume = Volume::Linear(gain);
                    settings.volume = volume;
                    if let Some(mut sink) = sink {
                        sink.set_volume(volume);
                    }
                }
            } else {
                commands.entity(entity).despawn();
            }
        }
    }
    if game.started || !game.sound {
        *next_song = 0;
    } else if game.page != Page::Loading && !transitioning(&game) && !has_track {
        commands.spawn((
            MenuSound::Music,
            AudioPlayer::new(audio.music[*next_song].clone()),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(MENU_VOLUME)),
        ));
        *next_song = (*next_song + 1) % audio.music.len();
    }
}

#[cfg(test)]
#[test]
fn frontend_music_and_cover_follow_menu_navigation() {
    use std::time::Duration;

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<AudioSource>()
        .init_asset_loader::<bevy::audio::AudioLoader>()
        .insert_resource(Session::from_welcome(&sc_client::client::Welcome::menu()))
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            Duration::from_millis(20),
        ));
    app.add_systems(Startup, setup)
        .add_systems(Update, (switch_page, animate).chain());
    app.update();
    let cover = |world: &mut World| {
        let (visibility, color) = world
            .query_filtered::<(&Visibility, &BackgroundColor), With<Cover>>()
            .single(world)
            .unwrap();
        (*visibility, color.0.alpha())
    };
    let playing = |world: &mut World| world.query::<&AudioPlayer>().iter(world).count();
    let music = |world: &mut World| {
        world
            .query::<(Entity, &MenuSound)>()
            .iter(world)
            .find_map(|(entity, sound)| (*sound == MenuSound::Music).then_some(entity))
    };
    let source = |world: &mut World, kind: MenuSound| {
        world
            .query::<(&MenuSound, &AudioPlayer)>()
            .iter(world)
            .find(|(sound, _)| **sound == kind)
            .and_then(|(_, player)| player.0.path())
            .map(|path| path.path().to_path_buf())
            .unwrap()
    };
    assert_eq!(cover(app.world_mut()).0, Visibility::Hidden);
    assert_eq!(playing(app.world_mut()), 1);
    let track = music(app.world_mut()).unwrap();
    assert_eq!(
        source(app.world_mut(), MenuSound::Music),
        std::path::Path::new(MENU_MUSIC[0])
    );

    navigate(&mut app.world_mut().resource_mut::<Session>(), Page::Worlds);
    app.update();
    assert_eq!(playing(app.world_mut()), 2);
    assert_eq!(
        source(app.world_mut(), MenuSound::Click),
        std::path::Path::new(BUTTON_CLICK)
    );
    for _ in 0..5 {
        app.update();
    }
    let (visibility, alpha) = cover(app.world_mut());
    assert_eq!(visibility, Visibility::Inherited);
    assert!((0. ..1.).contains(&alpha));
    assert_eq!(app.world().resource::<Session>().page, Page::Home);
    for _ in 0..2 {
        app.update();
    }
    assert_eq!(app.world().resource::<Session>().page, Page::Worlds);
    assert_eq!(cover(app.world_mut()), (Visibility::Inherited, 1.));
    for _ in 0..7 {
        app.update();
    }
    assert_eq!(cover(app.world_mut()).0, Visibility::Hidden);

    navigate_quietly(
        &mut app.world_mut().resource_mut::<Session>(),
        Page::Properties,
    );
    app.update();
    for _ in 0..4 {
        app.update();
    }
    assert!((0. ..1.).contains(&cover(app.world_mut()).1));
    assert_eq!(playing(app.world_mut()), 2);
    for _ in 0..12 {
        app.update();
    }
    assert_eq!(app.world().resource::<Session>().page, Page::Properties);

    // Opening a save's properties uses the loading page while the session is
    // still in the menu. Preserve the player itself, not just the song choice.
    for page in [Page::Loading, Page::Properties] {
        app.world_mut().resource_mut::<Session>().page = page;
        app.update();
        assert_eq!(music(app.world_mut()), Some(track));
    }

    let mut game = app.world_mut().resource_mut::<Session>();
    game.started = true;
    game.page = Page::Loading;
    app.update();
    assert_eq!(cover(app.world_mut()).0, Visibility::Hidden);
    assert_eq!(music(app.world_mut()), Some(track));
    let gain = app
        .world()
        .get::<PlaybackSettings>(track)
        .unwrap()
        .volume
        .to_linear();
    assert!((0. ..MENU_VOLUME).contains(&gain));
    for _ in 0..55 {
        app.update();
    }
    assert!(music(app.world_mut()).is_none());

    assert!(!fade_to(
        &mut app.world_mut().resource_mut::<Session>(),
        Page::Pause
    ));
    app.update();
    assert_eq!(app.world().resource::<Session>().page, Page::Loading);
    for _ in 0..7 {
        app.update();
    }
    assert_eq!(app.world().resource::<Session>().page, Page::Pause);
    assert_eq!(cover(app.world_mut()), (Visibility::Inherited, 1.));
    assert!(!fade_to(
        &mut app.world_mut().resource_mut::<Session>(),
        Page::Loading
    ));
    for _ in 0..7 {
        app.update();
    }
    assert_eq!(app.world().resource::<Session>().page, Page::Pause);
    for _ in 0..15 {
        app.update();
    }
    assert_eq!(app.world().resource::<Session>().page, Page::Loading);
    assert_eq!(cover(app.world_mut()).0, Visibility::Hidden);
}

#[cfg(test)]
#[test]
fn pause_settings_clicks_once_at_default_volume_and_escape_is_silent() {
    use std::time::Duration;

    let mut game = Session::from_welcome(&sc_client::client::Welcome::menu());
    game.started = true;
    game.playing = false;
    game.page = Page::Pause;
    game.sound = true;
    let mut client = sc_client::client::Client::dormant();
    client.connected = true;

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<AudioSource>()
        .init_asset_loader::<bevy::audio::AudioLoader>()
        .init_resource::<ButtonInput<KeyCode>>()
        .insert_resource(game)
        .insert_resource(client)
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            Duration::from_millis(20),
        ))
        .add_systems(Startup, setup)
        .add_systems(Update, (super::navigation, switch_page).chain());
    app.update();

    let settings = app
        .world_mut()
        .spawn((bevy::ui_widgets::Button, super::Action::Settings))
        .observe(super::activate)
        .id();
    let clicks = |world: &mut World| -> Vec<f32> {
        world
            .query::<(&MenuSound, &PlaybackSettings)>()
            .iter(world)
            .filter(|(sound, _)| **sound == MenuSound::Click)
            .map(|(_, playback)| playback.volume.to_linear())
            .collect()
    };

    app.world_mut()
        .trigger(bevy::ui_widgets::Activate { entity: settings });
    app.update();
    assert_eq!(
        clicks(app.world_mut()),
        vec![sc_audio::sound_settings::DEFAULT_VOLUME]
    );
    for _ in 0..14 {
        app.update();
    }
    assert_eq!(app.world().resource::<Session>().page, Page::Settings);

    // Escape from Settings -> Pause and Pause -> Playing must stay silent.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    for _ in 0..15 {
        app.update();
    }
    assert_eq!(app.world().resource::<Session>().page, Page::Pause);
    assert_eq!(clicks(app.world_mut()).len(), 1);

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    assert!(app.world().resource::<Session>().playing);
    assert_eq!(clicks(app.world_mut()).len(), 1);

    app.world_mut().resource_mut::<Session>().pause_world();
    app.world_mut().resource_mut::<Session>().sound = false;
    app.world_mut()
        .trigger(bevy::ui_widgets::Activate { entity: settings });
    app.update();
    assert_eq!(clicks(app.world_mut()).len(), 1);
}

#[test]
fn release_restores_button_border_without_a_hover_change() {
    let mut app = App::new();
    app.add_observer(invalidate_button_style)
        .add_systems(PostUpdate, style_buttons);
    let id = app
        .world_mut()
        .spawn((
            ButtonStyle::Neutral,
            Hovered::default(),
            Pressed,
            BackgroundColor::default(),
            BorderColor::default(),
        ))
        .id();
    app.update();
    let down = *app.world().get::<BorderColor>(id).unwrap();
    app.world_mut().entity_mut(id).remove::<Pressed>();
    app.update();
    let up = app.world().get::<BorderColor>(id).unwrap();
    assert_ne!(up, &down);
    assert_eq!(up, &ButtonStyle::Neutral.finish(false, false, false).1);
}
