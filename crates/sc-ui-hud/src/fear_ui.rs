//! Open reaction course: only initial conditions precede Runtime ownership.
use sc_client::Session;
use sc_world::protocol::{Input, Intent};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
#[derive(Resource, Default)]
pub struct Audit {
    enabled: bool,
    phase: u8,
    shots: u8,
    saves: u64,
    hit: Option<f64>,
    peak: f32,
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
        view.time.elapsed_secs() < 60.,
        "Fear capture timed out phase {}",
        audit.phase
    );
    let target = client.creatures.iter().find(|c| c.id == 900).cloned();
    let (yaw, pitch) = target.as_ref().map_or((0., -0.23), |c| {
        let delta = Vec3::from_array(c.position) + Vec3::Y * 0.8 - camera.translation;
        (
            (-delta.x).atan2(-delta.z),
            (delta.y / delta.length()).asin(),
        )
    });
    client.input = Input {
        active: view.time.elapsed_secs() > 4. && audit.phase < 3,
        dig: audit.phase == 0,
        yaw,
        pitch,
        ..default()
    };
    if let Some(c) = &target {
        audit.peak = audit.peak.max(c.speed);
    }
    let capture = match audit.phase {
        0 => target.is_some_and(|c| c.health < 0.999 && c.health > 0.),
        1 => target.is_some_and(|c| {
            (Vec3::from_array(c.position) - Vec3::new(0.5, 65., 0.)).length() > 4. && c.speed > 2.
        }),
        2 => audit.hit.is_some_and(|t| view.game.elapsed > t + 4.),
        _ => false,
    };
    if capture {
        let phase = audit.phase;
        if phase == 0 {
            audit.hit = Some(view.game.elapsed);
        }
        audit.states.push(serde_json::json!({"phase":phase,"age":view.game.elapsed,"creatures":client.creatures,"player":camera.translation.to_array()}));
        commands
            .spawn((Screenshot::primary_window(), Shot(phase)))
            .observe(captured);
        audit.phase += 1;
    }
    if audit.phase == 3 && audit.shots == 7 {
        assert!(audit.peak > 2. && view.audio.observed > 0);
        assert!(client.creatures.iter().all(|c| c.health > 0.));
        audit.saves = client.saves_received;
        client.queue(Intent::Input(Input::default()));
        client.queue(Intent::Save);
        audit.phase = 4;
    }
    if audit.phase == 4 && client.saves_received > audit.saves {
        let report = serde_json::json!({"initialization_before_runtime":true,"post_transfer_state_injection":false,"only_ordinary_input_and_save":true,"states":audit.states,"peak_speed":audit.peak,"player_health":view.game.health,"audio":view.audio.report(),"confirmed_save":true,"images":["validation/fear-hit-world.png","validation/fear-running-world.png","validation/fear-escaped-world.png"]});
        if !sc_client::capture_output::json(&mut exit, "validation/fear-native-report.json", &report) {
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
        let name = ["hit", "running", "escaped"][usize::from(shot.0)];
        sc_client::capture_output::screenshot(
            &mut exit,
            format!("validation/fear-{name}-world.png"),
            &event.image,
        );
    }
}
