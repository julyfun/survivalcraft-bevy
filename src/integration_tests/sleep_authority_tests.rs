use crate::acceptance::SLEEP_TICK;
use sc_sim::authority::{Config, Core};
use sc_world::{
    catalog::Catalog,
    protocol::{Input, Intent},
};
use sc_validation::sleep_course::{self, Kind};
use std::path::Path;
fn course(kind: Kind) -> (tempfile::TempDir, Core, u64, String) {
    let dir = tempfile::tempdir().unwrap();
    let mut core = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival: true,
            save: dir.path().join("world.server.json"),
            source: None,
        },
        Catalog::load(Path::new("assets")).unwrap(),
    )
    .unwrap();
    sleep_course::prepare(&mut core, kind).unwrap();
    let id = core.local_owner.unwrap();
    let token = core.player(id).unwrap().token.clone();
    core.join("Player".into(), Some(&token)).unwrap();
    (dir, core, id, token)
}
fn command(core: &mut Core, id: u64, intent: Intent) -> Result<(), String> {
    core.command(
        id,
        core.player(id).unwrap().view.acknowledged + 1,
        core.tick(),
        intent,
    )
}
fn input(core: &mut Core, id: u64) {
    let a = &core.player(id).unwrap();
    let input = Input {
        active: true,
        yaw: a.view.yaw,
        pitch: a.view.pitch,
        selected: a.view.selected,
        ..Default::default()
    };
    command(core, id, Intent::Input(input)).unwrap();
}
fn advance(core: &mut Core, ids: &[u64], frames: usize) {
    for _ in 0..frames {
        for &id in ids {
            input(core, id);
        }
        core.step();
    }
}
#[test]
fn sleep_authority_checks_roof_locks_orders_and_advances_the_whole_world() {
    let (_dir, mut core, id, _) = course(Kind::Open);
    input(&mut core, id);
    core.step();
    command(&mut core, id, Intent::Sleep).unwrap();
    assert!(!core.player(id).unwrap().sleep.as_ref().unwrap().sleeping());
    assert!(core.simulation.outbox().iter().any(|(_, e)| matches!(
        e,
        sc_world::protocol::ServerMessage::SleepNotice {
            reason: sc_world::sleep::Notice::Shelter,
            ..
        }
    )));
    let (_dir, mut core, id, _) = course(Kind::Manual);
    input(&mut core, id);
    core.step();
    command(&mut core, id, Intent::Sleep).unwrap();
    assert!(command(&mut core, id, Intent::WakeUp).is_err());
    assert!(command(&mut core, id, Intent::Equip { slot: 0, item: 162 }).is_err());
    let before = core.player(id).unwrap().view.position;
    for _ in 0..130 {
        command(
            &mut core,
            id,
            Intent::Input(Input {
                active: true,
                axes: [1., 1., 1.],
                jump: true,
                dig: true,
                use_item: true,
                yaw: 1.,
                pitch: 1.,
                ..Default::default()
            }),
        )
        .unwrap();
        core.step();
    }
    let a = &core.player(id).unwrap();
    assert!(
        (a.view.position[0] - before[0]).abs() < 0.01
            && (a.view.position[2] - before[2]).abs() < 0.01
    );
    assert_eq!(a.sleep_statistics.went, 1);
    assert!(core.simulation.time().elapsed > 130. && core.tick() < 140);
    assert!(a.view.health > 0.64 && a.fatigue.as_ref().unwrap().rest > 0.9);
    assert!(
        core.simulation.furnaces_snapshot()[&[3, 65, 0]]
            .slot(core.simulation.furnaces_snapshot()[&[3, 65, 0]].result_index())
            .count
            >= 4
    );
    assert!(
        core.simulation
            .terrain()
            .value(bevy::math::IVec3::new(4, 65, 0))
            >> 14
            < 3
    );
    command(&mut core, id, Intent::WakeUp).unwrap();
    assert!(!core.player(id).unwrap().sleep.as_ref().unwrap().sleeping());
    advance(&mut core, &[id], 45);
    assert_eq!(core.player(id).unwrap().sleep.as_ref().unwrap().factor, 0.);
    assert!(core.player(id).unwrap().personal_spawn.is_some());
    let elapsed = core.simulation.time().elapsed;
    advance(&mut core, &[id], 3);
    assert!((core.simulation.time().elapsed - elapsed - 0.1).abs() < 0.00001);
}
#[test]
fn sleep_authority_requires_every_connected_living_player_to_be_fully_asleep() {
    let (_dir, mut core, id, _) = course(Kind::Manual);
    let (other, _) = core.join("Other".into(), None).unwrap();
    // Both course bodies are initialized before the first simulation update.
    {
        let mut a = core.player(other).unwrap().saved();
        a.view.position = [2.5, 65. + sc_world::locomotion::EYE, 0.5];
        let mut body =
            sc_world::locomotion::Body::from_eye(bevy::math::Vec3::from_array(a.view.position));
        body.standing = Some(2);
        a.body = Some(body);
        a.fatigue = Some(sc_world::sleep::Fatigue::new(0.3));
        a.sleep = Some(Default::default());
        core.put_player(a.view.id, a);
    }
    input(&mut core, id);
    input(&mut core, other);
    core.step();
    command(&mut core, id, Intent::Sleep).unwrap();
    let elapsed = core.simulation.time().elapsed;
    advance(&mut core, &[id, other], 120);
    assert!((core.simulation.time().elapsed - elapsed - 4.).abs() < 0.00001);
    assert_eq!(core.player(id).unwrap().sleep.as_ref().unwrap().factor, 1.);
    command(&mut core, other, Intent::Sleep).unwrap();
    advance(&mut core, &[id, other], 110);
    let elapsed = core.simulation.time().elapsed;
    advance(&mut core, &[id, other], 1);
    assert!((core.simulation.time().elapsed - elapsed - SLEEP_TICK).abs() < 0.00001);
    core.disconnect(other);
    let elapsed = core.simulation.time().elapsed;
    advance(&mut core, &[id], 1);
    assert!((core.simulation.time().elapsed - elapsed - SLEEP_TICK).abs() < 0.00001);
    // A real late join vetoes the next batch; leaving resumes the same policy.
    let (late, _) = core.join("Late awake player".into(), None).unwrap();
    let elapsed = core.simulation.time().elapsed;
    advance(&mut core, &[id, late], 1);
    assert!(core.simulation.time().elapsed - elapsed <= 0.100001);
    let elapsed = core.simulation.time().elapsed;
    advance(&mut core, &[id, late], 30);
    assert!((core.simulation.time().elapsed - elapsed - 1.).abs() < 0.00001);
    core.disconnect(late);
    advance(&mut core, &[id], 1);
    let elapsed = core.simulation.time().elapsed;
    advance(&mut core, &[id], 1);
    assert!((core.simulation.time().elapsed - elapsed - SLEEP_TICK).abs() < 0.00001);
    command(&mut core, id, Intent::WakeUp).unwrap();
    let elapsed = core.simulation.time().elapsed;
    advance(&mut core, &[id], 1);
    assert!(core.simulation.time().elapsed - elapsed <= 0.100001);
}
#[test]
fn sleep_authority_midnight_wakes_at_original_day_start_without_fixed_duration() {
    let (_dir, mut core, id, _) = course(Kind::Night);
    assert!(
        core.simulation
            .time()
            .calendar
            .view(core.simulation.time().elapsed)
            .time_of_day
            < 0.00001
    );
    input(&mut core, id);
    core.step();
    command(&mut core, id, Intent::Sleep).unwrap();
    let mut frames = 0;
    while core.player(id).unwrap().sleep.as_ref().unwrap().sleeping() {
        let elapsed = core.simulation.time().elapsed;
        advance(&mut core, &[id], 1);
        assert!(core.simulation.time().elapsed - elapsed <= SLEEP_TICK + 0.00001);
        frames += 1;
        assert!(frames < 600);
    }
    let day = core
        .simulation
        .time()
        .calendar
        .view(core.simulation.time().elapsed);
    assert!((day.time_of_day - day.starts[1]).abs() < 0.0001);
    // Natural wake is observed inside a source fixed-step batch; its fade and
    // policy transition can consume two more 0.05s substeps before it stops.
    assert!(
        (core.simulation.time().elapsed - 460.).abs() < 0.151,
        "elapsed={}, day={:?}, frames={frames}",
        core.simulation.time().elapsed,
        day
    );
    assert!(core.player(id).unwrap().fatigue.as_ref().unwrap().rest > 0.9999);
    assert_eq!(core.player(id).unwrap().sleep_statistics.went, 1);
}
#[test]
fn sleep_authority_persists_sleep_resets_transients_and_rejects_corruption() {
    let (_dir, mut core, id, token) = course(Kind::Manual);
    input(&mut core, id);
    core.step();
    command(&mut core, id, Intent::Sleep).unwrap();
    advance(&mut core, &[id], 105);
    core.save().unwrap();
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&core.storage.save).unwrap()).unwrap();
    assert_eq!(saved["version"], sc_sim::authority::SAVE_VERSION);
    let config = core.launch_config();
    let rest = core.player(id).unwrap().fatigue.as_ref().unwrap().rest;
    drop(core);
    let mut core = Core::open(config.clone(), Catalog::load(Path::new("assets")).unwrap()).unwrap();
    assert_eq!(
        core.player(id).unwrap().fatigue.as_ref().unwrap().rest,
        rest
    );
    assert_eq!(core.player(id).unwrap().sleep.as_ref().unwrap().factor, 1.);
    assert_eq!(
        core.player(id).unwrap().sleep.as_ref().unwrap().min_wetness,
        f32::MAX
    );
    core.join("Player".into(), Some(&token)).unwrap();
    advance(&mut core, &[id], 1);
    assert!(core.simulation.time().elapsed > saved["elapsed"].as_f64().unwrap() + 0.9);
    for (field, value) in [
        ("fatigue", serde_json::json!({"rest":2.})),
        ("sleep", serde_json::json!({"start":1e20,"manual":true})),
        (
            "sleep_statistics",
            serde_json::json!({"went":0,"slept":-1.}),
        ),
    ] {
        let mut invalid = saved.clone();
        invalid["players"][id.to_string()][field] = value;
        std::fs::write(&config.save, serde_json::to_vec(&invalid).unwrap()).unwrap();
        assert!(
            Core::open(config.clone(), Catalog::load(Path::new("assets")).unwrap()).is_err(),
            "{field}"
        );
    }
}
#[test]
fn forced_sleep_and_death_respawn_keep_player_owned_statistics_and_spawn() {
    let (_dir, mut core, id, _) = course(Kind::Forced);
    advance(&mut core, &[id], 2);
    assert!(core.player(id).unwrap().sleep.as_ref().unwrap().sleeping());
    assert!(!core.player(id).unwrap().sleep.as_ref().unwrap().manual);
    assert!(command(&mut core, id, Intent::WakeUp).is_err());
    let (_dir, mut core, id, _) = course(Kind::Manual);
    {
        let mut a = core.player(id).unwrap().saved();
        a.view.health = 0.;
        let life = a.life.get_or_insert_with(Default::default);
        life.death_tick = Some(0);
        life.death_time = Some(0.);
        a.personal_spawn = Some([2.5, 65.1, 2.5]);
        a.sleep_statistics.went = 3;
        a.sleep_statistics.slept = 4.5;
        a.sleep.as_mut().unwrap().start = Some(100.);
        core.put_player(a.view.id, a);
    }
    core.simulation.set_tick(100);
    command(&mut core, id, Intent::Respawn).unwrap();
    let a = &core.player(id).unwrap();
    assert_eq!(a.sleep_statistics.went, 3);
    assert_eq!(a.sleep_statistics.slept, 4.5);
    assert_eq!(a.personal_spawn, Some([2.5, 65.1, 2.5]));
    assert_eq!(a.view.position, [2.5, 65.01 + sc_world::locomotion::EYE, 2.5]);
    assert_eq!(a.view.health, 1.);
}
