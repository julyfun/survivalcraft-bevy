//! Local player desktop & touch input handling.
use crate::touch_controls;
use bevy::platform::time::Instant;
use bevy::{
    input::{
        mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
        touch::Touches,
    },
    prelude::*,
    window::PrimaryWindow,
};
use sc_client::{Page, Player, Session, client::Client, keybindings as action, options};
use sc_world::{protocol::ActionRay, raycast, terrain::Terrain};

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

fn center_ray(
    eye: &Transform,
    camera: Transform,
    world: &Terrain,
    bodies: impl Iterator<Item = sc_world::locomotion::Body>,
    held: Option<u32>,
    dig: bool,
) -> (Vec3, Option<sc_world::terrain::RayHit>) {
    let start = camera.translation;
    let dir = *camera.forward();
    let hit = raycast::action_with_reach(world, start, dir, held, dig, 15.);
    let body = bodies
        .filter_map(|body| {
            let (min, max) = body.bounds();
            raycast::ray_box(start, dir, min, max)
        })
        .min_by(f32::total_cmp);
    let (hit, _) = raycast::select(hit, body);
    let distance = hit.as_ref().map(|h| h.distance).or(body);
    let Some(distance) = distance else {
        return (dir, None);
    };
    let delta = start + dir * distance - eye.translation;
    if delta.dot(*eye.forward()) <= 0. {
        return (dir, None);
    }
    (delta.normalize(), hit)
}

#[derive(Default)]
struct Click {
    attack: bool,
    dig: bool,
    dig_pressed: bool,
    use_item: bool,
}

#[derive(Default)]
pub enum Press {
    #[default]
    Idle,
    Pending(Instant),
    Digging,
}

impl Press {
    fn mouse_click(&mut self, mouse: &ButtonInput<MouseButton>, now: Instant) -> Click {
        let mut click = Click {
            use_item: mouse.just_pressed(MouseButton::Right),
            ..default()
        };
        if mouse.just_pressed(MouseButton::Left) {
            *self = Self::Pending(now);
        }
        if let Self::Pending(start) = self {
            if (now - *start).as_secs_f64() >= touch_controls::HOLD_SECONDS {
                *self = Self::Digging;
                click.dig_pressed = true;
            } else {
                click.attack = mouse.just_released(MouseButton::Left);
            }
        }
        if !mouse.pressed(MouseButton::Left) {
            *self = Self::Idle;
        }
        click.dig = matches!(self, Self::Digging);
        click
    }
}

