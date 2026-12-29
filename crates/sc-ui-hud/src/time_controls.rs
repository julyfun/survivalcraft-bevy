//! Creative controls share one mouse/touch path and dispatch intents to the authority.
use crate::{messages_ui::ChatComposer, survival_hud};
use bevy::{
    prelude::*,
    ui_widgets::{Activate, Button},
};
use sc_client::{
    Page, Session,
    client::Client,
    keybindings::{self, ActionSpec, Context},
    options::Options,
};
use sc_world::{protocol::Intent, world_rules::Mode};

#[derive(Component)]
pub struct MoreContents;

#[derive(Component)]
pub struct ChatIcons([Handle<Image>; 2]);

pub struct MoreActionSpec {
    pub option: &'static sc_world::extensions::WorldOption,
    pub action: &'static ActionSpec,
    pub icon: fn() -> Image,
}

pub struct LocalActionSpec {
    pub action: &'static ActionSpec,
    pub icon: &'static str,
    pub activate: fn(&mut Session, &mut Client),
}

#[derive(Component, Clone, Copy)]
pub enum MoreAction {
    Precipitation,
    Fog,
    Lightning,
    Time,
    Camera,
    Chat,
    Extension(&'static MoreActionSpec),
    Local(&'static LocalActionSpec),
}

#[derive(Resource, Default)]
pub struct MoreMenu {
    pub open: bool,
    extensions: Vec<MoreAction>,
}

impl MoreMenu {
    pub fn register_local(app: &mut App, spec: &'static LocalActionSpec) {
        assert_eq!(spec.action.context, Context::Gameplay);
        let world = app.world_mut();
        if !world.resource::<Options>().keybindings.actions().any(|a| a.id == spec.action.id) {
            world.resource_mut::<Options>().keybindings.register(spec.action);
        }
        world.get_resource_or_init::<Self>().extensions.push(MoreAction::Local(spec));
    }
    pub fn register(app: &mut App, spec: &'static MoreActionSpec) {
        assert_eq!(spec.action.context, Context::Creative);
        let world = app.world_mut();
        world
            .resource_mut::<Options>()
            .keybindings
            .register(spec.action);
        world
            .get_resource_or_init::<Self>()
            .extensions
            .push(MoreAction::Extension(spec));
    }
}

fn actions(menu: Option<&MoreMenu>) -> impl Iterator<Item = MoreAction> + '_ {
    MoreAction::ALL
        .into_iter()
        .chain(menu.into_iter().flat_map(|m| m.extensions.iter().copied()))
}

impl MoreAction {
    const ALL: [Self; 6] = [
        Self::Precipitation,
        Self::Fog,
        Self::Lightning,
        Self::Time,
        Self::Camera,
        Self::Chat,
    ];

    fn binding(self) -> &'static ActionSpec {
        match self {
            Self::Precipitation => keybindings::PRECIPITATION,
            Self::Fog => keybindings::FOG,
            Self::Lightning => keybindings::LIGHTNING,
            Self::Time => keybindings::TIME,
            Self::Camera => keybindings::CAMERA,
            Self::Chat => keybindings::CHAT,
            Self::Extension(spec) => spec.action,
            Self::Local(spec) => spec.action,
        }
    }

    fn intent(self) -> Option<Intent> {
        Some(match self {
            Self::Precipitation => Intent::TogglePrecipitation,
            Self::Fog => Intent::ToggleFog,
            Self::Lightning => Intent::SummonLightning,
            Self::Time => Intent::CycleTime,
            Self::Camera | Self::Chat | Self::Local(_) => return None,
            Self::Extension(spec) => Intent::ExtensionCommand(spec.option.id.into()),
        })
    }

    fn visible(self, game: &Session) -> bool {
        if matches!(self, Self::Camera) {
            return survival_hud::visible(game) && !game.just_entered;
        }
        if matches!(self, Self::Chat | Self::Local(_)) {
            return more_visible(game);
        }
        creative_visible(game)
            && match self {
                Self::Precipitation | Self::Fog => game.weather.enabled,
                Self::Lightning => true,
                Self::Time => game.environment.mode == 0,
                Self::Camera | Self::Chat => unreachable!(),
                Self::Extension(spec) => spec.option.enabled(&game.rules.extensions),
                Self::Local(_) => unreachable!(),
            }
    }

