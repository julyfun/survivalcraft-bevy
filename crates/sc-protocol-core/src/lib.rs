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
        .add_systems(Startup, setup)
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
                hud.after(dispatch),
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
fn active(client: &Client) -> bool {
    client
        .avatar
        .is_some_and(|p| client.protocols.cabinets.iter().any(|c| c.covers(p.eye)))
}
fn act(kind: Control, game: &Session, client: &mut Client, controls: &mut Controls) {
    if !game.playing || game.map_open || !survival_hud::available(game) {
        return;
    }
    let action = match kind {
        Control::Pack => match nearest(client) {
            Some(c) if c.owner == client.id => Action::Remove(c.cell),
            _ => Action::Place,
        },
        Control::Hint => return,
        Control::Reload => {
            if !active(client) || client.protocols.progress(client.id).is_some() {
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

fn keyboard(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    mut controls: ResMut<Controls>,
    chat: Option<Res<messages_ui::ChatComposer>>,
    editor: Res<edit_ui::State>,
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
) {
    if !game.playing
        || game.just_entered
        || !window.focused
        || game.map_open
        || !survival_hud::available(&game)
        || chat.is_some_and(|c| c.blocks())
        || editor.blocks()
        || survival_hud::pointer_requested(&game, &keys)
    {
        return;
    }
    controls.reload = active(&client) && keys.clear_just_pressed(KeyCode::KeyR);
    if game.rules.mode != Mode::Adventure && keys.clear_just_pressed(KeyCode::KeyB) {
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
    chat: Option<Res<messages_ui::ChatComposer>>,
    editor: Res<edit_ui::State>,
) {
    if chat.is_some_and(|c| c.blocks()) || editor.blocks() {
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

fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    commands
        .spawn((
            Control::Reload,
            Button,
            Node {
                border: UiRect::all(px(4.)),
                border_radius: BorderRadius::left(px(24.)),
                ..survival_hud::panel_node(true, 148.)
            },
            BorderColor::all(Color::srgb_u8(120, 119, 106)),
            BackgroundColor::default(),
            ZIndex(30),
        ))
        .observe(click)
        .with_child((
            reload_icon(&assets),
            Node {
                width: percent(100.),
                height: percent(100.),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_child(survival_hud::control_label(
            survival_hud::ControlLabel::Fixed("protocol-reload", "protocol-touch"),
            Justify::Right,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(12.),
                right: Val::Px(68.),
                width: Val::Px(160.),
                ..default()
            },
        ));
    for kind in [Control::Hint, Control::Pack] {
        let mut entry = commands.spawn((
            kind,
            Node {
                position_type: PositionType::Absolute,
                display: Display::None,
                padding: UiRect::all(Val::Px(4.)),
                ..default()
            },
            ZIndex(30),
        ));
        if kind == Control::Pack {
            entry.insert(Button).observe(click);
        } else {
            entry.insert(Pickable::IGNORE);
        }
        entry.with_child((ui::label("", 13.), TextOutline::with_shadow()));
    }
}

type Buttons<'w, 's> = Query<
    'w,
    's,
    (
        &'static Control,
        &'static mut Node,
        &'static Children,
        Option<&'static mut BackgroundColor>,
        Has<bevy::ui::Pressed>,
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
    let show = !editor.blocks() && game.playing && !game.map_open && survival_hud::available(&game);
    let near = nearest(&client);
    let base = if game.rules.mode == Mode::Creative {
        218.
    } else {
        148.
    };
    let text = |k| locale.text(k);
    let loading = client.reload_progress(&game);
    let held = game.inventory.slot(game.selected);
    let in_zone = show && active(&client);
    controls.hint = (controls.hint - time.delta_secs()).max(0.);
    for (kind, mut node, children, background, pressed) in &mut buttons {
        let (right, top, caption) = match kind {
            Control::Reload if in_zone => {
                if let Some(mut background) = background {
                    let color = if pressed || loading.is_some() {
                        Color::srgba_u8(191, 191, 191, 216)
                    } else {
                        Color::srgba_u8(35, 35, 35, 198)
                    };
                    background.set_if_neq(BackgroundColor(color));
                }
                (0., base, String::new())
            }
            Control::Hint
                if in_zone
                    && controls.hint > 0.
                    && loading.is_none()
                    && let Err(step) = protocol_core::plan(&game.inventory, held)
                    && !(step == Instruction::Ready && weapon_editor::supported(held.value)) =>
            {
                let hint = match step {
                    Instruction::Ready => "protocol-weapon",
                    Instruction::LoadArrow => "ui-shot-load-arrow",
                    Instruction::LoadBolt | Instruction::Pull => "ui-shot-load-bolt",
                    Instruction::LoadPowder => "ui-shot-load-powder",
                    Instruction::LoadWad => "protocol-wad",
                    Instruction::LoadBullet => "protocol-bullet",
                };
                (68., base + 30., text(hint))
            }
            Control::Pack
                if show
                    && game.rules.mode != Mode::Adventure
                    && near.is_some_and(|c| c.owner == client.id) =>
            {
                (
                    68.,
                    base + if in_zone { 66. } else { 12. },
                    format!("{} (B)", text("protocol-remove")),
                )
            }
            Control::Pack
                if show
                    && game.rules.mode != Mode::Adventure
                    && weapon_editor::supported(held.value)
                    && !client
                        .protocols
                        .cabinets
                        .iter()
                        .any(|c| c.owner == client.id || c.owner == 0) =>
            {
                (
                    8.,
                    base + if in_zone { 66. } else { 12. },
                    format!("{} (B)", text("protocol-place")),
                )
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
        node.reborrow()
            .map_unchanged(|n| &mut n.top)
            .set_if_neq(Val::Px(top));
        node.reborrow()
            .map_unchanged(|n| &mut n.right)
            .set_if_neq(Val::Px(right));
        if !caption.is_empty() {
            for &child in children {
                if let Ok(mut label) = labels.get_mut(child) {
                    sc_i18n::native_fonts::set_text(&mut label, &caption)
                }
            }
        }
    }
}
