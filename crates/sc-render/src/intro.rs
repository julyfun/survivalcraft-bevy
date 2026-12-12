use sc_client::{
    InitialView,
    Player,
    Session,
};
use sc_core::noise::Geography;
use sc_world::terrain::{SEA, Terrain};
use bevy::prelude::*;

#[derive(Component)]
pub struct Ship {
    heading: f32,
}
#[derive(Component)]
pub struct ShorePlayer;
#[derive(Component)]
pub struct Message;
pub use sc_client::IntroCameraMove as CameraMove;

pub fn setup(
    mut commands: Commands,
    view: Res<InitialView>,
    world: Res<Terrain>,
    mut game: ResMut<Session>,
    assets: Res<AssetServer>,
) {
    if !game.started
        || !game.allow_intro
        || game.elapsed > 0.
        || world.flat
        || world.source.is_some()
    {
        return;
    }
    let shore = view.0.xz();
    let mut best = f32::INFINITY;
    let mut direction = Vec2::X;
    for i in 0..36 {
        let angle = i as f32 / 36. * std::f32::consts::TAU + 0.01;
        let v = Vec2::new(-angle.sin(), angle.cos());
        let p = shore + v * 50.;
        let d = Geography::shore(p.x, p.y);
        if d < best {
            best = d;
            direction = v;
        }
    }
    let center = (shore + 25. * direction).floor().as_ivec2();
    let mut score = f32::NEG_INFINITY;
    let mut ship = Vec3::ZERO;
    for z in center.y - 15..center.y + 15 {
        for x in center.x - 15..center.x + 15 {
            let p = Vec2::new(x as f32, z as f32);
            let coast = Geography::shore(p.x, p.y);
            let depth = (SEA - world.height(x, z)).clamp(0, 6);
            let s = -(shore.distance(p) - 20.).abs() - 0.25 * coast + 2. * depth as f32
                - if coast > -8. { 100. } else { 0. }
                - if depth < 2 { 100. } else { 0. };
            if s > score {
                score = s;
                ship = Vec3::new(p.x, SEA as f32 + 0.5, p.y);
            }
        }
    }
    let dir = Vec3::new(direction.x, 0., direction.y);
    let heading = (-direction.x).atan2(-direction.y);
    commands.spawn((
        WorldAssetRoot(assets.load("imported/Models/IntroShip.glb#Scene0")),
        Transform::from_translation(ship).with_rotation(Quat::from_rotation_y(heading)),
        Ship { heading },
    ));
    commands.spawn((
        ShorePlayer,
        WorldAssetRoot(assets.load(sc_core::player_profile::model_asset(game.player_female))),
        Transform::from_translation(view.0 - sc_world::locomotion::EYE * Vec3::Y)
            .with_rotation(Quat::from_rotation_y(heading)),
    ));
    commands.spawn((
        Message,
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(26.),
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.),
            top: Val::Percent(27.),
            ..default()
        },
        TextLayout::justify(Justify::Center),
        sc_client::bridge::TextOutline,
    ));
    game.intro = Some(CameraMove {
        home: view.0,
        look_at: view.0 + 2.5 * dir,
        start: ship + 12. * dir + Vec3::new(-5. * dir.z, 8., 5. * dir.x),
        started: false,
    });
}
#[allow(clippy::too_many_arguments)] // Bevy system parameters.
pub fn update(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut game: ResMut<Session>,
    mut player: Single<(&mut Transform, &mut Player)>,
    mut ships: Query<(Entity, &mut Transform, &Ship), Without<Player>>,
    avatar: Query<Entity, With<ShorePlayer>>,
    mut message: Query<&mut Text, With<Message>>,
) {
    let t = game.elapsed as f32;
    for mut label in &mut message {
        let text = if !game.world_hud_visible() {
            ""
        } else if (2.0..7.).contains(&t) {
            "Cast away, boys."
        } else if (7.0..12.).contains(&t) {
            "Hey you, on the shore!"
        } else if (12.0..17.).contains(&t) {
            "We're leaving you here for good!"
        } else {
            ""
        };
        sc_i18n::native_fonts::set_text(&mut label, text);
    }
    if !game.playing {
        return;
    }
    let dt = time.delta_secs().min(0.08);
    let (camera, body) = &mut *player;
    if let Some(intro) = game.intro.as_mut() {
        if !intro.started {
            camera.translation = intro.start;
            intro.started = true;
        }
        let delta = intro.home - camera.translation;
        let speed = 8. * ((t - 6.) / 3.).clamp(0., 1.);
        camera.translation += delta.normalize_or_zero() * (dt * speed).min(delta.length());
        camera.look_at(intro.look_at, Vec3::Y);
        if camera.translation.distance(intro.home) < 0.3 || keys.just_pressed(KeyCode::Space) {
            camera.translation = intro.home;
            let dir = (intro.look_at - intro.home).normalize();
            body.yaw = (-dir.x).atan2(-dir.z);
            body.pitch = -0.06;
            game.intro = None;
            for entity in &avatar {
                commands.entity(entity).despawn();
            }
        }
    }
    for (entity, mut transform, ship) in &mut ships {
        transform.rotation = Quat::from_euler(
            EulerRot::YXZ,
            ship.heading,
            0.05 * (0.77 * t + 1.).sin(),
            0.12 * (1.12 * t + 2.).sin(),
        );
        let direction = *transform.forward() * Vec3::new(1., 0., 1.);
        transform.translation += direction * (dt * 3.5 * (0.07 * (t - 6.)).clamp(0., 1.));
        if t > 10. && transform.translation.distance(camera.translation) > 80. {
            commands.entity(entity).despawn();
        }
    }
}