    fn rect(self, active: bool) -> Option<Rect> {
        Some(match (self, active) {
            (Self::Precipitation, false) => Rect::new(463., 595., 527., 655.),
            (Self::Precipitation, true) => Rect::new(199., 623., 263., 683.),
            (Self::Fog, false) => Rect::new(529., 595., 593., 655.),
            (Self::Fog, true) => Rect::new(133., 623., 197., 683.),
            (Self::Lightning, false) => Rect::new(505., 265., 573., 329.),
            (Self::Lightning, true) => Rect::new(1., 389., 69., 453.),
            (Self::Time, false) => Rect::new(71., 389., 139., 453.),
            (Self::Time, true) => Rect::new(513., 397., 581., 461.),
            (Self::Camera, false) => Rect::new(443., 397., 511., 461.),
            (Self::Camera, true) => Rect::new(373., 397., 441., 461.),
            (Self::Chat, _) | (Self::Extension(_), _) | (Self::Local(_), _) => return None,
        })
    }
}

pub(crate) fn more_visible(game: &Session) -> bool {
    game.started && game.world_view_visible() && game.intro.is_none() && !game.just_entered
}

pub(crate) fn creative_visible(game: &Session) -> bool {
    survival_hud::visible(game) && game.rules.mode == Mode::Creative && !game.just_entered
}

pub fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    menu: Option<Res<MoreMenu>>,
) {
    let atlas = assets.load("imported/Atlases/AtlasTexture.png");
    commands
        .spawn((
            sc_client::bridge::WorldScoped,
            MoreContents,
            Name::new("Creative more controls"),
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(72.),
                top: Val::Px(8.),
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(8.),
                display: Display::None,
                ..default()
            },
            ZIndex(30),
        ))
        .with_children(|row| {
            for action in actions(menu.as_deref()) {
                let label = action.binding().label_key;
                let (desktop, touch) = match action {
                    MoreAction::Camera => ("ui-camera-button", "ui-touch-camera-button"),
                    MoreAction::Time => ("ui-time-button", label),
                    _ => (label, label),
                };
                row.spawn((
                    action,
                    Button,
                    Name::new(desktop),
                    Node {
                        width: Val::Px(68.),
                        height: Val::Px(64.),
                        display: Display::None,
                        ..default()
                    },
                ))
                .with_children(|p| {
                    let mut icon = p.spawn((
                        Node {
                            width: Val::Percent(100.),
                            height: Val::Percent(100.),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                    let image = match action {
                        MoreAction::Chat => {
                            let normal = assets.load("ui/chat_button.png");
                            let pressed = assets.load("ui/chat_button_pressed.png");
                            icon.insert(ChatIcons([normal.clone(), pressed]));
                            normal
                        }
                        MoreAction::Extension(spec) => images.add((spec.icon)()),
                        MoreAction::Local(spec) => assets.load(spec.icon),
                        _ => atlas.clone(),
                    };
                    icon.insert(ImageNode {
                        image,
                        rect: action.rect(false),
                        ..default()
                    });
                    p.spawn(survival_hud::control_label(
                        survival_hud::ControlLabel::Fixed(desktop, touch),
                        Justify::Center,
                        Node {
                            position_type: PositionType::Absolute,
                            top: Val::Px(64.),
                            left: Val::Px(0.),
                            width: Val::Percent(100.),
                            ..default()
                        },
                    ));
                })
                .observe(activate);
            }
        });
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct MoreInput<'w> {
    game: ResMut<'w, Session>,
    client: ResMut<'w, Client>,
    editor: Option<Res<'w, crate::edit_ui::State>>,
    stats: Option<Res<'w, crate::vital_stats_ui::DialogState>>,
    category: Option<Res<'w, crate::creative_ui::CategoryDialog>>,
    chat: Option<ResMut<'w, ChatComposer>>,
}

impl MoreInput<'_> {
    fn dispatch(&mut self, action: MoreAction) {
        if self.game.page == Page::Pause || !action.visible(&self.game) || self.blocked() {
            return;
        }
        if matches!(action, MoreAction::Camera) {
            self.game.toggle_camera();
        } else if let MoreAction::Local(spec) = action {
            (spec.activate)(&mut self.game, &mut self.client);
        } else if let Some(intent) = action.intent() {
            self.client.queue(intent);
        } else if let Some(chat) = self.chat.as_deref_mut() {
            chat.request_open();
        }
    }

    fn blocked(&self) -> bool {
        self.editor
            .as_deref()
            .is_some_and(super::edit_ui::State::blocks)
            || self
                .stats
                .as_deref()
                .is_some_and(super::vital_stats_ui::DialogState::open)
            || self.category.as_deref().is_some_and(|d| d.open)
    }
}

pub fn activate(
    event: On<Activate>,
    buttons: Query<&MoreAction>,
    more: Res<MoreMenu>,
    mut input: MoreInput,
) {
    if more.open && let Ok(&action) = buttons.get(event.entity) {
        input.dispatch(action);
    }
}

pub fn keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    options: Res<Options>,
    more: Res<MoreMenu>,
    mut input: MoreInput,
) {
    if !crate::survival_hud::available(&input.game) || keys.get_just_pressed().next().is_none() {
        return;
    }
    if input.chat.as_deref().is_some_and(ChatComposer::blocks) {
        return;
    }
    for action in actions(Some(&more)) {
        if matches!(action, MoreAction::Chat | MoreAction::Camera) {
            continue;
        }
        if options.keybindings.just_pressed(action.binding(), &keys) {
            input.dispatch(action);
        }
    }
}

