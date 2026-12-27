//! Synthetic initial scene is complete before Runtime; replay uses Input/Save only.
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
struct Shot(bool);
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    game: Res<'w, Session>,
    time: Res<'w, Time<Real>>,
    particles: Res<'w, sc_render::kill_view::Presentation>,
    models: Res<'w, sc_render::wildlife::Diagnostics>,
}
pub fn audit(
    mut commands: Commands,
    mut audit: ResMut<Audit>,
    view: View,
    mut client: ResMut<sc_client::client::Client>,
    mut exit: MessageWriter<AppExit>,
) {
    if !audit.enabled {
        return;
    }
    assert!(
        view.time.elapsed_secs() < 60.,
        "Native death effects timeout phase {}",
        audit.phase
    );
    client.input = Input {
        active: view.time.elapsed_secs() > 4. && audit.phase < 3,
        yaw: std::f32::consts::PI,
        pitch: -0.04,
        ..default()
    };
    match audit.phase {
        0 if view.particles.emissions >= 1 && view.particles.active > 0 => {
            commands
                .spawn((Screenshot::primary_window(), Shot(false)))
                .observe(captured);
            audit.phase = 1;
        }
        1 if client
            .pickables
            .iter()
            .filter(|p| p.value == 88 && !p.removed)
            .map(|p| p.count)
            .sum::<u32>()
            >= 2
            && client
                .pickables
                .iter()
                .filter(|p| p.value == 89 && !p.removed)
                .map(|p| p.count)
                .sum::<u32>()
                >= 2 =>
        {
            assert_eq!(view.particles.emissions, 3);
            assert_eq!(view.models.laid_bodies, 3);
            assert_eq!(view.models.dead_bones, 18);
            assert!(view.particles.drawn_frames > 20);
            commands
                .spawn((Screenshot::primary_window(), Shot(true)))
                .observe(captured);
            audit.phase = 2;
        }
        2 if audit.shots == 3 => {
            audit.saves = client.saves_received;
            client.queue(Intent::Input(Input::default()));
            client.queue(Intent::Save);
            audit.phase = 3;
        }
        3 if client.saves_received > audit.saves => {
            let r = serde_json::json!({"route":"declared initial airborne cows (second starts burning15s; third6s expires before loot) before Runtime; ordinary active/pause Input and acknowledged Save afterward","initialization_before_runtime":true,"post_transfer_state_injection":false,"server_age":view.game.elapsed,"player_health":view.game.health,"creatures":client.creatures,"pickables":client.pickables,"particle_emissions":view.particles.emissions,"actual_laid_bodies":view.models.laid_bodies,"actual_dead_bones":view.models.dead_bones,"actual_visible_component_frames":view.particles.drawn_frames,"raw_meat":88,"cooked_meat":89,"images":["validation/death-particles-world.png","validation/death-loot-world.png"]});
            if !sc_client::capture_output::json(&mut exit, "validation/death-native-report.json", &r) {
                return;
            }
            audit.enabled = false;
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut audit: ResMut<Audit>,
    mut exit: MessageWriter<AppExit>,
) {
    if let Ok(shot) = shots.get(event.entity) {
        let path = if shot.0 {
            audit.shots |= 2;
            "validation/death-loot-world.png"
        } else {
            audit.shots |= 1;
            "validation/death-particles-world.png"
        };
        sc_client::capture_output::screenshot(&mut exit, path, &event.image);
    }
}
