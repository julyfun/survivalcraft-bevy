//! Desktop control adapter. Only the server changes calendar and weather state.
use crate::survival_hud;
use bevy::{
    prelude::*,
    ui_widgets::{Activate, Button},
};
use sc_client::{Page, Session, client::Client};
use sc_world::{protocol::Intent, world_rules::Mode};

#[derive(Component)]
pub struct MoreContents;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum MoreAction {
    Fog,
    Time,
}

#[derive(Resource, Default)]
pub struct MoreMenu(pub bool);

impl MoreAction {
    const ALL: [Self; 2] = [Self::Fog, Self::Time];

    fn name(self) -> &'static str {
        match self {
            Self::Fog => "Creative fog toggle",
            Self::Time => "Creative time of day",
        }
    }

    fn intent(self) -> Intent {
        match self {
            Self::Fog => Intent::ToggleFog,
            Self::Time => Intent::CycleTime,
        }
    }

    fn visible(self, game: &Session) -> bool {
        match self {
            Self::Fog => fog_visible(game),
            Self::Time => visible(game),
        }
    }

    fn active(self, game: &Session, pressed: bool) -> bool {
        match self {
            Self::Fog => pressed || game.weather.fog_started,
            Self::Time => pressed,
        }
    }

    fn rect(self, active: bool) -> Rect {
        match (self, active) {
            (Self::Fog, false) => Rect::new(529., 595., 593., 655.),
            (Self::Fog, true) => Rect::new(133., 623., 197., 683.),
            (Self::Time, false) => Rect::new(71., 389., 139., 453.),
            (Self::Time, true) => Rect::new(513., 397., 581., 461.),
        }
    }

    fn labels(self) -> (&'static str, &'static str) {
        match self {
            Self::Fog => ("ui-fog-button", "ui-fog-button"),
            Self::Time => ("ui-time-button", "ui-touch-time-button"),
        }
    }
}

fn creative_visible(game: &Session) -> bool {
    survival_hud::visible(game) && game.rules.mode == Mode::Creative && !game.just_entered
}

pub fn visible(game: &Session) -> bool {
    creative_visible(game) && game.environment.mode == 0
}

pub fn fog_visible(game: &Session) -> bool {
    creative_visible(game) && game.weather.enabled
}

pub fn more_visible(game: &Session) -> bool {
    visible(game) || fog_visible(game)
}

pub fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    let atlas = assets.load("imported/Atlases/AtlasTexture.png");
    commands
        .spawn((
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
            for action in MoreAction::ALL {
                let (desktop, touch) = action.labels();
                row.spawn((
                    action,
                    Button,
                    Name::new(action.name()),
                    Node {
                        width: Val::Px(68.),
                        height: Val::Px(64.),
                        display: Display::None,
                        ..default()
                    },
                ))
                .with_children(|p| {
                    p.spawn((
                        ImageNode {
                            image: atlas.clone(),
                            rect: Some(action.rect(false)),
                            ..default()
                        },
                        Node {
                            width: Val::Percent(100.),
                            height: Val::Percent(100.),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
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
pub struct Dialogs<'w> {
    voltage: Option<Res<'w, crate::voltage_ui::State>>,
    stats: Option<Res<'w, crate::vital_stats_ui::DialogState>>,
    category: Option<Res<'w, crate::creative_ui::CategoryDialog>>,
}

impl Dialogs<'_> {
    fn blocked(&self) -> bool {
        self.voltage
            .as_deref()
            .is_some_and(super::voltage_ui::State::blocks)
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
    game: Res<Session>,
    mut client: ResMut<Client>,
    dialogs: Dialogs,
) {
    if more.0
        && let Ok(&action) = buttons.get(event.entity)
        && game.page != Page::Pause
        && action.visible(&game)
        && !dialogs.blocked()
    {
        client.queue(action.intent());
    }
}

pub fn keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    dialogs: Dialogs,
) {
    if keys.just_pressed(KeyCode::KeyT)
        && game.playing
        && visible(&game)
        && !dialogs.blocked()
    {
        client.queue(Intent::CycleTime);
    }
}

pub fn update(
    game: Res<Session>,
    mut more: ResMut<MoreMenu>,
    mut rows: Query<&mut Node, (With<MoreContents>, Without<MoreAction>)>,
    mut buttons: Query<(&MoreAction, &mut Node, Has<bevy::ui::Pressed>, &Children)>,
    mut icons: Query<&mut ImageNode>,
) {
    if !more_visible(&game) {
        more.0 = false;
    }
    let row_display = if more.0 { Display::Flex } else { Display::None };
    for mut node in &mut rows {
        node.reborrow()
            .map_unchanged(|node| &mut node.display)
            .set_if_neq(row_display);
    }
    for (&action, mut node, pressed, children) in &mut buttons {
        let display = if more.0 && action.visible(&game) {
            Display::Flex
        } else {
            Display::None
        };
        node.reborrow()
            .map_unchanged(|node| &mut node.display)
            .set_if_neq(display);
        let rect = Some(action.rect(action.active(&game, pressed)));
        for child in children.iter() {
            if let Ok(mut image) = icons.get_mut(child) {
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
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<crate::creative_ui::CategoryDialog>()
            .add_systems(Update, (keyboard, update));
        app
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
        assert!(app.world().resource::<MoreMenu>().0);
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
        assert!(app.world().resource::<MoreMenu>().0);
        assert!(app.world().resource::<Client>().pending_intents().is_empty());
        assert_eq!(
            app.world().entity(fog).get::<Node>().unwrap().display,
            Display::Flex
        );
        assert_eq!(
            app.world().entity(time).get::<Node>().unwrap().display,
            Display::None
        );
        assert_eq!(
            app.world().entity(fog_icon).get::<ImageNode>().unwrap().rect,
            Some(MoreAction::Fog.rect(true))
        );
        assert_eq!(
            app.world()
                .entity(time_icon)
                .get::<ImageNode>()
                .unwrap()
                .rect,
            Some(MoreAction::Time.rect(false))
        );

        // Weather disabled with changing time: Fog hidden, Time & MoreMenu remain visible.
        {
            let mut game = app.world_mut().resource_mut::<Session>();
            game.environment.mode = 0;
            game.weather.enabled = false;
        }
        app.update();
        assert!(app.world().resource::<MoreMenu>().0);
        assert_eq!(
            app.world().entity(fog).get::<Node>().unwrap().display,
            Display::None
        );
        assert_eq!(
            app.world().entity(time).get::<Node>().unwrap().display,
            Display::Flex
        );

        // Neither available: MoreMenu collapses and Panel::More cannot reopen it.
        app.world_mut().resource_mut::<Session>().environment.mode = 1;
        app.update();
        assert!(!app.world().resource::<MoreMenu>().0);
        assert!(!more_visible(app.world().resource::<Session>()));
        app.world_mut().trigger(Activate { entity: more_button });
        assert!(!app.world().resource::<MoreMenu>().0);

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
