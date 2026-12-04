//! Read-only death camera and original death message; no simulation writes.
use crate::{Page, Player, Session, terrain::Terrain};
use bevy::prelude::*;
#[derive(Resource, Default)]
pub struct DeathCamera {
    best: Option<Vec3>,
}
#[derive(Component)]
pub struct Message;
pub fn setup(mut commands: Commands) {
    commands.spawn((
        Message,
        Text::default(),
        TextFont {
            font_size: FontSize::Px(32.),
            ..default()
        },
        TextColor(Color::WHITE),
        TextLayout::default().with_justify(Justify::Center),
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.),
            top: Val::Percent(15.),
            ..default()
        },
        ZIndex(12),
        Visibility::Hidden,
        Pickable::IGNORE,
    ));
}
pub fn best_position(world: &Terrain, target: Vec3) -> Vec3 {
    let mut best = None;
    for i in 0..36 {
        let angle = 1. + std::f32::consts::PI * 2. * i as f32 / 36.;
        let direction = crate::explosions::normalized(Vec3::new(
            f64::from(angle).sin() as f32,
            0.5,
            f64::from(angle).cos() as f32,
        ));
        let end = target + direction * 6.;
        let point = crate::raycast::segment_matching(world, target, end, |v| {
            !crate::thermal::properties(v).transparent
        })
        .map_or(end, |hit| hit.cell.as_vec3() + Vec3::splat(0.5) - direction);
        if best.is_none_or(|p: Vec3| {
            crate::explosions::length(point - target) > crate::explosions::length(p - target)
        }) {
            best = Some(point);
        }
    }
    best.unwrap_or(target)
}
#[expect(
    clippy::too_many_arguments,
    reason = "death view scene and camera queries"
)]
pub fn update(
    game: Res<Session>,
    client: Res<crate::client::Client>,
    locale: Res<crate::i18n::I18n>,
    world: Res<Terrain>,
    time: Res<Time>,
    mut state: ResMut<DeathCamera>,
    mut camera: Single<&mut Transform, With<Player>>,
    avatars: Query<(&crate::client::PlayerAvatar, &Transform), Without<Player>>,
    mut message: Single<(&mut Text, &mut Visibility), With<Message>>,
) {
    if game.health > 0. || !game.started {
        state.best = None;
        *message.1 = Visibility::Hidden;
        return;
    }
    let Some(life) = game.life.as_ref() else {
        return;
    };
    let body_center = Vec3::from_array(life.center);
    let target = avatars
        .iter()
        .find(|(avatar, _)| avatar.0 == client.id)
        .map_or(body_center, |(_, pose)| {
            pose.translation + pose.up() * (0.5 * crate::locomotion::HEIGHT)
        });
    let best = *state
        .best
        .get_or_insert_with(|| best_position(&world, body_center));
    if (best - camera.translation).length() > 20. {
        camera.translation = best;
    }
    let delta = best - camera.translation;
    camera.translation += 1.5 * time.delta_secs() * delta;
    if (target - camera.translation).length_squared() > 0. {
        camera.look_at(target, Vec3::Y);
    }
    *message.1 = if game.playing && matches!(game.page, Page::Home) && life.respawn_ready {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    let cause = if life.cause.is_empty() {
        "Unknown"
    } else {
        &life.cause
    };
    let action = locale.text(match game.rules.respawn_action() {
        crate::world_rules::DeathAction::Menu => "ui-death-cruel",
        crate::world_rules::DeathAction::RestartAdventure => "ui-death-restart",
        crate::world_rules::DeathAction::Respawn => "ui-death-respawn",
    });
    let mut args = fluent_bundle::FluentArgs::new();
    args.set("cause", cause);
    args.set("action", action);
    message.0.0 = locale.format("ui-death-message", Some(&args));
}
