//! Isolated course is assembled before Runtime owns Core; audit only submits inputs.
use sc_client::Session;
use sc_sim::authority::Core;
use sc_world::protocol::{Input, Intent};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
pub fn prepare_course(core: &mut Core) -> Result<(), String> {
    crate::level_ui::prepare_course(core)?;
    for x in -5..=0 {
        for z in -3..=3 {
            core.edit(IVec3::new(x, 90, z), 3);
        }
    }
    core.simulation
        .set_spawn_point([-1.5, 91. + sc_world::locomotion::EYE, 0.5]);
    let course_spawn = core.simulation.spawn_point();
    let (owner, _) = core.join("Player".into(), None)?;
    core.disconnect(owner);
    core.local_owner = Some(owner);
    core.simulation.configure_player(owner, |a| {
        a.view.position = course_spawn;
        a.body = None;
        a.view.level = 10.;
        a.view.inventory.add_slot(0, 9, 7);
        a.view.inventory.add_slot(10, 3, 4);
    })?;
    let (observer, _) = core.join("Observer".into(), None)?;
    core.disconnect(observer);
    core.simulation.configure_player(observer, |observer| {
        observer.view.position = [-3.5, 91. + sc_world::locomotion::EYE, 0.5];
        observer.body = None;
    })?;
    core.save()
}
#[derive(Resource, Default)]
pub struct Audit {
    enabled: bool,
    phase: u8,
    dead_at: f64,
    shot: bool,
    saves: u64,
    death: Option<serde_json::Value>,
    corpse: Option<serde_json::Value>,
}
impl Audit {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..default()
        }
    }
}
#[derive(Component)]
struct Shot;
#[derive(bevy::ecs::system::SystemParam)]
pub struct Corpse<'w, 's> {
    roots: Query<
        'w,
        's,
        (
            &'static sc_client::client::PlayerAvatar,
            &'static Transform,
            Option<&'static Children>,
        ),
    >,
    meshes: Query<'w, 's, &'static ViewVisibility, With<Mesh3d>>,
}

pub fn audit(
    mut commands: Commands,
    mut audit: ResMut<Audit>,
    game: Res<Session>,
    time: Res<Time<Real>>,
    mut client: ResMut<sc_client::client::Client>,
    corpse: Corpse,
    mut exit: MessageWriter<AppExit>,
) {
    if !audit.enabled {
        return;
    }
    assert!(
        time.elapsed_secs() < 45.,
        "Native health course timeout phase {}",
        audit.phase
    );
    let mut input = Input {
        active: true,
        yaw: 0.,
        ..default()
    };
    if audit.phase == 0 && !sc_client::capture_output::scene_ready(&game) {
        return;
    }
    if time.elapsed_secs() > 4. {
        match audit.phase {
            0 => {
                input.axes = [1., 0., 0.];
                if game.health == 0. {
                    audit.dead_at = time.elapsed_secs_f64();
                    audit.phase = 1;
                    audit.death = Some(
                        serde_json::json!({"life":game.life,"inventory":game.inventory,"clothes":game.clothes,"pickables":client.pickables}),
                    );
                }
            }
            1 if time.elapsed_secs_f64() - audit.dead_at > 2. => {
                let Some(life) = sc_client::capture_output::require_option(
                    &mut exit,
                    "Health capture did not receive a death snapshot",
                    game.life.as_ref(),
                ) else {
                    return;
                };
                assert!(life.respawn_ready);
                assert_eq!(life.cause, "Impact with the ground");
                let Some((_, transform, Some(children))) = corpse
                    .roots
                    .iter()
                    .find(|(avatar, _, _)| avatar.0 == client.id)
                else {
                    return;
                };
                let visible = children
                    .iter()
                    .filter(|id| corpse.meshes.get(*id).is_ok_and(|v| v.get()))
                    .count();
                assert!(transform.up().y.abs() < 0.05);
                if visible == 0 {
                    return;
                }
                audit.corpse = Some(serde_json::json!({
                    "position": transform.translation,
                    "up": transform.up().as_vec3(),
                    "visible_meshes": visible,
                }));
                commands
                    .spawn((Screenshot::primary_window(), Shot))
                    .observe(captured);
                audit.phase = 2;
            }
            2 if audit.shot => {
                client.queue(Intent::Respawn);
                audit.phase = 3;
            }
            3 if game.health == 1. => {
                assert!(game.inventory.slots.iter().all(|s| s.count == 0));
                assert!(game.clothes.layers.iter().all(Vec::is_empty));
                audit.saves = client.saves_received;
                client.queue(Intent::Save);
                audit.phase = 4;
            }
            4 => {
                input.active = false;
                if client.saves_received > audit.saves {
                    let report = serde_json::json!({"route":"normal Input walk off a 26m course, server collision/health, read-only death view, normal Respawn and Save intents","death":audit.death,"corpse":audit.corpse,"respawn":{"health":game.health,"food":game.food,"air":game.air,"clothes":game.clothes,"inventory":game.inventory},"image":"validation/health-death-world.png"});
                    if !sc_client::capture_output::json(
                        &mut exit,
                        "validation/health-native-report.json",
                        &report,
                    ) {
                        return;
                    }
                    audit.enabled = false;
                    exit.write(AppExit::Success);
                }
            }
            _ => {}
        }
    }
    client.input = input;
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut audit: ResMut<Audit>,
    mut exit: MessageWriter<AppExit>,
) {
    if shots.get(event.entity).is_ok() {
        if !sc_client::capture_output::screenshot(
            &mut exit,
            "validation/health-death-world.png",
            &event.image,
        ) {
            return;
        }
        audit.shot = true;
    }
}
