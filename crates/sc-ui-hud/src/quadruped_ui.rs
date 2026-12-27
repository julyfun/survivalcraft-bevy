//! Declared initial animal course; after Runtime only ordinary Input and Save.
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
    states: Vec<serde_json::Value>,
    injury: usize,
    fade: usize,
    living: usize,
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
    models: Res<'w, sc_render::wildlife::Diagnostics>,
    audio: Res<'w, sc_render::material_audio_view::Presentation>,
    particles: Res<'w, sc_render::kill_view::Presentation>,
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
        view.time.elapsed_secs() < 65.,
        "Quadruped native timeout phase {}",
        audit.phase
    );
    client.input = Input {
        active: view.time.elapsed_secs() > 4. && audit.phase < 4,
        yaw: std::f32::consts::PI,
        pitch: -0.08,
        ..default()
    };
    audit.injury = audit.injury.max(view.models.injured_materials);
    audit.fade = audit.fade.max(view.models.fading_materials);
    audit.living = audit.living.max(view.models.living_bones);
    let dead: Vec<_> = client.creatures.iter().filter(|c| c.health == 0.).collect();
    let shoot = match audit.phase {
        0 => {
            view.game.elapsed > 1.5
                && client.creatures.iter().filter(|c| c.id >= 904).all(|c| {
                    c.pose
                        .as_ref()
                        .is_some_and(|p| p.legs.iter().any(|a| a.abs() > 0.03))
                })
        }
        1 => view.models.injured_materials > 0 && !dead.is_empty(),
        2 => {
            dead.len() == 3
                && dead.iter().all(|c| {
                    c.pose
                        .as_ref()
                        .is_some_and(|p| p.opacity > 0.25 && p.opacity < 0.6)
                })
                && view.models.fading_materials >= 3
        }
        3 => {
            client.creatures.len() == 2
                && view.models.dead_bones == 0
                && view.models.material_instances == 2
        }
        _ => false,
    };
    if shoot {
        let phase = audit.phase;
        audit.states.push(serde_json::json!({"phase":phase,"age":view.game.elapsed,"creatures":client.creatures,"living_bones":view.models.living_bones,"dead_bones":view.models.dead_bones,"injured_materials":view.models.injured_materials,"fading_materials":view.models.fading_materials,"material_instances":view.models.material_instances}));
        commands
            .spawn((Screenshot::primary_window(), Shot(phase)))
            .observe(captured);
        audit.phase += 1;
    }
    if audit.phase == 4 && audit.shots == 15 {
        assert_eq!(view.particles.emissions, 3);
        assert!(view.audio.observed > 0);
        assert!(audit.injury >= 3);
        assert!(audit.fade >= 3);
        assert!(audit.living >= 12);
        assert!(client.creatures.iter().all(|c| {
            c.health == 1.
                && c.pose
                    .as_ref()
                    .is_some_and(|p| p.opacity == 1. && p.injury == 0.)
        }));
        audit.saves = client.saves_received;
        client.queue(Intent::Input(Input::default()));
        client.queue(Intent::Save);
        audit.phase = 5;
    }
    if audit.phase == 5 && client.saves_received > audit.saves {
        let report = serde_json::json!({"initialization_before_runtime":true,"post_transfer_state_injection":false,"only_ordinary_input_and_save":true,"states":audit.states,"maximum_injured_materials":audit.injury,"maximum_fading_materials":audit.fade,"maximum_living_bones":audit.living,"actual_audio_sinks":view.audio.observed,"audio":view.audio.report(),"particle_emissions":view.particles.emissions,"confirmed_save":true,"player_health":view.game.health,"images":["validation/quadruped-walk-world.png","validation/quadruped-injury-world.png","validation/quadruped-fade-world.png","validation/quadruped-removed-world.png"]});
        if !sc_client::capture_output::json(
            &mut exit,
            "validation/quadruped-native-report.json",
            &report,
        ) {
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
        let name = ["walk", "injury", "fade", "removed"][usize::from(shot.0)];
        sc_client::capture_output::screenshot(
            &mut exit,
            format!("validation/quadruped-{name}-world.png"),
            &event.image,
        );
    }
}
