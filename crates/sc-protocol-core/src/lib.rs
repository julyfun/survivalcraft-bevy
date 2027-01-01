//! Presentation and controls for server-authorized protocol cores.
mod panel;
mod scene;

use bevy::{
    prelude::*,
    ui_widgets::{Activate, Button},
};
use sc_client::{
    Session,
    bridge::{TextOutline, world_active},
    client::Client,
};
use sc_i18n::i18n::I18n;
use sc_render::first_person;
use sc_ui_hud::{edit_ui, messages_ui, player_input, survival_hud, ui};
use sc_world::{
    catalog::Catalog,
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
                animate.after(first_person::update),
            )
                .run_if(world_active),
        );
}

#[derive(Resource, Default)]
struct Controls {
    preferred: Option<u32>,
    reload: bool,
    hint: f32,
}

#[derive(Component, Clone, Copy, PartialEq)]
enum Control {
    Reload,
    Ammo,
    Configure,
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
fn choices(game: &Session, controls: &Controls) -> (Vec<u32>, usize) {
    let rounds = protocol_core::rounds(&game.inventory, game.inventory.slot(game.selected));
    let index = rounds
        .iter()
        .position(|&r| Some(r) == controls.preferred)
        .unwrap_or(0);
    (rounds, index)
}
fn act(
    kind: Control,
    game: &Session,
    client: &mut Client,
    controls: &mut Controls,
    editor: &mut edit_ui::State,
) {
    if !game.playing || game.map_open || !survival_hud::available(game) {
        return;
    }
    let action = match kind {
        Control::Pack => match nearest(client) {
            Some(c) if c.owner == client.id => Action::Remove(c.cell),
            _ => Action::Place,
        },
        Control::Configure => {
            let Some(c) = nearest(client) else { return };
            editor.edit_block(c.cell);
            return;
        }
        Control::Reload | Control::Ammo => {
            if !active(client) || client.protocols.progress(client.id).is_some() {
                return;
            }
            let (rounds, index) = choices(game, controls);
            let Some(&ammo) = rounds.get(index) else {
                controls.hint = 1.2;
                return;
            };
            if kind == Control::Ammo {
                controls.preferred = Some(rounds[(index + 1) % rounds.len()]);
                return;
            }
            Action::Reload {
                slot: game.selected as u8,
                weapon: game.inventory.slot(game.selected).value,
                ammo,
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
    mut editor: ResMut<edit_ui::State>,
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
) {
    if editor.external_block().is_some() && window.focused && keys.clear_just_pressed(KeyCode::KeyP)
    {
        editor.close();
        return;
    }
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
    let in_zone = active(&client);
    controls.reload = in_zone && keys.clear_just_pressed(KeyCode::KeyR);
    let action = if nearest(&client).is_some() && keys.clear_just_pressed(KeyCode::KeyP) {
        Control::Configure
    } else if game.rules.mode != Mode::Adventure && keys.clear_just_pressed(KeyCode::KeyB) {
        Control::Pack
    } else if in_zone && keys.clear_just_pressed(KeyCode::KeyX) {
        Control::Ammo
    } else {
        return;
    };
    act(action, &game, &mut client, &mut controls, &mut editor);
}

// Consume the key before mount, resolve the selected weapon after hotbar input.
fn dispatch(
    game: Res<Session>,
    mut client: ResMut<Client>,
    mut controls: ResMut<Controls>,
    mut editor: ResMut<edit_ui::State>,
) {
    if std::mem::take(&mut controls.reload) && !editor.blocks() {
        act(
            Control::Reload,
            &game,
            &mut client,
            &mut controls,
            &mut editor,
        );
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
    mut editor: ResMut<edit_ui::State>,
) {
    if chat.is_some_and(|c| c.blocks()) || editor.blocks() {
        return;
    }
    if let Ok(&kind) = buttons.get(event.entity) {
        act(kind, &game, &mut client, &mut controls, &mut editor)
    }
}

fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    commands
        .spawn((
            Control::Reload,
            Button,
            survival_hud::panel_node(true, 148.),
            ZIndex(30),
            ImageNode {
                image: assets.load("protocol/button.png"),
                rect: Some(Rect::new(0., 0., 64., 64.)),
                ..default()
            },
        ))
        .observe(click)
        .with_child(survival_hud::control_label(
            survival_hud::ControlLabel::Fixed("protocol-reload", "protocol-touch"),
            Justify::Right,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(16.),
                right: Val::Px(72.),
                width: Val::Px(160.),
                ..default()
            },
        ));
    for kind in [Control::Ammo, Control::Configure, Control::Pack] {
        commands
            .spawn((
                kind,
                Button,
                Node {
                    position_type: PositionType::Absolute,
                    display: Display::None,
                    padding: UiRect::all(Val::Px(4.)),
                    ..default()
                },
                ZIndex(30),
            ))
            .observe(click)
            .with_child((ui::label("", 13.), TextOutline::with_shadow()));
    }
}

type Buttons<'w, 's> = Query<
    'w,
    's,
    (
        &'static Control,
        &'static mut Node,
        &'static Children,
        Option<&'static mut ImageNode>,
        Has<bevy::ui::Pressed>,
    ),
>;
#[allow(clippy::too_many_arguments)]
fn hud(
    game: Res<Session>,
    client: Res<Client>,
    mut controls: ResMut<Controls>,
    locale: Res<I18n>,
    catalog: Res<Catalog>,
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
    let loading = client.protocols.progress(client.id);
    let held = game.inventory.slot(game.selected);
    let in_zone = show && active(&client);
    controls.hint = (controls.hint - time.delta_secs()).max(0.);
    let (rounds, index) = if in_zone && loading.is_none() {
        choices(&game, &controls)
    } else {
        Default::default()
    };
    for (kind, mut node, children, image, pressed) in &mut buttons {
        let (right, top, caption) = match kind {
            Control::Reload if in_zone => {
                if let Some(mut image) = image {
                    let x = if pressed || loading.is_some() {
                        64.
                    } else {
                        0.
                    };
                    image
                        .reborrow()
                        .map_unchanged(|im| &mut im.rect)
                        .set_if_neq(Some(Rect::new(x, 0., x + 64., 64.)));
                }
                (0., base, String::new())
            }
            Control::Ammo
                if in_zone && controls.hint > 0. && rounds.is_empty() && loading.is_none() =>
            {
                let hint = if !weapon_editor::supported(held.value) {
                    "protocol-weapon"
                } else {
                    match protocol_core::plan(&game.inventory, held, 0)
                        .err()
                        .unwrap_or(Instruction::Ready)
                    {
                        Instruction::Ready => "ui-weapon-ready",
                        Instruction::LoadArrow => "ui-shot-load-arrow",
                        Instruction::LoadBolt | Instruction::Pull => "ui-shot-load-bolt",
                        Instruction::LoadPowder => "ui-shot-load-powder",
                        Instruction::LoadWad => "protocol-wad",
                        Instruction::LoadBullet => "protocol-bullet",
                    }
                };
                (68., base + 30., text(hint))
            }
            Control::Ammo if rounds.len() > 1 => {
                let ammo = rounds[index];
                (
                    68.,
                    base + 30.,
                    format!("{} (X)", locale.item_name(ammo, catalog.name(ammo))),
                )
            }
            Control::Configure if show && near.is_some() => (
                68.,
                base + if in_zone { 66. } else { 12. },
                format!("{} (P)", text("protocol-configure")),
            ),
            Control::Pack
                if show
                    && game.rules.mode != Mode::Adventure
                    && near.is_some_and(|c| c.owner == client.id) =>
            {
                (
                    68.,
                    base + if in_zone { 92. } else { 38. },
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

fn animate(client: Res<Client>, mut held: Query<&mut Transform, With<first_person::Held>>) {
    let Some(t) = client.protocols.progress(client.id) else {
        return;
    };
    let lift = (t * std::f32::consts::PI).sin();
    for mut pose in &mut held {
        pose.translation += Vec3::new(-0.18, 0.10, 0.08) * lift;
        pose.rotate_z(0.65 * lift);
        pose.rotate_x(-0.36 * lift);
    }
}
