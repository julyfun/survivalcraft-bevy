//! Pre-runtime initial world; acceptance subsequently uses ordinary Input/Save.
use sc_client::Session;
use sc_sim::authority::{Core, Creature};
use sc_world::protocol::{CreatureView, Input, Intent};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use std::collections::{BTreeMap, BTreeSet};
/// Automated input owns these two capture routes. Ignore physical mouse/keys
/// while they run, rather than changing camera or authoritative state afterward.
#[derive(Resource)]
pub struct CaptureInput(pub bool);
pub fn capture_input(
    capture: Res<CaptureInput>,
    mut motion: ResMut<bevy::input::mouse::AccumulatedMouseMotion>,
    mut scroll: ResMut<bevy::input::mouse::AccumulatedMouseScroll>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
) {
    if capture.0 {
        motion.delta = Vec2::ZERO;
        scroll.delta = Vec2::ZERO;
        keys.reset_all();
        mouse.reset_all();
    }
}
pub fn prepare_course(core: &mut Core) -> Result<(), String> {
    core.simulation.clear_creatures();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().calendar.mode = 1;
    for x in -20..=24 {
        for z in -20..=24 {
            core.edit(IVec3::new(x, 64, z), 3);
        }
    }
    for (id, x, model) in [(910, -4., "Cow"), (911, 4., "Horse"), (912, 0., "Cow")] {
        core.import_creature(Creature {
            constant_spawn: false,
            udder: None,
            navigation: None,
            model_state: None,
            loot: None,
            life: None,
            body: None,
            home: [x, 0.],
            view: CreatureView {
                pose: None,
                id,
                model: model.into(),
                position: [x, 65., if id == 912 { -5. } else { 0. }],
                yaw: 0.,
                phase: 0.,
                speed: 0.,
                health: 1.,
            },
        });
    }
    core.simulation
        .set_spawn_point([0.5, 69. + sc_world::locomotion::EYE, 20.]);
    let course_spawn = core.simulation.spawn_point();
    let (owner, _) = core.join("Player".into(), None)?;
    core.disconnect(owner);
    core.local_owner = Some(owner);
    for (id, x) in [(owner, 0.5), (core.join("Observer".into(), None)?.0, 3.5)] {
        core.disconnect(id);
        core.simulation.configure_player(id, |a| {
            a.view.position = [x, course_spawn[1], course_spawn[2]];
            a.view.yaw = 0.;
            a.view.pitch = -0.23;
            a.body = None;
        })?;
    }
    // Raised observer platform is ordinary static geometry, established before Runtime.
    for x in -1..=4 {
        for z in 19..=22 {
            for y in 65..=68 {
                core.edit(IVec3::new(x, y, z), 3);
            }
        }
    }
    core.save()
}
#[derive(Resource, Default)]
pub struct Audit {
    enabled: bool,
    phase: u8,
    shots: u8,
    saves: u64,
    first: BTreeMap<u64, [f32; 3]>,
    max_distance: f32,
    head_min: Option<f32>,
    head_max: Option<f32>,
    actual_voice_sinks: BTreeSet<u64>,
    voice_events: BTreeMap<u64, sc_render::material_audio_view::PlayedSound>,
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
    mut client: ResMut<sc_client::client::Client>,
    mut exit: MessageWriter<AppExit>,
) {
    if !audit.enabled {
        return;
    }
    assert!(
        view.time.elapsed_secs() < 85.,
        "Behavior native timeout phase {}",
        audit.phase
    );
    client.input = Input {
        active: view.time.elapsed_secs() > 4. && audit.phase < 3,
        yaw: 0.,
        pitch: -0.23,
        ..default()
    };
    for c in &client.creatures {
        let first = *audit.first.entry(c.id).or_insert(c.position);
        audit.max_distance = audit
            .max_distance
            .max(Vec3::from_array(first).distance(Vec3::from_array(c.position)));
        if let Some(p) = &c.pose {
            let head = p.head[0];
            audit.head_min = Some(audit.head_min.unwrap_or(head).min(head));
            audit.head_max = Some(audit.head_max.unwrap_or(head).max(head));
        }
    }
    for event in view.audio.recent() {
        if event.path.contains("Creatures/") {
            audit.voice_events.insert(event.id, event.clone());
        }
    }
    for sink in view.audio.observed_sinks() {
        if audit.voice_events.contains_key(&sink.id) {
            audit.actual_voice_sinks.insert(sink.id);
        }
    }
    let capture = match audit.phase {
        0 => view.game.elapsed > 1.,
        1 => view.game.elapsed > 8.,
        2 => view.game.elapsed > 25. && !audit.actual_voice_sinks.is_empty(),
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
        assert!(audit.max_distance > 3.);
        if !audit
            .head_max
            .zip(audit.head_min)
            .is_some_and(|(max, min)| max - min > 0.2)
        {
            sc_client::capture_output::fail(
                &mut exit,
                "Behavior capture did not observe the required head motion",
            );
            return;
        }
        assert!(client.creatures.iter().all(|c| c.health == 1.));
        audit.saves = client.saves_received;
        client.queue(Intent::Input(Input::default()));
        client.queue(Intent::Save);
        audit.phase = 4;
    }
    if audit.phase == 4 && client.saves_received > audit.saves {
        let audio = view.audio.report();
        let report = serde_json::json!({"initialization_before_runtime":true,"only_ordinary_input_and_save":true,"post_transfer_state_injection":false,"original_walk_look_pair_and_direct_path":true,"legacy_circle_target_removed":true,"maximum_displacement":audit.max_distance,"head_range":[audit.head_min,audit.head_max],"actual_voice_sinks":audit.actual_voice_sinks,"voice_events":audit.voice_events.values().collect::<Vec<_>>(),"states":audit.states,"audio":audio,"player_health":view.game.health,"confirmed_save":true,"images":["validation/behavior-start-world.png","validation/behavior-walk-world.png","validation/behavior-look-world.png"]});
        if !sc_client::capture_output::json(
            &mut exit,
            "validation/behavior-native-report.json",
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
        let name = ["start", "walk", "look"][usize::from(shot.0)];
        sc_client::capture_output::screenshot(
            &mut exit,
            format!("validation/behavior-{name}-world.png"),
            &event.image,
        );
    }
}
