//! Presentation and controls for server-authorized protocol cores.
mod panel;
mod scene;

use bevy::{
    image::{ImageLoaderSettings, ImageSampler},
    prelude::*,
    ui_widgets::{Activate, Button},
};
use sc_client::{
    Session,
    bridge::{TextOutline, world_active},
    client::Client,
};
use sc_i18n::i18n::I18n;
use sc_ui_hud::{edit_ui, messages_ui, player_input, survival_hud, ui};
use sc_world::{
    protocol::Intent,
    protocol_core::{self, Action, Cabinet},
    weapon_editor::Instruction,
};

pub const LOCALES: (&str, &str) = (
    include_str!("../locales/en-US.ftl"),
    include_str!("../locales/zh-CN.ftl"),
);

pub fn client(app: &mut App) {
    scene::install(app);
    panel::install(app);
    app.init_resource::<Controls>()
        .add_observer(setup)
        .add_systems(Update, hide.run_if(not(world_active)))
        .add_systems(
            Update,
            (
                keyboard
                    .after(messages_ui::input)
                    .after(edit_ui::controls)
                    .before(sc_client::bridge::CursorSet)
                    .before(sc_client::bridge::InputSet)
                    .after(sc_client::client::receive)
                    .before(player_input::move_player),
                dispatch
                    .after(player_input::move_player)
                    .before(sc_client::client::send_input),
                hud.after(dispatch).before(survival_hud::update),
            )
                .run_if(world_active),
        );
}

#[derive(Resource, Default)]
struct Controls {
    reload: bool,
    hint: f32,
}

#[derive(Component)]
struct ReloadButton;

#[derive(Component)]
struct ReloadHint;

fn reload(game: &Session, client: &mut Client, controls: &mut Controls) {
    if game.map_open
        || !survival_hud::available(game)
        || !client.reload_key(game)
        || client.protocols.progress(client.id).is_some()
    {
        return;
    }
    let held = game.inventory.slot(game.selected);
    if protocol_core::plan(&game.inventory, held).is_err() {
        controls.hint = 1.2;
        return;
    }
    client.queue(Intent::ProtocolCore(Action::Reload {
        slot: game.selected as u8,
        weapon: held.value,
    }));
}

#[derive(bevy::ecs::system::SystemParam)]
struct Dialogs<'w> {
    chat: Option<Res<'w, messages_ui::ChatComposer>>,
    editor: Res<'w, edit_ui::State>,
    stats: Option<Res<'w, sc_ui_hud::vital_stats_ui::DialogState>>,
    category: Option<Res<'w, sc_ui_hud::creative_ui::CategoryDialog>>,
}

impl Dialogs<'_> {
    fn blocks(&self) -> bool {
        self.chat.as_ref().is_some_and(|c| c.blocks())
            || self.editor.blocks()
            || self.stats.as_ref().is_some_and(|s| s.open())
            || self.category.as_ref().is_some_and(|c| c.open)
    }
}

fn keyboard(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    game: Res<Session>,
    client: Res<Client>,
    mut controls: ResMut<Controls>,
    dialogs: Dialogs,
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
) {
    if game.just_entered
        || !window.focused
        || game.map_open
        || !survival_hud::available(&game)
        || dialogs.blocks()
        || survival_hud::pointer_requested(&game, &keys)
    {
        return;
    }
    controls.reload = client.reload_key(&game) && keys.clear_just_pressed(KeyCode::KeyR);
}

// Consume the key before mount, resolve the selected weapon after hotbar input.
fn dispatch(
    game: Res<Session>,
    mut client: ResMut<Client>,
    mut controls: ResMut<Controls>,
    editor: Res<edit_ui::State>,
) {
    if std::mem::take(&mut controls.reload) && !editor.blocks() {
        reload(&game, &mut client, &mut controls);
    }
}

fn hide(mut buttons: Query<&mut Node, With<ReloadButton>>) {
    for mut node in &mut buttons {
        node.reborrow()
            .map_unchanged(|n| &mut n.display)
            .set_if_neq(Display::None);
    }
}

fn click(
    _: On<Activate>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    mut controls: ResMut<Controls>,
    dialogs: Dialogs,
) {
    if !dialogs.blocks() {
        reload(&game, &mut client, &mut controls);
    }
}

