//! Device-independent replicated aim data adapted to desktop presentation.
use bevy::prelude::*;
use fluent_bundle::FluentArgs;
use sc_client::{Player, Session, client::Client};
use sc_i18n::i18n::I18n;
use sc_world::weapon_aim::Notice;
#[derive(Component)]
pub struct Sights;
pub fn notice(reason: Notice, locale: &I18n) -> String {
    let key = match reason {
        Notice::LoadArrow => "ui-shot-load-arrow",
        Notice::DrawCrossbow => "ui-shot-draw-crossbow",
        Notice::LoadBolt => "ui-shot-load-bolt",
        Notice::LoadPowder => "ui-shot-load-powder",
        Notice::BlindShot => "ui-shot-blind",
        Notice::PvpDisabled => "ui-shot-pvp-disabled",
        Notice::RequiresLevel { item, level } => {
            let mut args = FluentArgs::new();
            args.set("level", level);
            args.set("item", locale.item_name(item, ""));
            return locale.format("ui-shot-requires-level", Some(&args));
        }
    };
    locale.text(key)
}
pub fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    commands.spawn((
        sc_client::bridge::WorldScoped,
        Sights,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Px(1.),
            height: Val::Px(1.),
            ..default()
        },
        ImageNode::new(assets.load("imported/Textures/Gui/Sights.png")),
        Visibility::Hidden,
        ZIndex(3),
    ));
}
type CrosshairFilter = (With<sc_client::bridge::Crosshair>, Without<Sights>);

pub fn update(
    client: Res<Client>,
    game: Res<Session>,
    options: Res<sc_client::options::Options>,
    scale: Res<UiScale>,
    camera: Single<(&Camera, &Transform, &Player)>,
    mut sights: Single<(&mut Node, &mut Visibility), With<Sights>>,
    mut crosshair: Query<(&mut Visibility, &mut UiTransform), CrosshairFilter>,
) {
    let scoped = client.active_scope(&game).is_some();
    let active = if scoped {
        None
    } else {
        client
            .aim
            .as_ref()
            .filter(|a| game.playing && game.health > 0. && a.slot as usize == game.selected)
    };
    let global = GlobalTransform::from(*camera.1);
    let eye = camera.2.bob.external_eye();
    for (mut c, mut transform) in &mut crosshair {
        let offset = eye
            .and_then(|eye| {
                let point = eye.translation + eye.forward() * camera.2.bob.aim_distance;
                let pixel = camera.0.world_to_viewport(&global, point).ok()?;
                Some((pixel - camera.0.logical_viewport_size()? * 0.5) / scale.0)
            })
            .unwrap_or_default();
        // A write invalidates layout and stacking for the entire UI.
        let translation = Val2::px(offset.x, offset.y);
        if transform.translation != translation {
            transform.translation = translation;
        }
        *c = if options.controls == sc_client::options::Controls::Mouse
            && !scoped
            && active.is_none()
            && game.world_hud_visible()
        {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    let Some(aim) = active else {
        *sights.1 = Visibility::Hidden;
        return;
    };
    let direction = Vec3::from_array(aim.direction);
    let origin = eye.unwrap_or(*camera.1).translation;
    let Some(center) = camera
        .0
        .world_to_viewport(&global, origin + direction * 50.)
        .ok()
    else {
        *sights.1 = Visibility::Hidden;
        return;
    };
    let right = sc_world::navigation::normalize(direction.cross(Vec3::Y));
    let edge = camera
        .0
        .world_to_viewport(&global, origin + direction * 50. + right * 8.)
        .unwrap_or(center);
    // Camera projection returns logical window pixels; absolute UI nodes use
    // virtual root units. UiScale already incorporates the window DPI.
    let size = 2. * center.distance(edge) / scale.0;
    let center = center / scale.0;
    sights.0.width = Val::Px(size);
    sights.0.height = Val::Px(size);
    sights.0.left = Val::Px(center.x - size / 2.);
    sights.0.top = Val::Px(center.y - size / 2.);
    *sights.1 = Visibility::Visible;
}

#[test]
fn crosshair_recenters_once_when_returning_to_first_person() {
    let mut app = App::new();
    app.insert_resource(Client::dormant())
        .insert_resource(Session::from_welcome(&sc_client::client::Welcome::menu()))
        .init_resource::<sc_client::options::Options>()
        .init_resource::<UiScale>()
        .add_systems(Update, update);
    app.world_mut()
        .spawn((Player::default(), Camera::default()));
    app.world_mut().spawn((Sights, Node::default()));
    let id = app
        .world_mut()
        .spawn((
            sc_client::bridge::Crosshair,
            Node::default(),
            UiTransform::from_translation(Val2::px(32., -8.)),
        ))
        .id();
    let last_change = |app: &App| {
        let transform = app.world().entity(id).get_ref::<UiTransform>().unwrap();
        assert_eq!(transform.translation, Val2::px(0., 0.));
        transform.last_changed()
    };
    app.update();
    let centered = last_change(&app);
    app.update();
    assert_eq!(last_change(&app), centered);
}
