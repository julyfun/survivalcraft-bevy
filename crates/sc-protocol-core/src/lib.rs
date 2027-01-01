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
    weapon_editor::{self, Instruction},
    world_rules::Mode,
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

#[derive(Component, Clone, Copy, PartialEq)]
enum Control {
    Reload,
    Hint,
    Pack,
}

fn nearest(client: &Client) -> Option<Cabinet> {
    let eye = client.avatar?.eye;
    client
        .protocols
        .cabinets
        .iter()
        .copied()
        .filter(|c| c.accessible(client.id, eye))
        .min_by_key(|c| {
            (
                c.owner != client.id,
                (eye.distance_squared(c.origin()) * 100.) as i32,
            )
        })
}
fn act(kind: Control, game: &Session, client: &mut Client, controls: &mut Controls) {
    if game.map_open || !survival_hud::available(game) || (kind == Control::Pack && !game.playing) {
        return;
    }
    let action = match kind {
        Control::Pack => match nearest(client) {
            Some(c) if c.owner == client.id => Action::Remove(c.cell),
            _ => Action::Place,
        },
        Control::Hint => return,
        Control::Reload => {
            if !client.reload_key(game) || client.protocols.progress(client.id).is_some() {
                return;
            }
            let held = game.inventory.slot(game.selected);
            if protocol_core::plan(&game.inventory, held).is_err() {
                controls.hint = 1.2;
                return;
            }
            Action::Reload {
                slot: game.selected as u8,
                weapon: held.value,
            }
        }
    };
    client.queue(Intent::ProtocolCore(action));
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
    mut client: ResMut<Client>,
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
    if game.playing && game.rules.mode != Mode::Adventure && keys.clear_just_pressed(KeyCode::KeyB)
    {
        act(Control::Pack, &game, &mut client, &mut controls);
    }
}

// Consume the key before mount, resolve the selected weapon after hotbar input.
fn dispatch(
    game: Res<Session>,
    mut client: ResMut<Client>,
    mut controls: ResMut<Controls>,
    editor: Res<edit_ui::State>,
) {
    if std::mem::take(&mut controls.reload) && !editor.blocks() {
        act(Control::Reload, &game, &mut client, &mut controls);
    }
}

fn hide(mut buttons: Query<&mut Node, With<Control>>) {
    for mut node in &mut buttons {
        node.reborrow()
            .map_unchanged(|n| &mut n.display)
            .set_if_neq(Display::None);
    }
}

fn click(
    event: On<Activate>,
    buttons: Query<&Control>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    mut controls: ResMut<Controls>,
    dialogs: Dialogs,
) {
    if dialogs.blocks() {
        return;
    }
    if let Ok(&kind) = buttons.get(event.entity) {
        act(kind, &game, &mut client, &mut controls)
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
    let reload = survival_hud::right_button(
        &mut commands,
        event.entity,
        &assets,
        survival_hud::ControlLabel::Fixed("protocol-reload", "protocol-touch"),
        reload_icon(&assets),
    )
    .insert(Control::Reload)
    .observe(click)
    .id();
    let caption = || (ui::label("", 13.), TextOutline::with_shadow());
    commands
        .spawn((
            Control::Hint,
            ChildOf(reload),
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                top: px(30.),
                right: px(68.),
                display: Display::None,
                ..default()
            },
        ))
        .with_child(caption());
    commands
        .spawn((
            Control::Pack,
            ChildOf(event.entity),
            Button,
            Node {
                display: Display::None,
                padding: UiRect::all(px(4.)),
                ..default()
            },
        ))
        .observe(click)
        .with_child(caption());
}

fn show_reload_button(game: &Session, client: &Client) -> bool {
    game.held().is_some_and(|v| v & 1023 == 212) && client.reload_key(game)
}

type Buttons<'w, 's> = Query<
    'w,
    's,
    (
        &'static Control,
        &'static mut Node,
        &'static Children,
        Option<&'static mut survival_hud::PanelChecked>,
    ),
>;
#[allow(clippy::too_many_arguments)]
fn hud(
    game: Res<Session>,
    client: Res<Client>,
    mut controls: ResMut<Controls>,
    locale: Res<I18n>,
    mut buttons: Buttons,
    mut labels: Query<&mut Text>,
    time: Res<Time>,
    editor: Res<edit_ui::State>,
) {
    let show = !editor.blocks() && !game.map_open && survival_hud::available(&game);
    let pack = show && game.playing && game.rules.mode != Mode::Adventure;
    let near = nearest(&client);
    let text = |k| locale.text(k);
    let loading = client.protocols.progress(client.id).is_some();
    let held = game.inventory.slot(game.selected);
    let show_reload = show && show_reload_button(&game, &client);
    controls.hint = (controls.hint - time.delta_secs()).max(0.);
    for (kind, mut node, children, checked) in &mut buttons {
        let caption = match kind {
            Control::Reload if show_reload => {
                if let Some(mut checked) = checked {
                    checked
                        .reborrow()
                        .map_unchanged(|c| &mut c.0)
                        .set_if_neq(loading);
                }
                String::new()
            }
            Control::Hint
                if show_reload
                    && controls.hint > 0.
                    && !loading
                    && let Err(step) = protocol_core::plan(&game.inventory, held)
                    && step != Instruction::Ready =>
            {
                let hint = match step {
                    Instruction::Ready => "protocol-weapon",
                    Instruction::LoadArrow => "ui-shot-load-arrow",
                    Instruction::LoadBolt | Instruction::Pull => "ui-shot-load-bolt",
                    Instruction::LoadPowder => "ui-shot-load-powder",
                    Instruction::LoadWad => "protocol-wad",
                    Instruction::LoadBullet => "protocol-bullet",
                };
                text(hint)
            }
            Control::Pack if pack && near.is_some_and(|c| c.owner == client.id) => {
                format!("{} (B)", text("protocol-remove"))
            }
            Control::Pack
                if pack
                    && weapon_editor::supported(held.value)
                    && !client
                        .protocols
                        .cabinets
                        .iter()
                        .any(|c| !c.village && (c.owner == client.id || c.owner == 0)) =>
            {
                format!("{} (B)", text("protocol-place"))
            }
            _ => {
                node.reborrow()
                    .map_unchanged(|n| &mut n.display)
                    .set_if_neq(Display::None);
                continue;
            }
        };
        node.reborrow()
            .map_unchanged(|n| &mut n.display)
            .set_if_neq(Display::Flex);
        if !caption.is_empty() {
            for &child in children {
                if let Ok(mut label) = labels.get_mut(child) {
                    sc_i18n::native_fonts::set_text(&mut label, &caption)
                }
            }
        }
    }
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
