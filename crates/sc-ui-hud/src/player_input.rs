//! Local player desktop & touch input handling.
use crate::touch_controls;
use bevy::{
    input::{
        mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
        touch::Touches,
    },
    prelude::*,
    window::PrimaryWindow,
};
use sc_client::{Page, Player, Session, client::Client, keybindings as action, options};

pub(crate) fn bodies<'a>(
    client: &'a Client,
    catalog: &'a sc_world::catalog::Catalog,
) -> impl Iterator<Item = sc_world::locomotion::Body> + 'a {
    // Read-only reconstruction of snapshot body bounds. The server repeats the query.
    let mount = client.riding.and_then(sc_world::riding::RidingView::seated);
    client
        .others
        .iter()
        .map(|v| sc_world::locomotion::Body {
            position: (Vec3::from_array(v.position)
                - sc_world::locomotion::eye_offset(v.crouch, v.yaw))
            .to_array(),
            profile: catalog.creatures.bodies.get("Player").copied().unwrap_or_default(),
            crouch: v.crouch,
            ..default()
        })
        .chain(client.creatures.iter().filter(move |v| Some(v.id) != mount).map(|v| sc_world::locomotion::Body {
            position: v.position,
            profile: catalog.creatures.bodies.get(&v.model).copied().unwrap_or_default(),
            ..default()
        }))
}

fn focus_distance(
    client: &Client,
    catalog: &sc_world::catalog::Catalog,
    start: Vec3,
    dir: Vec3,
    limit: f32,
) -> f32 {
    bodies(client, catalog)
        .filter_map(|body| {
            let (min, max) = body.bounds();
            sc_world::raycast::ray_box(start, dir, min, max)
        })
        .fold(limit, f32::min)
}

type Controls<'w> = (
    Res<'w, ButtonInput<KeyCode>>,
    Res<'w, AccumulatedMouseMotion>,
    Res<'w, AccumulatedMouseScroll>,
    Res<'w, ButtonInput<MouseButton>>,
    Res<'w, sc_world::throwable::Profiles>,
    Option<Res<'w, sc_world::catalog::Catalog>>,
    Res<'w, options::Options>,
    Option<Res<'w, Touches>>,
    Option<ResMut<'w, touch_controls::State>>,
);

fn touch_target_point(point: Vec2, window_size: Vec2, target_size: Vec2) -> Option<Vec2> {
    (window_size.min_element() > 0.).then(|| point * target_size / window_size)
}

#[test]
fn touch_picking_preserves_the_same_screen_position_on_a_scaled_target() {
    let window = Vec2::new(960., 450.);
    let target = Vec2::new(1843., 864.);
    for fraction in [
        Vec2::ZERO,
        Vec2::splat(0.5),
        Vec2::new(0.25, 0.75),
        Vec2::ONE,
    ] {
        assert_eq!(
            touch_target_point(window * fraction, window, target),
            Some(target * fraction),
        );
    }
    assert_eq!(touch_target_point(Vec2::ZERO, Vec2::ZERO, target), None);
}

type MoreChatHover<'w, 's> = Query<
    'w,
    's,
    (
        Option<&'static bevy::picking::hover::Hovered>,
        Has<bevy::ui::Pressed>,
        Option<&'static crate::survival_hud::Panel>,
        Option<&'static crate::time_controls::MoreAction>,
    ),
    Or<(
        With<crate::survival_hud::Panel>,
        With<crate::time_controls::MoreAction>,
    )>,
>;

