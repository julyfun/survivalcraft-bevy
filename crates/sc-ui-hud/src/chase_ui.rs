//! Declared initial course; after Runtime transfer only ordinary client intents.
use sc_client::Session;
use sc_sim::authority::Core;
use sc_world::protocol::{Input, Intent};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
pub fn prepare_course(core: &mut Core) -> Result<(), String> {
    crate::fear_ui::prepare_course(core)?;
    core.simulation
        .configure_creature(900, |animal| animal.view.model = "Bull_Brown".into())?;
    // A passive animal in another pen exercises independent normal behavior.
    core.simulation
        .configure_creature(901, |animal| animal.view.model = "Horse_Bay".into())?;
    core.simulation.configure_player(1, |a| {
        a.view.inventory.slots[0] = sc_world::inventory::Slot {
            value: 21,
            count: 3,
        };
    })?;
    core.save()
}
#[derive(Resource, Default)]
pub struct Audit {
    enabled: bool,
    phase: u8,
    shots: u8,
    saves: u64,
    respawn_requested: bool,
    states: Vec<serde_json::Value>,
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
struct Shot(u8);
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    time: Res<'w, Time<Real>>,
    game: Res<'w, Session>,
    audio: Res<'w, sc_render::material_audio_view::Presentation>,
}
pub fn audit(
    mut commands: Commands,
    mut audit: ResMut<Audit>,
    view: View,
    camera: Single<&Transform, With<sc_client::Player>>,
    mut client: ResMut<sc_client::client::Client>,
    mut exit: MessageWriter<AppExit>,
) {
    if !audit.enabled {
        return;
    }
    assert!(
        view.time.elapsed_secs() < 100.,
        "Chase capture timeout phase {}",
        audit.phase
    );
    let target = client.creatures.iter().find(|c| c.id == 900).cloned();
    let player = camera.translation;
    let delta = target.as_ref().map_or(Vec3::NEG_Z, |c| {
        Vec3::from_array(c.position) + Vec3::Y * 0.8 - player
    });
    let yaw = (-delta.x).atan2(-delta.z);
    let pitch = (delta.y / delta.length()).asin();
    let distance = Vec2::new(delta.x, delta.z).length();
    client.input = Input {
        active: view.time.elapsed_secs() > 4. && audit.phase < 3,
        axes: if distance > 1.15 && audit.phase < 2 {
            [0., 0., -0.35]
        } else {
            [0.; 3]
        },
        yaw,
        pitch,
        ..default()
    };
    let capture = match audit.phase {
        0 => view.game.health < 1. && view.game.health > 0.,
        1 => view.game.health <= 0. && view.game.life.as_ref().is_some_and(|l| l.respawn_ready),
        2 => view.game.health > 0.,
        _ => false,
    };
    if capture {
        let phase = audit.phase;
        audit.states.push(serde_json::json!({"phase":phase,"age":view.game.elapsed,"health":view.game.health,"player":player.to_array(),"creatures":client.creatures}));
        commands
            .spawn((Screenshot::primary_window(), Shot(phase)))
            .observe(captured);
        audit.phase += 1;
    }
    if audit.phase == 2
        && audit.shots & 2 != 0
        && view.game.life.as_ref().is_some_and(|l| l.respawn_ready)
        && !audit.respawn_requested
    {
        client.queue(Intent::Respawn);
        audit.respawn_requested = true;
    }
    if audit.phase == 3 && audit.shots == 7 {
        audit.saves = client.saves_received;
        client.queue(Intent::Input(Input::default()));
        client.queue(Intent::Save);
        audit.phase = 4;
    }
    if audit.phase == 4 && client.saves_received > audit.saves {
        assert!(view.audio.observed > 0);
        let report = serde_json::json!({"initialization_before_runtime":true,"post_transfer_state_injection":false,"ordinary_input_respawn_and_save":true,"states":audit.states,"audio":view.audio.report(),"confirmed_save":true,"images":["validation/chase-injured-world.png","validation/chase-dead-world.png","validation/chase-respawned-world.png"]});
        if !sc_client::capture_output::json(&mut exit, "validation/chase-native-report.json", &report) {
            return;
        }
        audit.enabled = false;
        exit.write(AppExit::Success);
    }
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut audit: ResMut<Audit>,
    mut exit: MessageWriter<AppExit>,
) {
    if let Ok(shot) = shots.get(event.entity) {
        audit.shots |= 1 << shot.0;
        sc_client::capture_output::screenshot(
            &mut exit,
            format!(
                "validation/chase-{}-world.png",
                ["injured", "dead", "respawned"][usize::from(shot.0)]
            ),
            &event.image,
        );
    }
}
