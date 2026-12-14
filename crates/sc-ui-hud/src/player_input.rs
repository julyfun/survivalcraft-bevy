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
use sc_client::{Page, Player, Session, client::Client, options};

type Controls<'w> = (
    Res<'w, ButtonInput<KeyCode>>,
    Res<'w, AccumulatedMouseMotion>,
    Res<'w, AccumulatedMouseScroll>,
    Res<'w, ButtonInput<MouseButton>>,
    Res<'w, sc_world::throwable::Profiles>,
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

#[expect(
    clippy::too_many_arguments,
    reason = "desktop controls, replicated world and independent modal contexts"
)]
pub fn move_player(
    controls: Controls,
    mut game: ResMut<Session>,
    mut client: ResMut<Client>,
    mut last_mount: Local<Option<(u64, f32)>>,
    world: Res<sc_world::terrain::Terrain>,
    mut camera: Single<(&mut Transform, &mut Player, Option<&Camera>)>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    dialog: Option<Res<crate::creative_ui::CategoryDialog>>,
    stats_dialog: Option<Res<crate::vital_stats_ui::DialogState>>,
    voltage: Option<Res<crate::voltage_ui::State>>,
    gesture: Option<Res<crate::inventory_ui::Gesture>>,
) {
    let (keys, motion, scroll, mouse, throwables, options, touches, mut touch) = controls;
    let touch_mode = options.controls == options::Controls::Touch;
    let touch_unit = touch_controls::touch_unit(window.as_deref().copied());
    let (pos, p, view) = &mut *camera;
    game.selected = game
        .selected
        .min(game.inventory.visible.saturating_sub(1) as usize);
    let stats_modal = stats_dialog.as_ref().is_some_and(|d| d.open())
        || voltage.as_ref().is_some_and(|v| v.blocks());
    let sleep_blocked = game
        .sleep
        .as_ref()
        .is_some_and(sc_world::sleep::View::blocked);
    let wake_input = keys.get_just_pressed().next().is_some()
        || mouse.get_just_pressed().next().is_some()
        || touches.is_some_and(|touches| touches.iter_just_pressed().next().is_some());
    if game.playing
        && game.health > 0.
        && wake_input
        && !stats_modal
        && game.sleep.as_ref().is_some_and(|s| s.manual_wake)
        && dialog.as_ref().is_none_or(|d| !d.open)
    {
        client.queue(sc_world::protocol::Intent::WakeUp);
    }
    let control = !sleep_blocked
        && game.playing
        && game.health > 0.
        && game.intro.is_none()
        && !game.just_entered
        && !stats_modal
        && (touch_mode
            || (!crate::survival_hud::pointer_requested(&game, &keys)
                && !gesture.is_some_and(|g| g.mouse_active())));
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
        let look = if touch_mode {
            (touch.look / touch_unit)
                * sc_client::sensitivity::touch_look_scale(options.look_sensitivity)
        } else {
            motion.delta * sc_client::sensitivity::mouse_look_scale(options.look_sensitivity)
        };
        p.yaw = (p.yaw - look.x).rem_euclid(std::f32::consts::TAU);
        p.pitch = (p.pitch - look.y).clamp(-1.553, 1.553);
        for (i, k) in [
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
            KeyCode::Digit5,
            KeyCode::Digit6,
            KeyCode::Digit7,
            KeyCode::Digit8,
            KeyCode::Digit9,
            KeyCode::Digit0,
        ]
        .iter()
        .enumerate()
        {
            if keys.just_pressed(*k) {
                game.selected = i.min(game.inventory.visible.saturating_sub(1) as usize);
            }
        }
        if scroll.delta.y != 0. {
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
    let mount = client
        .riding
        .filter(|ride| ride.phase == sc_world::riding::Phase::Riding)
        .and_then(|ride| client.creatures.iter().find(|c| c.id == ride.mount));
    if let Some(mount) = mount {
        let previous = last_mount
            .filter(|&(id, _)| id == mount.id)
            .map_or(mount.yaw, |(_, yaw)| yaw);
        (p.yaw, p.pitch) = sc_world::riding::riding_look(p.yaw, p.pitch, previous, mount.yaw);
    }
    *last_mount = mount.map(|c| (c.id, c.yaw));
    if control || mount.is_some() {
        pos.rotation = Quat::from_euler(EulerRot::YXZ, p.yaw, p.pitch, 0.);
    }
    let shift = [KeyCode::ShiftLeft, KeyCode::ShiftRight];
    let dir = |plus, minus| (keys.pressed(plus) as i8 - keys.pressed(minus) as i8) as f32;
    let keyboard_z = dir(KeyCode::KeyS, KeyCode::KeyW);
    client.input.axes = if control {
        [
            (dir(KeyCode::KeyD, KeyCode::KeyA) + touch.movement.x).clamp(-1., 1.),
            f32::from(u8::from(keys.pressed(KeyCode::Space)))
                - f32::from(u8::from(keys.any_pressed(shift))),
            (keyboard_z + touch.movement.y).clamp(-1., 1.),
        ]
    } else {
        [0.; 3]
    };
    client.input.yaw = p.yaw;
    client.input.pitch = p.pitch;
    client.input.selected = game.selected as u8;
    let can_drop = !sleep_blocked
        && (game.playing || matches!(game.page, Page::Craft | Page::Stats))
        && game.health > 0.
        && game.intro.is_none()
        && !game.just_entered
        && dialog.is_none_or(|d| !d.open)
        && !stats_modal;
    if can_drop && keys.just_pressed(KeyCode::KeyQ) && game.inventory.slot(game.selected).count > 0
    {
        client.queue(sc_world::protocol::Intent::Drop {
            slot: game.selected as u8,
            expected: game.inventory.slot(game.selected),
        });
    }
    client.input.active =
        client.connected && (game.playing || matches!(game.page, Page::Craft | Page::Stats));
    let mouse_control = control && !touch_mode;
    let touch_direction = touch.dig.or(touch.place).and_then(|point| {
        let view = (*view)?;
        let window = window.as_deref()?;
        let point =
            touch_target_point(point, window.resolution.size(), view.logical_target_size()?)?;
        view.viewport_to_world(&GlobalTransform::from(**pos), point)
            .ok()
            .map(|ray| *ray.direction)
    });
    let touch_dig = touch.dig.is_some() && touch_direction.is_some();
    client.input.dig = (mouse_control && mouse.pressed(MouseButton::Left)) || touch_dig;
    client.dig_pressed = control
        && (client.dig_pressed
            || (touch_dig && touch.dig_pressed)
            || (mouse_control && mouse.just_pressed(MouseButton::Left)));
    client.input.jump |= (control && keys.just_pressed(KeyCode::Space)) || touch.jump;
    client.input.view_directed_flight =
        client.view_directed_flight && keyboard_z == 0. && touch.movement.y != 0.;
    client.input.toggle_flight |= control && !game.survival && keys.just_pressed(KeyCode::KeyF);
    client.input.toggle_mount |= control && keys.just_pressed(KeyCode::KeyR);
    client.input.toggle_crouch |= control && keys.any_just_pressed(shift);
    let weapon = game
        .held()
        .is_some_and(|v| sc_world::weapon_aim::supported(v, &throwables));
    client.input.aim =
        weapon && (touch_dig || (mouse_control && mouse.pressed(MouseButton::Right)));
    client.input.aim_started |= weapon
        && ((touch_dig && touch.dig_pressed)
            || (mouse_control && mouse.just_pressed(MouseButton::Right)));
    client.input.cancel_aim |= !control;
    client.input.use_item |= (mouse_control && mouse.just_pressed(MouseButton::Right))
        || (touch.place.is_some() && touch_direction.is_some());
    if !touch_mode || touch_direction.is_some() {
        client.input.action_direction = touch_direction.map(|ray| ray.to_array());
        client.input.target = sc_world::raycast::action(
            &world,
            pos.translation,
            touch_direction.unwrap_or(*pos.forward()),
            game.held(),
            client.input.dig || client.dig_pressed,
            game.survival,
        )
        .map(|h| sc_world::protocol::Target {
            cell: h.cell.to_array(),
            value: world.value(h.cell),
            revision: client.revision(sc_world::terrain::key(h.cell)),
        });
    } else if !control || !(client.dig_pressed || client.input.use_item) {
        client.input.action_direction = None;
        client.input.target = None;
    }
}
