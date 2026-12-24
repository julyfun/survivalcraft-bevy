//! Read-only death camera and original death message; no simulation writes.
use sc_client::{
    Player,
    Session,
};
use sc_world::terrain::Terrain;
use bevy::prelude::*;
#[derive(Resource, Default)]
pub struct DeathCamera {
    best: Option<Vec3>,
}
#[derive(Component)]
pub struct Message;
#[derive(Component)]
pub struct Title;
#[derive(Component)]
pub struct Details;
pub fn setup(mut commands: Commands) {
    commands
        .spawn((
            sc_client::bridge::WorldScoped,
            Message,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.),
                top: Val::Percent(15.),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(14.),
                ..default()
            },
            ZIndex(12),
            Visibility::Hidden,
            Pickable::IGNORE,
        ))
        .with_children(|p| {
            p.spawn((Title, death_label(40.)));
            p.spawn((Details, death_label(26.)));
        });
}

fn death_label(size: f32) -> impl Bundle {
    (
        sc_client::bridge::ui_label("", size),
        TextLayout::justify(Justify::Center),
        sc_client::bridge::TextOutline::with_shadow(),
    )
}
pub fn best_position(world: &Terrain, target: Vec3) -> Vec3 {
    let mut best = None;
    for i in 0..36 {
        let angle = 1. + std::f32::consts::PI * 2. * i as f32 / 36.;
        let direction = sc_world::explosions::normalized(Vec3::new(
            f64::from(angle).sin() as f32,
            0.5,
            f64::from(angle).cos() as f32,
        ));
        let end = target + direction * 6.;
        let point = sc_world::raycast::segment_matching(world, target, end, |v| {
            !sc_world::thermal::properties(v).transparent
        })
        .map_or(end, |hit| hit.cell.as_vec3() + Vec3::splat(0.5) - direction);
        if best.is_none_or(|p: Vec3| {
            sc_world::explosions::length(point - target) > sc_world::explosions::length(p - target)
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
    client: Res<sc_client::client::Client>,
    locale: Res<sc_i18n::i18n::I18n>,
    world: Res<Terrain>,
    time: Res<Time>,
    mut state: ResMut<DeathCamera>,
    mut camera: Single<&mut Transform, With<Player>>,
    avatars: Query<(&sc_client::client::PlayerAvatar, &Transform), Without<Player>>,
    mut visibility: Single<&mut Visibility, With<Message>>,
    mut title: Single<&mut Text, With<Title>>,
    mut details: Single<&mut Text, (With<Details>, Without<Title>)>,
) {
    if game.health > 0. || !game.started {
        state.best = None;
        visibility.set_if_neq(Visibility::Hidden);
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
            pose.translation + pose.up() * (0.5 * sc_world::locomotion::HEIGHT)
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
    visibility.set_if_neq(if game.world_hud_visible() && life.respawn_ready {
        Visibility::Visible
    } else {
        Visibility::Hidden
    });
    sc_i18n::native_fonts::set_text(&mut title, &locale.text("ui-death-title"));
    sc_i18n::native_fonts::set_text(&mut details, &death_details(&game, life, &locale));
}

pub fn death_details(
    game: &Session,
    life: &sc_world::health::View,
    locale: &sc_i18n::i18n::I18n,
) -> String {
    let action = locale.text(match game.rules.respawn_action() {
        sc_world::world_rules::DeathAction::Menu => "ui-death-cruel",
        sc_world::world_rules::DeathAction::RestartAdventure => "ui-death-restart",
        sc_world::world_rules::DeathAction::Respawn => "ui-death-respawn",
    });
    let mut args = fluent_bundle::FluentArgs::new();
    args.set("cause", sc_i18n::i18n::death_cause(locale, &life.cause));
    args.set("action", action);
    locale.format("ui-death-message", Some(&args))
}