fn glyph(assets: &AssetServer) -> Handle<Image> {
    assets
        .load_builder()
        .with_settings(|settings: &mut ImageLoaderSettings| {
            settings.sampler = ImageSampler::linear()
        })
        .load("protocol/reload.png")
}

fn reload_icon(assets: &AssetServer) -> ImageNode {
    // Center the visible cartridge (x 20..69, y 20..81) inside the transparent padding.
    ImageNode {
        image: glyph(assets),
        rect: Some(Rect::new(4.5, 10.5, 84.5, 90.5)),
        ..default()
    }
}

fn setup(
    event: On<Add<survival_hud::RightPanel>>,
    mut commands: Commands,
    assets: Res<AssetServer>,
) {
    survival_hud::right_button(
        &mut commands,
        event.entity,
        &assets,
        survival_hud::ControlLabel::Fixed("protocol-reload", "protocol-touch"),
        reload_icon(&assets),
    )
    .insert(ReloadButton)
    .observe(click)
    .with_child((
        ReloadHint,
        ui::label("", 13.),
        TextOutline::with_shadow(),
        Node {
            position_type: PositionType::Absolute,
            top: px(30.),
            right: px(68.),
            display: Display::None,
            ..default()
        },
    ));
}

fn show_reload_button(game: &Session, client: &Client) -> bool {
    game.held().is_some_and(|v| v & 1023 == 212) && client.reload_key(game)
}

type HintText<'w, 's> = Single<
    'w,
    's,
    (&'static mut Node, &'static mut Text),
    (With<ReloadHint>, Without<ReloadButton>),
>;

#[allow(clippy::too_many_arguments)]
fn hud(
    game: Res<Session>,
    client: Res<Client>,
    mut controls: ResMut<Controls>,
    locale: Res<I18n>,
    mut button: Single<(&mut Node, &mut survival_hud::PanelChecked), With<ReloadButton>>,
    mut hint: HintText,
    time: Res<Time>,
    editor: Res<edit_ui::State>,
) {
    controls.hint = (controls.hint - time.delta_secs()).max(0.);
    let show = !editor.blocks()
        && !game.map_open
        && survival_hud::available(&game)
        && show_reload_button(&game, &client);
    button
        .0
        .reborrow()
        .map_unchanged(|n| &mut n.display)
        .set_if_neq(if show { Display::Flex } else { Display::None });
    let loading = client.protocols.progress(client.id).is_some();
    button
        .1
        .reborrow()
        .map_unchanged(|c| &mut c.0)
        .set_if_neq(loading);
    let message = if show && controls.hint > 0. && !loading {
        match protocol_core::plan(&game.inventory, game.inventory.slot(game.selected)) {
            Err(Instruction::LoadPowder) => Some("ui-shot-load-powder"),
            Err(Instruction::LoadWad) => Some("protocol-wad"),
            Err(Instruction::LoadBullet) => Some("protocol-bullet"),
            _ => None,
        }
    } else {
        None
    };
    let display = if let Some(key) = message {
        sc_i18n::native_fonts::set_text(&mut hint.1, &locale.text(key));
        Display::Flex
    } else {
        Display::None
    };
    hint.0
        .reborrow()
        .map_unchanged(|n| &mut n.display)
        .set_if_neq(display);
}

#[test]
fn reload_button_requires_a_held_musket_and_an_active_zone() {
    let welcome = sc_client::client::Welcome::menu();
    let mut game = Session::from_welcome(&welcome);
    let mut client = Client::dormant();
    client.avatar = Some((&welcome.you).into());
    client.protocols.cabinets.push(Cabinet {
        cell: [0, 126, 0],
        owner: 0,
        enabled: true,
        size: [16; 3],
        village: false,
    });
    for value in [0, 3, 124, 191, 200, 212, 212 | (3 << 14)] {
        game.inventory.slots[0] = sc_world::inventory::Slot {
            value,
            count: u32::from(value != 0),
        };
        assert_eq!(show_reload_button(&game, &client), value & 1023 == 212);
    }
    client.protocols.cabinets[0].enabled = false;
    assert!(!show_reload_button(&game, &client));
}
