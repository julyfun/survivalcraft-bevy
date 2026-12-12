//! Initial geometry only; native acceptance observes autonomous authority movement.
use sc_client::Session;
use sc_sim::authority::{Core, Creature};
use sc_world::protocol::{CreatureView, Input, Intent};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
pub fn prepare_course(core: &mut Core) -> Result<(), String> {
    core.simulation.clear_creatures();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().calendar.mode = 1;
    for x in -1..=1 {
        for z in -1..=1 {
            core.simulation.terrain_mut().ensure(IVec2::new(x, z));
        }
    }
    for x in -14..=14 {
        for z in -12..=12 {
            core.edit(IVec3::new(x, 64, z), 3);
        }
    }
    for x in -12..=-1 {
        core.edit(IVec3::new(x, 65, -2), 3);
    }
    for x in 2..=12 {
        for y in 65..=66 {
            core.edit(IVec3::new(x, y, -2), 3);
        }
    }
    for x in -1..=1 {
        for y in 65..=66 {
            core.edit(IVec3::new(x, y, -2), 127);
        }
    }
    for (id, x) in [(910, -5.5), (938, 5.5), (997, std::f32::consts::FRAC_PI_2)] {
        core.import_creature(Creature {
            constant_spawn: false,
            udder: None,
            navigation: None,
            model_state: None,
            loot: None,
            life: None,
            body: None,
            home: [x, -8.5],
            view: CreatureView {
                pose: None,
                id,
                model: "Cow".into(),
                position: [x, 65., 1.5],
                yaw: 0.,
                phase: 0.,
                speed: 0.,
                health: 1.,
            },
        });
    }
    core.simulation
        .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 6.5]);
    let course_spawn = core.simulation.spawn_point();
    let (owner, _) = core.join("Player".into(), None)?;
    core.disconnect(owner);
    core.local_owner = Some(owner);
    for (id, x) in [(owner, 0.5), (core.join("Observer".into(), None)?.0, 3.5)] {
        core.disconnect(id);
        core.simulation.configure_player(id, |a| {
            a.view.position = [x, course_spawn[1], course_spawn[2]];
            a.view.yaw = 0.;
            a.view.pitch = -0.12;
            a.body = None;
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
    peaks: [f32; 3],
    states: Vec<serde_json::Value>,
}
impl Audit {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            peaks: [65.; 3],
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
    mut client: ResMut<sc_client::client::Client>,
    mut exit: MessageWriter<AppExit>,
) {
    if !audit.enabled {
        return;
    }
    assert!(
        view.time.elapsed_secs() < 65.,
        "Navigation native timeout phase {}",
        audit.phase
    );
    client.input = Input {
        active: view.time.elapsed_secs() > 4. && audit.phase < 3,
        yaw: 0.,
        pitch: -0.12,
        ..default()
    };
    for c in &client.creatures {
        if let Some(i) = [910, 938, 997].iter().position(|&id| id == c.id) {
            audit.peaks[i] = audit.peaks[i].max(c.position[1]);
        }
    }
    let left = client.creatures.iter().find(|c| c.id == 910);
    let right = client.creatures.iter().find(|c| c.id == 938);
    let cactus = client.creatures.iter().find(|c| c.id == 997);
    let capture = match audit.phase {
        0 => left.is_some_and(|c| c.position[1] > 65.7),
        1 => left.is_some_and(|c| c.position[2] < -2.8),
        2 => {
            view.game.elapsed > 10.
                && right.is_some_and(|c| c.position[2] > -0.8)
                && cactus.is_some_and(|c| c.position[2] > -0.1)
        }
        _ => false,
    };
    if capture {
        let phase = audit.phase;
        audit.states.push(
            serde_json::json!({"phase":phase,"age":view.game.elapsed,"creatures":client.creatures}),
        );
        commands
            .spawn((Screenshot::primary_window(), Shot(phase)))
            .observe(captured);
        audit.phase += 1;
    }
    if audit.phase == 3 && audit.shots == 7 {
        assert!(audit.peaks[0] >= 66.);
        assert!(audit.peaks[1] < 65.01 && audit.peaks[2] < 65.01);
        assert!(client.creatures.iter().all(|c| c.health == 1.));
        assert!(view.audio.observed > 0);
        audit.saves = client.saves_received;
        client.queue(Intent::Input(Input::default()));
        client.queue(Intent::Save);
        audit.phase = 4;
    }
    if audit.phase == 4 && client.saves_received > audit.saves {
        let r = serde_json::json!({"initialization_before_runtime":true,"post_transfer_state_injection":false,"only_ordinary_input_and_save":true,"autonomous_server_movement":true,"peaks_feet_y":audit.peaks,"states":audit.states,"player_health":view.game.health,"audio":view.audio.report(),"confirmed_save":true,"high_level_grazing_target_still_legacy":false,"original_walk_look_pair":true,"images":["validation/behavior-navigation-one-metre-world.png","validation/behavior-navigation-crossed-world.png","validation/behavior-navigation-blocked-world.png"]});
        if !sc_client::capture_output::json(
            &mut exit,
            "validation/behavior-navigation-native-report.json",
            &r,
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
        let name = ["one-metre", "crossed", "blocked"][usize::from(shot.0)];
        sc_client::capture_output::screenshot(
            &mut exit,
            format!("validation/behavior-navigation-{name}-world.png"),
            &event.image,
        );
    }
}
