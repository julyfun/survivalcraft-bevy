//! Local input/camera only. Movement, collisions, survival and block actions run on ServerApp.
use crate::{Page, Session, client::Client};
use bevy::{
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    prelude::*,
};
#[derive(Component)]
pub struct Player {
    pub yaw: f32,
    pub pitch: f32,
    pub motion: crate::camera_motion::Motion,
    pub bob: crate::walk_bob::State,
}
impl Default for Player {
    fn default() -> Self {
        Self {
            yaw: -1.8,
            pitch: -0.12,
            motion: Default::default(),
            bob: Default::default(),
        }
    }
}
pub fn smooth_camera(
    game: Res<Session>,
    client: Res<Client>,
    mut camera: Single<(&mut Transform, &Player)>,
) {
    if client.prediction.ready()
        && game.playing
        && !game.sleep.as_ref().is_some_and(super::sleep::View::blocked)
    {
        return;
    }
    if game.intro.is_none()
        && game.health > 0.
        && let Some(position) = camera.1.motion.sample(std::time::Instant::now())
    {
        camera.0.translation = position;
    }
}
type Controls<'w> = (
    Res<'w, ButtonInput<KeyCode>>,
    Res<'w, AccumulatedMouseMotion>,
    Res<'w, AccumulatedMouseScroll>,
    Res<'w, ButtonInput<MouseButton>>,
    Res<'w, crate::throwable::Profiles>,
);
#[expect(
    clippy::too_many_arguments,
    reason = "desktop controls, replicated world and independent modal contexts"
)]
pub fn move_player(
    controls: Controls,
    mut game: ResMut<Session>,
    mut client: ResMut<Client>,
    world: Res<crate::terrain::Terrain>,
    mut camera: Single<(&mut Transform, &mut Player)>,
    dialog: Option<Res<crate::creative_ui::CategoryDialog>>,
    stats_dialog: Option<Res<crate::vital_stats_ui::DialogState>>,
    voltage: Option<Res<crate::voltage_ui::State>>,
) {
    let (keys, motion, scroll, mouse, throwables) = controls;
    let (pos, p) = &mut *camera;
    game.selected = game
        .selected
        .min(game.inventory.visible.saturating_sub(1) as usize);
    let stats_modal = stats_dialog.as_ref().is_some_and(|d| d.open())
        || voltage.as_ref().is_some_and(|v| v.blocks());
    let sleep_blocked = game.sleep.as_ref().is_some_and(super::sleep::View::blocked);
    let wake_input =
        keys.get_just_pressed().next().is_some() || mouse.get_just_pressed().next().is_some();
    if game.playing
        && game.health > 0.
        && wake_input
        && game.sleep.as_ref().is_some_and(|s| s.manual_wake)
        && dialog.as_ref().is_none_or(|d| !d.open)
    {
        client.queue(crate::protocol::Intent::WakeUp);
    }
    let control = !sleep_blocked
        && game.playing
        && game.health > 0.
        && game.intro.is_none()
        && !game.just_entered
        && !stats_modal
        && !crate::time_controls::pointer_requested(&game, &keys);
    if game.playing
        && game.health <= 0.
        && game.life.as_ref().is_some_and(|s| s.respawn_ready)
        && (keys.get_just_pressed().next().is_some() || mouse.get_just_pressed().next().is_some())
    {
        if game.rules.respawn_action() == crate::world_rules::DeathAction::Menu {
            game.playing = false;
            game.page = Page::Pause;
            game.save_now = true;
        } else {
            client.queue(crate::protocol::Intent::Respawn);
        }
    }
    if control {
        p.yaw =
            (p.yaw - motion.delta.x * 0.002 * game.sensitivity).rem_euclid(std::f32::consts::TAU);
        p.pitch = (p.pitch - motion.delta.y * 0.002 * game.sensitivity).clamp(-1.553, 1.553);
        pos.rotation = Quat::from_euler(EulerRot::YXZ, p.yaw, p.pitch, 0.);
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
            game.selected = crate::hotbar::selected(
                (game.selected as i32).saturating_sub(steps),
                game.inventory.visible,
            ) as usize;
        }
    }
    let shift = [KeyCode::ShiftLeft, KeyCode::ShiftRight];
    let dir = |plus, minus| (keys.pressed(plus) as i8 - keys.pressed(minus) as i8) as f32;
    client.input.axes = if control {
        [
            dir(KeyCode::KeyD, KeyCode::KeyA),
            f32::from(u8::from(keys.pressed(KeyCode::Space)))
                - f32::from(u8::from(keys.any_pressed(shift))),
            dir(KeyCode::KeyS, KeyCode::KeyW),
        ]
    } else {
        [0.; 3]
    };
    client.input.yaw = p.yaw;
    client.input.pitch = p.pitch;
    client.input.selected = game.selected as u8;
    // ComponentInput keeps Q available while a modal inventory panel is open;
    // actual dialogs and the pause/menu still suppress it.
    let can_drop = !sleep_blocked
        && (game.playing || matches!(game.page, Page::Craft | Page::Stats))
        && game.health > 0.
        && game.intro.is_none()
        && !game.just_entered
        && dialog.is_none_or(|d| !d.open)
        && !stats_modal;
    if can_drop && keys.just_pressed(KeyCode::KeyQ) && game.inventory.slot(game.selected).count > 0
    {
        client.queue(crate::protocol::Intent::Drop {
            slot: game.selected as u8,
            expected: game.inventory.slot(game.selected),
        });
    }
    client.input.active =
        client.connected && (game.playing || matches!(game.page, Page::Craft | Page::Stats));
    client.input.dig = control && mouse.pressed(MouseButton::Left);
    client.dig_pressed = control && (client.dig_pressed || mouse.just_pressed(MouseButton::Left));
    client.input.jump |= control && keys.just_pressed(KeyCode::Space);
    client.input.toggle_flight |= control && !game.survival && keys.just_pressed(KeyCode::KeyF);
    client.input.toggle_crouch |= control && keys.any_just_pressed(shift);
    let weapon = game
        .held()
        .is_some_and(|v| crate::weapon_aim::supported(v, &throwables));
    client.input.aim = control && weapon && mouse.pressed(MouseButton::Right);
    client.input.aim_started |= control && weapon && mouse.just_pressed(MouseButton::Right);
    client.input.cancel_aim |= !control;
    client.input.use_item |= control && mouse.just_pressed(MouseButton::Right);
    client.input.target = crate::raycast::action(
        &world,
        pos.translation,
        *pos.forward(),
        game.held(),
        client.input.dig || client.dig_pressed,
        game.survival,
    )
    .map(|h| crate::protocol::Target {
        cell: h.cell.to_array(),
        value: world.value(h.cell),
        revision: client.revision(crate::terrain::key(h.cell)),
    });
}
pub fn sound(commands: &mut Commands, assets: &AssetServer, path: &'static str) {
    commands.spawn((
        AudioPlayer::new(assets.load(path)),
        PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::Linear(
            crate::sound_settings::device_volume(1.),
        )),
    ));
}
