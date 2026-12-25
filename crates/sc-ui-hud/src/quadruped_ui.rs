//! Declared initial animal course; after Runtime only ordinary Input and Save.
use sc_client::Session;
use sc_sim::authority::{Core, Creature};
use sc_world::protocol::{CreatureView, Input, Intent};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
pub fn prepare_course(core: &mut Core) -> Result<(), String> {
    crate::death_ui::prepare_course(core)?;
    for x in -14..=14 {
        for z in -14..=14 {
            core.edit(IVec3::new(x, 70, z), 3);
        }
    }
    let ids: Vec<_> = core.creatures().map(|animal| animal.view.id).collect();
    for id in ids {
        core.simulation
            .configure_creature(id, |animal| animal.view.position[1] = 101.)?;
    }
    for (id, model, x) in [(904, "Cow_Brown", -5.5), (905, "Horse_Bay", 6.5)] {
        core.import_creature(Creature {
            constant_spawn: false,
            udder: None,
            navigation: None,
            model_state: None,
            loot: None,
            life: None,
            // Declared momentum exercises real canter->trot->walk transitions;
            // the existing grazing controller and Body handle all deceleration.
            body: Some(sc_world::locomotion::Body {
                profile: core.simulation.catalog().creatures.bodies[model],
                position: [x, 71., 2.5],
                velocity: [0., 0., -8.],
                ..default()
            }),
            home: [x, 2.5],
            view: CreatureView {
                pose: None,
                id,
                model: model.into(),
                position: [x, 71., 2.5],
                yaw: 0.,
                phase: 0.,
                speed: 0.,
                health: 1.,
            },
        });
    }
    let seed = core.simulation.seed();
    let ids: Vec<_> = core.creatures().map(|animal| animal.view.id).collect();
    for id in ids {
        core.simulation.configure_creature(id, |animal| {
            let state = sc_world::quadruped::State::new(seed ^ id as u32 ^ 0x51475044, 0.);
            animal.view.pose = Some(state.view.clone());
            animal.model_state = Some(state);
        })?;
    }
    core.simulation
        .set_spawn_point([0.5, 71. + sc_world::locomotion::EYE, -8.5]);
    let course_spawn = core.simulation.spawn_point();
    let player_ids: Vec<_> = core.simulation.player_ids().collect();
    for id in player_ids {
        core.simulation.configure_player(id, |actor| {
            actor.view.position = [
                if id == 1 { 0.5 } else { 2.5 },
                course_spawn[1],
                course_spawn[2],
            ];
            actor.view.yaw = std::f32::consts::PI;
            actor.view.pitch = -0.08;
            actor.body = None;
        })?;
    }
    core.save()
}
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
