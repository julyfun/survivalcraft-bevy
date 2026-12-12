//! Real mixed Runtime transports; only Input/Save after fixture transfer.
use super::roaming_scenarios as course;
use super::*;
use sc_world::creature_model::{Rig, View};
fn bird(h: &Harness) -> sc_sim::simulation::residents::CreatureRead<'_> {
    h.runtime
        .core
        .creatures()
        .find(|c| c.view.model == "Seagull")
        .unwrap()
}
fn pose(h: &Harness) -> &View {
    bird(h).view.pose.as_ref().unwrap()
}
fn replicated(h: &Harness) -> bool {
    h.peers.iter().all(|p| {
        p.creatures
            .iter()
            .find(|c| c.id == bird(h).view.id)
            .and_then(|c| c.pose.as_ref())
            == Some(pose(h))
    })
}
#[test]
fn bird_model_authority_real_flight_wings_two_replicas_pause_and_actual_restart_modes_transports() {
    let mut rows = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let mut h = course::setup(survival, tcp);
            course::drive(&mut h, true, "bird model takes flight", |h| {
                bird(h).view.position[1] > 66.5
                    && bird(h)
                        .navigation
                        .as_ref()
                        .unwrap()
                        .motion
                        .last_fly
                        .is_some()
                    && matches!(pose(h).rig, Some(Rig::Bird(_)))
                    && replicated(h)
            });
            let Some(Rig::Bird(initial)) = &pose(&h).rig else {
                panic!("Bird rig missing")
            };
            let wing = initial.wing;
            course::drive(&mut h, true, "bird wing movement", |h| {
                matches!(&pose(h).rig,Some(Rig::Bird(p)) if (p.wing-wing).abs()>0.1)
                    && replicated(h)
            });
            let before = course::save(&mut h);
            h.wait(replicated).unwrap();
            let frozen = pose(&h).clone();
            let elapsed = h.runtime.core.simulation.time().elapsed;
            for _ in 0..40 {
                h.pump().unwrap();
            }
            assert_eq!(pose(&h), &frozen);
            assert_eq!(h.runtime.core.simulation.time().elapsed, elapsed);
            let index = before["creatures"]
                .as_array()
                .unwrap()
                .iter()
                .position(|c| c["view"]["model"] == "Seagull")
                .unwrap();
            assert!(
                before["creatures"][index]["model_state"]
                    .get("bird")
                    .is_none()
            );
            assert!(before["creatures"][index]["view"].get("pose").is_none());
            let position = bird(&h).body.as_ref().unwrap().position;
            h = course::restart(h, tcp);
            assert_eq!(bird(&h).body.as_ref().unwrap().position, position);
            assert!(bird(&h).model_state.as_ref().unwrap().bird.is_none());
            let after = course::save(&mut h);
            assert_eq!(
                before["creatures"][index]["navigation"]["fly"],
                after["creatures"][index]["navigation"]["fly"]
            );
            course::drive(&mut h, true, "bird animation after restart", |h| {
                matches!(pose(h).rig, Some(Rig::Bird(_))) && replicated(h)
            });
            course::save(&mut h);
            rows.push(serde_json::json!({"survival":survival,"owner_tcp":tcp,"real_flight_and_wing_motion":true,"replicas_equal":true,"pause_fixed":true,"actual_restart":true}));
        }
    }
    std::fs::write(
        "target/bird-model-runtime-flight.json",
        serde_json::to_vec_pretty(&rows).unwrap(),
    )
    .unwrap();
}

#[test]
fn bird_model_authority_normal_melee_death_folds_bones_and_retains_life_loot_on_restart() {
    // Reuse the declared pre-Runtime water/weapon fixture. Subsequent interaction
    // remains ordinary Input/Save, including aiming at the actual moving bird.
    use super::fish_scenarios as water;
    for tcp in [false, true] {
        let mut h = water::setup(false, tcp, "Seagull", true);
        for _ in 0..1200 {
            water::input(&mut h, true, true);
            h.pump().unwrap();
            if bird(&h).view.health == 0. {
                break;
            }
        }
        assert_eq!(
            bird(&h).view.health,
            0.,
            "Normal melee did not hit the bird"
        );
        for _ in 0..12 {
            water::input(&mut h, true, false);
            h.pump().unwrap();
        }
        let Some(Rig::Bird(p)) = &pose(&h).rig else {
            panic!("Dead bird rig missing")
        };
        assert_eq!(p.pitch, std::f32::consts::FRAC_PI_2);
        assert_eq!(p.wing, 0.);
        assert_eq!(p.legs, [0.; 2]);
        assert_eq!(p.head, [0.; 3]);
        assert_eq!(p.neck, [0.; 2]);
        assert!(bird(&h).life.as_ref().unwrap().death_time.is_some());
        assert!(bird(&h).loot.is_some());
        let before = water::save(&mut h);
        assert!(before["creatures"][0]["view"].get("pose").is_none());
        std::fs::write(
            "target/bird-model-backward-source.json",
            serde_json::to_vec_pretty(&before).unwrap(),
        )
        .unwrap();
        h = water::restart(h, tcp);
        assert!(bird(&h).model_state.as_ref().unwrap().bird.is_none());
        let after = water::save(&mut h);
        assert_eq!(
            before["creatures"][0]["life"],
            after["creatures"][0]["life"]
        );
        assert_eq!(
            before["creatures"][0]["loot"],
            after["creatures"][0]["loot"]
        );
        for _ in 0..12 {
            water::input(&mut h, true, false);
            h.pump().unwrap();
        }
        assert!(
            matches!(&pose(&h).rig,Some(Rig::Bird(p)) if p.pitch==std::f32::consts::FRAC_PI_2&&p.wing==0.)
        );
        water::save(&mut h);
    }
}
