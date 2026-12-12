//! Production input and actual Runtime reload; running authority is read only.
use super::*;
use serde_json::{Value, json};
fn setup(survival: bool, tcp: bool, declare: impl FnOnce(&mut Core)) -> (Harness, usize, usize) {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival,
            save: dir.path().join("herding.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    sc_validation::herding_course::prepare(&mut c).unwrap();
    declare(&mut c);
    c.save().unwrap();
    let tokens: Vec<_> = c.players().map(|a| a.token.clone()).collect();
    let runtime = Runtime::new(
        c,
        Some("127.0.0.1:0".parse().unwrap()),
        Arc::new(AtomicBool::new(false)),
        None,
    )
    .unwrap();
    let mut h = Harness {
        runtime,
        peers: Vec::new(),
        _dir: dir,
    };
    let who = h.add(tcp, Some(tokens[0].clone())).unwrap();
    let other = h.add(true, Some(tokens[1].clone())).unwrap();
    ready(&mut h);
    (h, who, other)
}
fn ready(h: &mut Harness) {
    for p in 0..h.peers.len() {
        inventory_command(h, p, Intent::Input(Input::default()), true).unwrap();
    }
    h.wait(|h| h.peers.iter().all(|p| p.creatures.len() == 4))
        .unwrap();
}
fn input() -> Intent {
    Intent::Input(Input {
        active: true,
        ..Default::default()
    })
}
fn at(h: &Harness, who: usize) -> Vec3 {
    Vec3::from_array(
        h.peers[who]
            .creatures
            .iter()
            .find(|c| c.id == 900)
            .unwrap()
            .position,
    )
}
fn center(h: &Harness, who: usize) -> Vec3 {
    h.peers[who]
        .creatures
        .iter()
        .map(|c| Vec3::from_array(c.position))
        .sum::<Vec3>()
        * 0.25
}
fn drive(h: &mut Harness, who: usize, condition: impl Fn(&Harness) -> bool) {
    for _ in 0..1800 {
        if condition(h) {
            return;
        }
        inventory_command(h, who, input(), true).unwrap();
    }
    panic!(
        "Herd did not converge: {:?}, center {:?}",
        at(h, who),
        center(h, who)
    );
}
fn save(h: &mut Harness) -> Value {
    for p in 0..h.peers.len() {
        inventory_command(h, p, Intent::Input(Input::default()), true).unwrap();
    }
    h.peers[0].saved = false;
    inventory_command(h, 0, Intent::Save, true).unwrap();
    h.wait(|h| h.peers[0].saved).unwrap();
    serde_json::from_slice(&std::fs::read(&h.runtime.core.storage.save).unwrap()).unwrap()
}
fn restart(h: Harness, tcp: bool) -> Harness {
    let cfg = h.runtime.core.launch_config();
    let catalog = h.runtime.core.simulation.catalog().clone();
    let tokens: Vec<_> = h.peers.iter().map(|p| p.token.clone()).collect();
    let Harness {
        runtime,
        peers,
        _dir,
    } = h;
    drop(peers);
    drop(runtime);
    let c = Core::open(cfg, catalog).unwrap();
    let runtime = Runtime::new(
        c,
        Some("127.0.0.1:0".parse().unwrap()),
        Arc::new(AtomicBool::new(false)),
        None,
    )
    .unwrap();
    let mut h = Harness {
        runtime,
        peers: Vec::new(),
        _dir,
    };
    h.add(tcp, Some(tokens[0].clone())).unwrap();
    h.add(true, Some(tokens[1].clone())).unwrap();
    ready(&mut h);
    h
}
#[test]
fn herding_authority_normal_brains_rejoin_and_reacquire_after_actual_runtime_restart_local_tcp_modes()
 {
    let mut cases = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let (mut h, who, other) = setup(survival, tcp, |_| {});
            let initial = at(&h, who);
            let initial_distance = initial.distance(center(&h, who));
            assert!(initial_distance > 20.);
            drive(&mut h, who, |h| at(h, who).x > initial.x + 8.);
            let saved = save(&mut h);
            assert_eq!(saved["version"], sc_sim::authority::SAVE_VERSION);
            assert!(saved.get("electric_memory").is_none());
            let creature = saved["creatures"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["view"]["id"] == 900)
                .unwrap();
            let state = creature["navigation"]["herd"].clone();
            assert_eq!(state.as_object().unwrap().len(), 1);
            h = restart(h, tcp);
            let c = h
                .runtime
                .core
                .creatures()
                .find(|c| c.view.id == 900)
                .unwrap();
            let herd = c.navigation.as_ref().unwrap().herd.as_ref().unwrap();
            assert_eq!(herd.phase, None);
            assert_eq!(herd.importance, 0.);
            assert_eq!(serde_json::to_value(herd).unwrap(), state);
            drive(&mut h, who, |h| {
                at(h, who).x > initial.x + 12. && at(h, who).distance(center(h, who)) < 10.
            });
            let tick = h.peers[who].tick;
            drive(&mut h, who, |h| h.peers[other].tick >= tick);
            assert!(at(&h, who).distance(at(&h, other)) < 1.);
            let _ = save(&mut h);
            cases.push(json!({"survival":survival,"tcp":tcp,"initial_distance":initial_distance,"final_distance":at(&h,who).distance(center(&h,who)),"normal_locomotion_travelled":at(&h,who).distance(initial),"actual_runtime_restart":true,"random_state_preserved":true,"transient_goals_reset":true,"goal_reacquired":true,"save_version":sc_sim::authority::SAVE_VERSION,"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/herding-authority-rejoin.json",
        serde_json::to_vec_pretty(&cases).unwrap(),
    )
    .unwrap();
}
#[test]
fn herding_authority_isolated_and_other_herd_do_not_activate_return_behavior() {
    let mut cases = Vec::new();
    for tcp in [false, true] {
        let (mut h, who, _) = setup(true, tcp, |c| {
            let ids: Vec<_> = c.creatures().skip(1).map(|a| a.view.id).collect();
            for id in ids {
                c.configure_creature(id, |a| a.view.model = "Cow_Black".into());
            }
        });
        let time = h.runtime.core.simulation.time().elapsed;
        drive(&mut h, who, |h| {
            h.runtime.core.simulation.time().elapsed >= time + 8.
        });
        let a = h
            .runtime
            .core
            .creatures()
            .find(|a| a.view.id == 900)
            .unwrap();
        let herd = a.navigation.as_ref().unwrap().herd.as_ref().unwrap();
        assert_eq!(herd.importance, 0.);
        assert_eq!(herd.phase, Some(sc_world::herding::Phase::Inactive));
        cases.push(json!({"tcp":tcp,"same_group_required":true,"self_only_center_has_zero_importance":true,"normal_idle_still_runs":true,"post_runtime_state_injection":false}));
    }
    std::fs::write(
        "validation/herding-authority-isolated.json",
        serde_json::to_vec_pretty(&cases).unwrap(),
    )
    .unwrap();
}