#[expect(
    clippy::too_many_arguments,
    reason = "desktop controls, replicated world and independent modal contexts"
)]
pub fn move_player(
    controls: Controls,
    mut game: ResMut<Session>,
    mut client: ResMut<Client>,
    seats: sc_client::camera_motion::Seats,
    world: Res<sc_world::terrain::Terrain>,
    mut camera: Single<(&mut Transform, &mut Player, Option<&Camera>)>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    dialog: Option<Res<crate::creative_ui::CategoryDialog>>,
    stats_dialog: Option<Res<crate::vital_stats_ui::DialogState>>,
    editor: Option<Res<crate::edit_ui::State>>,
    gesture: Option<Res<crate::inventory_ui::Gesture>>,
    chat: Option<Res<crate::messages_ui::ChatComposer>>,
    more_chat_hover: MoreChatHover,
) {
    let (keys, motion, scroll, mouse, throwables, catalog, options, touches, mut touch) = controls;
    let focused = window.as_deref().is_none_or(|w| w.focused);
    let shortcut_keys = [KeyCode::SuperLeft, KeyCode::SuperRight, KeyCode::PrintScreen];
    let system_shortcut =
        keys.any_pressed(shortcut_keys) || keys.any_just_pressed(shortcut_keys);
    let pressed = |action| options.keybindings.pressed(action, &keys);
    let tapped = |action| !system_shortcut && options.keybindings.just_pressed(action, &keys);
    let touch_mode = options.controls == options::Controls::Touch;
    let touch_unit = touch_controls::touch_unit(window.as_deref().copied());
    let (pos, p, view) = &mut *camera;
    game.selected = game
        .selected
        .min(game.inventory.visible.saturating_sub(1) as usize);
    let chat_modal = chat.as_deref().is_some_and(crate::messages_ui::ChatComposer::blocks);
    let stats_modal = chat_modal
        || stats_dialog.as_ref().is_some_and(|d| d.open())
        || editor.as_ref().is_some_and(|v| v.blocks());
    let clicking_more_chat = more_chat_hover.iter().any(|(hovered, pressed, panel, action)| {
        let is_target = matches!(panel, Some(crate::survival_hud::Panel::More))
            || matches!(action, Some(crate::time_controls::MoreAction::Chat));
        is_target && (pressed || hovered.is_some_and(bevy::picking::hover::Hovered::get))
    });
    let sleep_blocked = game
        .sleep
        .as_ref()
        .is_some_and(sc_world::sleep::View::blocked);
    let key_wake = keys.get_just_pressed().next().is_some();
    let pointer_wake = !clicking_more_chat
        && (mouse.get_just_pressed().next().is_some()
            || touches.is_some_and(|touches| touches.iter_just_pressed().next().is_some()));
    let wake_input = focused && !system_shortcut && (key_wake || pointer_wake);
    if game.playing
        && game.health > 0.
        && wake_input
        && !stats_modal
        && game.sleep.as_ref().is_some_and(|s| s.manual_wake)
        && dialog.as_ref().is_none_or(|d| !d.open)
    {
        client.queue(sc_world::protocol::Intent::WakeUp);
    }
    let move_control = focused
        && !sleep_blocked
        && game.playing
        && game.health > 0.
        && game.intro.is_none()
        && !game.just_entered
        && !stats_modal
        && (touch_mode
            || (!crate::survival_hud::input_blocked()
                && !gesture.is_some_and(|g| g.mouse_active())));
    let control =
        move_control && (touch_mode || !crate::survival_hud::pointer_requested(&game, &keys));
    let touch = touch
        .as_mut()
        .map_or_else(touch_controls::Frame::default, |state| {
            state.frame(control && touch_mode, options.move_sensitivity, touch_unit)
        });
    if game.playing
        && game.health <= 0.
        && !stats_modal
        && game.life.as_ref().is_some_and(|s| s.respawn_ready)
        && wake_input
    {
        if game.rules.respawn_action() == sc_world::world_rules::DeathAction::Menu {
            game.playing = false;
            game.page = Page::Pause;
            game.save_now = true;
        } else {
            client.queue(sc_world::protocol::Intent::Respawn);
        }
    }
    if control {
        if tapped(action::CAMERA) {
            game.toggle_camera();
        }
        let look = if touch_mode {
            (touch.look / touch_unit)
                * sc_client::sensitivity::touch_look_scale(options.look_sensitivity)
        } else if !game.map_open {
            motion.delta * sc_client::sensitivity::mouse_look_scale(options.look_sensitivity)
        } else {
            Vec2::ZERO
        } / client.zoom_factor(&game);
        p.yaw = (p.yaw - look.x).rem_euclid(std::f32::consts::TAU);
        p.pitch = (p.pitch - look.y).clamp(-1.553, 1.553);
        for (i, slot) in action::HOTBAR.into_iter().enumerate() {
            if tapped(slot) {
                game.selected = i.min(game.inventory.visible.saturating_sub(1) as usize);
            }
        }
        if !game.map_open && scroll.delta.y != 0. {
            let steps = match scroll.unit {
                bevy::input::mouse::MouseScrollUnit::Line => scroll.delta.y,
                bevy::input::mouse::MouseScrollUnit::Pixel => scroll.delta.y / 120.,
            } as i32;
            game.selected = sc_world::hotbar::selected(
                (game.selected as i32).saturating_sub(steps),
                game.inventory.visible,
            ) as usize;
        }
    }
    p.update_camera(pos, &game, &client, &seats, control);
    let dir = |plus, minus| (pressed(plus) as i8 - pressed(minus) as i8) as f32;
    let keyboard_z = dir(action::BACK, action::FORWARD);
    client.input.axes = if move_control {
        [
            (dir(action::RIGHT, action::LEFT) + touch.movement.x).clamp(-1., 1.),
            if control {
                dir(action::JUMP, action::CROUCH)
            } else {
                0.
            },
            (keyboard_z + touch.movement.y).clamp(-1., 1.),
        ]
    } else {
        [0.; 3]
    };
    client.input.yaw = p.yaw;
    client.input.pitch = p.pitch;
    if client.input.selected != game.selected as u8 {
        client.input.fire_weapon = false;
        client.input.use_item = false;
        client.dig_pressed = false;
    }
    client.input.selected = game.selected as u8;
    let can_drop = focused
        && !sleep_blocked
        && (game.playing || matches!(game.page, Page::Craft | Page::Stats))
        && game.health > 0.
        && game.intro.is_none()
        && !game.just_entered
        && dialog.is_none_or(|d| !d.open)
        && !stats_modal;
    if can_drop && tapped(action::DROP) && game.inventory.slot(game.selected).count > 0 {
        client.queue(sc_world::protocol::Intent::Drop {
            slot: game.selected as u8,
            expected: game.inventory.slot(game.selected),
        });
    }
    client.input.active =
        client.connected && (game.playing || matches!(game.page, Page::Craft | Page::Stats));
    let mouse_control = control && !touch_mode && !game.map_open;
    let external = game.external_camera() && client.active_scope(&game).is_none();
    let touch_direction = touch.dig.or(touch.place).and_then(|point| {
        let view = (*view)?;
        let window = window.as_deref()?;
        let point =
            touch_target_point(point, window.resolution.size(), view.logical_target_size()?)?;
        let camera = if external { p.bob.view(**pos) } else { **pos };
        let ray = view.viewport_to_world(&GlobalTransform::from(camera), point).ok()?;
        if camera.translation == pos.translation {
            return Some(*ray.direction);
        }
        // Pick from the shoulder, then validate the actual action from the eye below.
        let start = camera.translation;
        let hit = sc_world::raycast::action(
            &world, start, *ray.direction, game.held(), touch.dig.is_some(), false,
        );
        let limit = hit.map_or(15., |hit| hit.distance);
        let target = start + ray.direction * focus_distance(&client, catalog.as_deref()?, start, *ray.direction, limit);
        let delta = target - pos.translation;
        (delta.dot(*pos.forward()) > 0.).then(|| delta.normalize())
    });
    let touch_dig = touch.dig.is_some() && touch_direction.is_some();
    let held = game.held();
    let scoped = held.is_some_and(sc_world::plugin_items::has_attachment);
    let left_down = (mouse_control && mouse.pressed(MouseButton::Left)) || touch_dig;
    let left_pressed =
        (touch_dig && touch.dig_pressed) || (mouse_control && mouse.just_pressed(MouseButton::Left));
    let right_pressed = (mouse_control && mouse.just_pressed(MouseButton::Right))
        || (touch.place.is_some() && touch_direction.is_some());
    let weapon_click = scoped || held.is_some_and(sc_world::slash::machete);
    client.input.dig = !weapon_click && left_down;
    client.dig_pressed = !weapon_click && control && (client.dig_pressed || left_pressed);
    client.input.fire_weapon |= weapon_click && control && left_pressed;
    client.input.jump |= (control && tapped(action::JUMP)) || touch.jump;
    client.input.view_directed_flight =
        client.view_directed_flight && keyboard_z == 0. && touch.movement.y != 0.;
    client.input.toggle_flight |= control && !game.survival && tapped(action::FLIGHT);
    client.input.toggle_mount |= control && tapped(action::MOUNT);
    client.input.toggle_crouch |= control && tapped(action::CROUCH);
    let weapon = !scoped && held.is_some_and(|v| sc_world::weapon_aim::supported(v, &throwables));
    client.input.aim =
        weapon && (touch_dig || (mouse_control && mouse.pressed(MouseButton::Right)));
    client.input.aim_started |= weapon
        && ((touch_dig && touch.dig_pressed)
            || (mouse_control && mouse.just_pressed(MouseButton::Right)));
    if scoped && right_pressed {
        client.input.zoom_steps = (client.input.zoom_steps + 1) % 3;
    }
    client.input.cancel_aim |= !control;
    client.input.use_item |= right_pressed && !scoped;
    if !touch_mode || touch_direction.is_some() {
        client.input.action_direction = touch_direction.map(|ray| ray.to_array());
        let hit = sc_world::raycast::action(
            &world,
            pos.translation,
            touch_direction.unwrap_or(*pos.forward()),
            game.held(),
            client.input.dig || client.dig_pressed,
            game.survival,
        );
        if external && let Some(catalog) = catalog.as_deref() {
            let limit = hit.as_ref().map_or(50., |h| h.distance);
            p.bob.aim_distance = focus_distance(&client, catalog, pos.translation, *pos.forward(), limit);
        }
        client.input.target = hit.map(|h| sc_world::protocol::Target {
            cell: h.cell.to_array(),
            value: world.value(h.cell),
            revision: client.revision(sc_world::terrain::key(h.cell)),
        });
    } else if !control || !(client.dig_pressed || client.input.use_item || client.input.fire_weapon)
    {
        client.input.action_direction = None;
        client.input.target = None;
    }
}
