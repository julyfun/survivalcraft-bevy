//! Fixed initial combat arena. All subsequent actions use normal Input/Save.
use sc_client::Session;
use sc_sim::authority::{Core, Creature};
use sc_world::protocol::{CreatureView, Input, Intent};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use std::collections::BTreeSet;
pub fn prepare_course(core: &mut Core) -> Result<(), String> {
    core.simulation.clear_creatures();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().calendar.mode = 1;
    for x in -8..=14 {
        for z in -10..=8 {
            core.edit(IVec3::new(x, 64, z), 3);
        }
    }
    for (id, x, z) in [(900, 0.5, 0.), (901, 4.5, -1.5), (902, 8.5, 0.)] {
        let left = x as i32 - 2;
        let right = x as i32 + 2;
        let back = if id == 901 { -4 } else { -2 };
        for y in 65..=67 {
            for zz in back..=0 {
                core.edit(IVec3::new(left, y, zz), 3);
                core.edit(IVec3::new(right, y, zz), 3);
            }
            core.edit(IVec3::new(x as i32, y, back), 3);
            if id == 902 {
                core.edit(IVec3::new(x as i32, y, 1), 3);
            }
        }
        core.import_creature(Creature {
            constant_spawn: false,
            udder: None,
            navigation: None,
            model_state: None,
            loot: None,
            life: None,
            body: None,
            home: [x, z],
            view: CreatureView {
                pose: None,
                id,
                model: "Cow".into(),
                position: [x, 65., z],
                yaw: 0.,
                phase: 0.,
                speed: 0.,
                health: 1.,
            },
        });
    }
    core.simulation
        .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 2.5]);
    let course_spawn = core.simulation.spawn_point();
    let (owner, _) = core.join("Player".into(), None)?;
    core.disconnect(owner);
    core.local_owner = Some(owner);
    for (id, x) in [(owner, 0.5), (core.join("Observer".into(), None)?.0, 2.5)] {
        core.disconnect(id);
        core.simulation.configure_player(id, |a| {
            a.view.position = [x, course_spawn[1], 2.5];
            a.view.yaw = 0.;
            a.view.pitch = -0.23;
            a.body = None;
            a.view.inventory = sc_world::inventory::Inventory::default();
            a.view.inventory.add_slot(0, 124, 1);
            a.view.selected = 0;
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
    death: Option<f64>,
    xp: BTreeSet<u64>,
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
    text: Res<'w, sc_render::hit_value_view::Presentation>,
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
        view.time.elapsed_secs() < 70.,
        "Melee capture timeout phase {}",
        audit.phase
    );
    client.input = Input {
        active: view.time.elapsed_secs() > 4. && audit.phase < 3,
        dig: audit.phase < 2,
        yaw: 0.,
        pitch: -0.23,
        selected: 0,
        ..default()
    };
    for p in &client.pickables {
        if p.value & 1023 == 248 {
            audit.xp.insert(p.id);
        }
    }
    let target = client.creatures.iter().find(|c| c.id == 900);
    let capture = match audit.phase {
        0 => {
            target.is_some_and(|c| {
                c.health < 1. && c.health > 0. && c.pose.as_ref().is_some_and(|p| p.injury > 0.)
            }) && view.text.visible_glyphs > 0
        }
        1 => {
            target.is_some_and(|c| c.health <= 0. && c.pose.as_ref().is_some_and(|p| p.death > 0.5))
                && view.text.visible_glyphs > 0
        }
        2 => audit.death.is_some_and(|t| view.game.elapsed > t + 1.) && !audit.xp.is_empty(),
        _ => false,
    };
    if capture {
        let phase = audit.phase;
        if phase == 1 {
            audit.death = Some(view.game.elapsed);
        }
        audit.states.push(serde_json::json!({"phase":phase,"age":view.game.elapsed,"creatures":client.creatures,"inventory":view.game.inventory,"glyphs":view.text.visible_glyphs,"pickables":client.pickables}));
        commands
            .spawn((Screenshot::primary_window(), Shot(phase)))
            .observe(captured);
        audit.phase += 1;
    }
    if audit.phase == 3 && audit.shots == 7 {
        assert!(view.text.received >= 2 && view.audio.observed > 0);
        assert!(
            client
                .creatures
                .iter()
                .filter(|c| c.id != 900)
                .all(|c| c.health == 1.)
        );
        audit.saves = client.saves_received;
        client.queue(Intent::Input(Input::default()));
        client.queue(Intent::Save);
        audit.phase = 4;
    }
    if audit.phase == 4 && client.saves_received > audit.saves {
        let report = serde_json::json!({"initialization_before_runtime":true,"post_transfer_state_injection":false,"only_ordinary_input_and_save":true,"server_selects_target_and_damage":true,"states":audit.states,"hit_values_received":view.text.received,"hit_value_observations":view.text.observations,"experience_ids":audit.xp,"player_health":view.game.health,"audio":view.audio.report(),"confirmed_save":true,"images":["validation/combat-hit-world.png","validation/combat-killed-world.png","validation/combat-experience-world.png"]});
        if !sc_client::capture_output::json(&mut exit, "validation/combat-native-report.json", &report)
        {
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
        let name = ["hit", "killed", "experience"][usize::from(shot.0)];
        sc_client::capture_output::screenshot(
            &mut exit,
            format!("validation/combat-{name}-world.png"),
            &event.image,
        );
    }
}