pub fn update(
    game: Res<Session>,
    composer: Res<ChatComposer>,
    mut more: ResMut<MoreMenu>,
    mut rows: Query<&mut Node, (With<MoreContents>, Without<MoreAction>)>,
    mut buttons: Query<(&MoreAction, &mut Node, Has<bevy::ui::Pressed>, &Children)>,
    mut icons: Query<(&mut ImageNode, Option<&ChatIcons>)>,
) {
    if more.open && !more_visible(&game) {
        more.open = false;
    }
    let row_display = if more.open {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut rows {
        node.reborrow()
            .map_unchanged(|node| &mut node.display)
            .set_if_neq(row_display);
    }
    if !more.open {
        return;
    }
    for (&action, mut node, pressed, children) in &mut buttons {
        let display = if action.visible(&game) {
            Display::Flex
        } else {
            Display::None
        };
        node.reborrow()
            .map_unchanged(|node| &mut node.display)
            .set_if_neq(display);
        let selected = match action {
            MoreAction::Chat => composer.expanded(&game),
            MoreAction::Precipitation => game.weather.precipitation_started,
            MoreAction::Fog => game.weather.fog_started,
            _ => false,
        };
        let active = pressed || selected;
        let rect = action.rect(active);
        for child in children.iter() {
            if let Ok((mut image, chat)) = icons.get_mut(child) {
                if let Some(chat) = chat {
                    image
                        .reborrow()
                        .map_unchanged(|i| &mut i.image)
                        .clone_from_if_neq(&chat.0[usize::from(active)]);
                } else if rect.is_none() {
                    image
                        .reborrow()
                        .map_unchanged(|i| &mut i.color)
                        .set_if_neq(if active {
                            Color::srgb(0.7, 0.7, 0.7)
                        } else {
                            Color::WHITE
                        });
                }
                image
                    .reborrow()
                    .map_unchanged(|image| &mut image.rect)
                    .set_if_neq(rect);
            }
        }
    }
}

pub fn notice(period: sc_world::calendar::Period, locale: &sc_i18n::i18n::I18n) -> String {
    locale.text(match period {
        sc_world::calendar::Period::Dawn => "ui-time-dawn",
        sc_world::calendar::Period::Noon => "ui-time-noon",
        sc_world::calendar::Period::Dusk => "ui-time-dusk",
        sc_world::calendar::Period::Midnight => "ui-time-midnight",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_client::client::Welcome;

    fn connected_client() -> Client {
        let mut client = Client::dormant();
        client.connected = true;
        client
    }

    fn test_app() -> App {
        let mut game = Session::from_welcome(&Welcome::menu());
        game.started = true;
        game.playing = true;
        game.rules.mode = Mode::Creative;
        game.survival = false;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(game)
            .insert_resource(connected_client())
            .init_resource::<MoreMenu>()
            .init_resource::<ChatComposer>()
            .init_resource::<Options>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<crate::creative_ui::CategoryDialog>()
            .add_systems(Update, (keyboard, update));
        app
    }

    #[test]
    fn camera_button_toggles_local_view_only_in_open_menu() {
        let mut app = test_app();
        let eye = app.world_mut().spawn(MoreAction::Camera).observe(activate).id();
        app.world_mut().trigger(Activate { entity: eye });
        assert!(!app.world().resource::<Session>().external_view);
        app.world_mut().resource_mut::<MoreMenu>().open = true;
        app.world_mut().resource_mut::<Session>().rules.mode = Mode::Survival;
        for expected in [true, false] {
            app.world_mut().trigger(Activate { entity: eye });
            assert_eq!(app.world().resource::<Session>().external_view, expected);
            assert!(app.world().resource::<Client>().pending_intents().is_empty());
        }
        app.world_mut().resource_mut::<Session>().health = 0.;
        app.world_mut().trigger(Activate { entity: eye });
        assert!(!app.world().resource::<Session>().external_view);
    }

    #[test]
    fn fog_and_time_controls_route_clicks_menu_visibility_dialogs_and_icons() {
        let mut app = test_app();
        let more_button = app
            .world_mut()
            .spawn((survival_hud::Panel::More, Button, Node::default()))
            .observe(survival_hud::activate)
            .id();
        let row = app
            .world_mut()
            .spawn((MoreContents, Node::default()))
            .id();
        let fog_icon = app.world_mut().spawn(ImageNode::default()).id();
        let fog = app
            .world_mut()
            .spawn((MoreAction::Fog, Button, Node::default()))
            .add_child(fog_icon)
            .observe(activate)
            .id();
        let time_icon = app.world_mut().spawn(ImageNode::default()).id();
        let time = app
            .world_mut()
            .spawn((MoreAction::Time, Button, Node::default()))
            .add_child(time_icon)
            .observe(activate)
            .id();
        app.world_mut().entity_mut(row).add_children(&[fog, time]);

        // Closed menu blocks clicks on hidden action buttons.
        app.world_mut().trigger(Activate { entity: fog });
        app.world_mut().trigger(Activate { entity: time });
        assert!(app.world().resource::<Client>().pending_intents().is_empty());

        // Clicking Panel::More opens menu; same-frame fog clicks coalesce without swallowing CycleTime.
        app.world_mut().trigger(Activate { entity: more_button });
        assert!(app.world().resource::<MoreMenu>().open);
        app.world_mut().trigger(Activate { entity: fog });
        app.world_mut().trigger(Activate { entity: fog });
        app.world_mut().trigger(Activate { entity: time });
        let pending = app.world().resource::<Client>().pending_intents();
        assert_eq!(pending.len(), 2);
        assert!(matches!(pending[0], Intent::ToggleFog));
        assert!(matches!(pending[1], Intent::CycleTime));

        // Open dialog blocks clicks and keyboard shortcut.
        *app.world_mut().resource_mut::<Client>() = connected_client();
        app.world_mut()
            .resource_mut::<crate::creative_ui::CategoryDialog>()
            .open = true;
        app.world_mut().trigger(Activate { entity: fog });
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyT);
        app.update();
        assert!(app.world().resource::<Client>().pending_intents().is_empty());
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        app.world_mut()
            .resource_mut::<crate::creative_ui::CategoryDialog>()
            .open = false;

        // Only Creative mode allows fog toggle.
        for mode in Mode::ALL {
            *app.world_mut().resource_mut::<Client>() = connected_client();
            app.world_mut().resource_mut::<Session>().rules.mode = mode;
            app.world_mut().trigger(Activate { entity: fog });
            assert_eq!(
                app.world().resource::<Client>().pending_intents().len(),
                usize::from(mode == Mode::Creative)
            );
        }

        // Fixed time of day: Time hidden & T disabled, MoreMenu & Fog remain visible with checked icon.
        {
            let mut game = app.world_mut().resource_mut::<Session>();
            game.rules.mode = Mode::Creative;
            game.environment.mode = 1;
            game.weather.enabled = true;
            game.weather.fog_started = true;
        }
        *app.world_mut().resource_mut::<Client>() = connected_client();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyT);
        app.update();
        assert!(app.world().resource::<MoreMenu>().open);
        assert!(app.world().resource::<Client>().pending_intents().is_empty());
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        assert_eq!(
            app.world().entity(fog).get::<Node>().unwrap().display,
            Display::Flex
        );
        assert_eq!(
            app.world().entity(time).get::<Node>().unwrap().display,
            Display::None
        );
        assert_eq!(
            app.world()
                .entity(fog_icon)
                .get::<ImageNode>()
                .unwrap()
                .rect,
            MoreAction::Fog.rect(true)
        );
        assert_eq!(
            app.world()
                .entity(fog_icon)
                .get::<ImageNode>()
                .unwrap()
                .color,
            Color::WHITE
        );
        assert_eq!(
            app.world()
                .entity(time_icon)
                .get::<ImageNode>()
                .unwrap()
                .rect,
            MoreAction::Time.rect(false)
        );

        // Weather disabled with changing time: Fog hidden, Time & MoreMenu remain visible.
        {
            let mut game = app.world_mut().resource_mut::<Session>();
            game.environment.mode = 0;
            game.weather.enabled = false;
        }
        app.update();
        assert!(app.world().resource::<MoreMenu>().open);
        assert_eq!(
            app.world().entity(fog).get::<Node>().unwrap().display,
            Display::None
        );
        assert_eq!(
            app.world().entity(time).get::<Node>().unwrap().display,
            Display::Flex
        );

        // Leaving Creative hides creative More actions while keeping Chat available.
        app.world_mut().resource_mut::<Session>().rules.mode = Mode::Survival;
        app.update();
        assert!(app.world().resource::<MoreMenu>().open);
        assert!(!creative_visible(app.world().resource::<Session>()));
        assert!(more_visible(app.world().resource::<Session>()));
        app.world_mut().trigger(Activate { entity: fog });
        assert!(app.world().resource::<Client>().pending_intents().is_empty());

        for language in ["en-US", "zh-CN"] {
            let locale = sc_i18n::i18n::I18n::new(Some(language), None).unwrap();
            let fog_label = locale.text("ui-fog-button");
            assert!(!fog_label.is_empty() && !fog_label.starts_with("ui-"));
        }
    }

    #[test]
    fn more_labels_share_hud_typography_and_center_under_buttons() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .add_systems(Startup, setup);
        app.update();
        let mut labels = app.world_mut().query_filtered::<(
            &TextFont,
            &TextLayout,
            &Node,
            Has<crate::ui::text_effects::TextOutline>,
        ), With<survival_hud::ControlLabel>>();
        let rows: Vec<_> = labels.iter(app.world()).collect();
        assert_eq!(rows.len(), MoreAction::ALL.len());
        for (font, layout, node, outlined) in rows {
            assert_eq!(font.font_size, FontSize::Px(13.));
            assert_eq!(layout.justify, Justify::Center);
            assert_eq!(node.left, Val::Px(0.));
            assert_eq!(node.width, Val::Percent(100.));
            assert!(outlined);
        }
    }
}