type Controls<'w, 's> = (
    Local<'s, Press>,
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
    let (
        mut press,
        keys,
        motion,
        scroll,
        mouse,
        throwables,
        catalog,
        options,
        touches,
        mut contacts,
    ) = controls;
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
    let mut touch = contacts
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
    let external = game.external_camera() && client.active_scope(&game).is_none();
    let action_control = control && !game.map_open;
    if client.input.selected != game.selected as u8
        || external != matches!(client.input.action_ray, ActionRay::Center(_))
        || !action_control
    {
        *press = Press::Idle;
        if let Some(state) = contacts.as_mut() {
            state.cancel_view();
        }
        touch.place = None;
        touch.dig = None;
        touch.dig_pressed = false;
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
    let mouse_control = action_control && !touch_mode;
    let held = game.held();
    let scoped = held.is_some_and(sc_world::plugin_items::has_attachment);
    let touch_direction = touch
        .dig
        .or(touch.place)
        .filter(|_| !external)
        .and_then(|point| {
            let view = (*view)?;
            let window = window.as_deref()?;
            let point =
                touch_target_point(point, window.resolution.size(), view.logical_target_size()?)?;
            Some(
                *view
                    .viewport_to_world(&GlobalTransform::from(**pos), point)
                    .ok()?
                    .direction,
            )
        });
    let weapon_click = scoped || held.is_some_and(sc_world::slash::machete);
    let delayed = external || (!game.survival && !weapon_click);
    if !mouse_control || !delayed {
        *press = Press::Idle;
    }
    let click = if delayed && mouse_control {
        press.mouse_click(&mouse, Instant::now())
    } else if external {
        let place = held.is_some_and(|item| {
            catalog
                .as_ref()
                .and_then(|c| c.blocks.get(&((item & 1023) as u16)))
                .is_some_and(|b| b.placeable)
        });
        Click {
            attack: touch.place.is_some() && !place,
            use_item: touch.place.is_some() && place,
            dig: touch.dig.is_some(),
            dig_pressed: touch.dig_pressed,
        }
    } else {
        let down = mouse_control && mouse.pressed(MouseButton::Left)
            || touch.dig.is_some() && touch_direction.is_some();
        let pressed = mouse_control && mouse.just_pressed(MouseButton::Left)
            || touch.dig_pressed && touch_direction.is_some();
        Click {
            attack: weapon_click && pressed,
            dig: !weapon_click && down,
            dig_pressed: !weapon_click && pressed,
            use_item: mouse_control && mouse.just_pressed(MouseButton::Right)
                || touch.place.is_some() && touch_direction.is_some(),
        }
    };
    client.input.jump |= (control && tapped(action::JUMP)) || touch.jump;
    client.input.view_directed_flight =
        client.view_directed_flight && keyboard_z == 0. && touch.movement.y != 0.;
    client.input.toggle_flight |= control && !game.survival && tapped(action::FLIGHT);
    client.input.toggle_mount |= control && tapped(action::MOUNT);
    client.input.toggle_crouch |= control && tapped(action::CROUCH);
    let weapon = !scoped && held.is_some_and(|v| sc_world::weapon_aim::supported(v, &throwables));
    let touch_aim = !external && touch_direction.is_some() && touch.dig.is_some();
    client.input.aim =
        weapon && (touch_aim || (mouse_control && mouse.pressed(MouseButton::Right)));
    client.input.aim_started |= weapon
        && ((touch_aim && touch.dig_pressed)
            || (mouse_control && mouse.just_pressed(MouseButton::Right)));
    if scoped && click.use_item {
        client.input.zoom_steps = (client.input.zoom_steps + 1) % 3;
    }
    client.input.cancel_aim |= !action_control;
    // A queued pointer action owns its ray and target until the next network tick.
    if (client.dig_pressed || client.input.use_item || client.input.fire_weapon)
        && let Some(dir) = client.input.action_ray.direction()
    {
        if dir.dot(*pos.forward()) > 0. {
            client.input.dig &= click.dig;
            return;
        }
        client.dig_pressed = false;
        client.input.use_item = false;
        client.input.fire_weapon = false;
    }
    client.input.dig = click.dig;
    client.dig_pressed |= click.dig_pressed;
    client.input.fire_weapon |= click.attack;
    client.input.use_item |= click.use_item && !scoped && !click.attack;
    if !external && touch_mode && touch_direction.is_none() {
        client.input.action_ray = ActionRay::View;
        client.input.target = None;
        return;
    }
    let dig = client.input.dig || client.dig_pressed;
    let (ray, picked) = if external {
        let camera = p.bob.view(**pos, &world);
        let bodies = catalog
            .as_deref()
            .into_iter()
            .flat_map(|c| bodies(&client, c));
        let (dir, picked) = center_ray(pos, camera, &world, bodies, held, dig);
        (ActionRay::Center(dir.to_array()), picked)
    } else {
        let ray = touch_direction.map_or(ActionRay::View, |d| ActionRay::Touch(d.to_array()));
        (ray, None)
    };
    client.input.action_ray = ray;
    client.input.target = raycast::action(
        &world,
        pos.translation,
        ray.direction().unwrap_or(*pos.forward()),
        held,
        dig,
        game.survival,
    )
    .filter(|hit| {
        !external || picked.is_some_and(|p| p.cell == hit.cell && (dig || p.face == hit.face))
    })
    .map(|hit| sc_world::protocol::Target {
        cell: hit.cell.to_array(),
        value: world.value(hit.cell),
        revision: client.revision(sc_world::terrain::key(hit.cell)),
    });
}

#[test]
fn mouse_click_separates_attack_and_hold_even_on_the_release_frame() {
    let start = Instant::now();
    for (ms, released) in [(0, true), (199, true), (200, true), (201, false)] {
        let mut press = Press::Idle;
        let mut mouse = ButtonInput::default();
        mouse.press(MouseButton::Left);
        let click = press.mouse_click(&mouse, start);
        assert!(!click.attack && !click.dig && !click.dig_pressed);
        mouse.clear();
        if released {
            mouse.release(MouseButton::Left);
        }
        let click = press.mouse_click(&mouse, start + std::time::Duration::from_millis(ms));
        assert_eq!(click.attack, ms < 200);
        assert_eq!(click.dig_pressed, ms >= 200);
        assert_eq!(click.dig, !released);
        mouse.clear();
        mouse.release(MouseButton::Left);
        let click = press.mouse_click(&mouse, start + std::time::Duration::from_secs(1));
        assert!(!click.attack && !click.dig && !click.dig_pressed);
    }
}

#[test]
fn center_ray_converges_on_the_near_wall_even_when_the_eye_faces_another_block() {
    let mut world = Terrain::new(0, true);
    let eye = Transform::from_xyz(0.8, 90.5, 0.5);
    let camera = sc_client::walk_bob::State::default().view(eye, &world);
    for x in 0..=1 {
        world.edit(IVec3::new(x, 90, -1), 3);
    }
    let (dir, cell) = center_ray(&eye, camera, &world, std::iter::empty(), None, true);
    let cell = cell.unwrap().cell;
    assert_eq!(cell, IVec3::new(1, 90, -1));
    let hit = raycast::action(&world, eye.translation, dir, None, true, true).unwrap();
    assert_eq!(hit.cell, cell);
}
