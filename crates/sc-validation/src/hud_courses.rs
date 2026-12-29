//! Initial authoritative courses for HUD-driven validation captures.
use bevy::prelude::*;
use sc_sim::authority::{Core, Creature};
use sc_world::{locomotion::EYE, protocol::CreatureView};

pub fn behavior(core: &mut Core) -> Result<(), String> {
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

pub fn block_debris(core: &mut Core) -> Result<(), String> {
    if !core.simulation.flat() {
        return Err("Fragment course requires flat terrain".into());
    }
    core.simulation
        .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 4.5]);
    core.simulation.clear_creatures();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().calendar.mode = 1;
    for x in -2..=2 {
        for z in -2..=2 {
            core.simulation.terrain_mut().ensure(IVec2::new(x, z));
        }
    }
    core.edit(IVec3::new(0, 66, 1), 15);
    core.edit(IVec3::new(2, 66, 1), 21 | (17 << 14));
    core.edit(IVec3::new(-2, 66, 1), 256 | (10 << 14));
    Ok(())
}

pub fn chase(core: &mut Core) -> Result<(), String> {
    fear(core)?;
    core.simulation
        .configure_creature(900, |animal| animal.view.model = "Bull_Brown".into())?;
    // A passive animal in another pen exercises independent normal behavior.
    core.simulation
        .configure_creature(901, |animal| animal.view.model = "Horse_Bay".into())?;
    core.simulation.configure_player(1, |a| {
        a.view.inventory.slots[0] = sc_world::inventory::Slot {
            value: 21,
            count: 3,
        };
    })?;
    core.save()
}

pub fn combat(core: &mut Core) -> Result<(), String> {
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
            a.view.position = [x, course_spawn[1], 1.45];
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

pub fn death(core: &mut Core) -> Result<(), String> {
    core.simulation.clear_creatures();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().calendar.mode = 1;
    for x in -1..=1 {
        for z in -1..=1 {
            core.simulation.terrain_mut().ensure(IVec2::new(x, z));
        }
    }
    for x in -12..=12 {
        for z in -12..=12 {
            core.edit(IVec3::new(x, 64, z), 3);
        }
    }
    core.simulation.set_spawn_point([0.5, 65. + EYE, -5.5]);
    let course_spawn = core.simulation.spawn_point();
    for (id, x) in [(900, -3.5), (901, 5.5), (902, 0.5)] {
        core.import_creature(Creature {
            constant_spawn: false,
            udder: None,
            navigation: None,
            model_state: None,
            loot: None,
            life: None,
            home: [x, if id == 902 { 7.5 } else { 4.5 }],
            body: None,
            view: CreatureView {
                pose: None,
                id,
                model: "Cow".into(),
                position: [x, 95., if id == 902 { 7.5 } else { 4.5 }],
                yaw: 0.,
                phase: 0.,
                speed: 0.,
                health: 1.,
            },
        });
    }
    // A declared initial condition, analogous to loading a burning entity. No
    // command can set fire duration; normal fall/health/loot run after transfer.
    for (id, duration) in [(901, 15.), (902, 6.)] {
        core.simulation
            .run_body_fire_action(sc_sim::simulation::ignition::Operation::Set {
                target: sc_world::locomotion::BodyId::Creature(id),
                attacker: None,
                duration,
            })?;
    }
    let (owner, _) = core.join("Player".into(), None)?;
    core.disconnect(owner);
    core.local_owner = Some(owner);
    core.simulation.configure_player(owner, |actor| {
        actor.view.position = course_spawn;
        actor.view.yaw = std::f32::consts::PI;
        actor.view.pitch = -0.04;
        actor.body = None;
    })?;
    let (observer, _) = core.join("Observer".into(), None)?;
    core.disconnect(observer);
    core.simulation.configure_player(observer, |actor| {
        actor.view.position = [2.5, 65. + EYE, -5.5];
        actor.body = None;
    })?;
    core.save()
}

pub fn fear(core: &mut Core) -> Result<(), String> {
    core.simulation.clear_creatures();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().calendar.mode = 1;
    for x in -30..=32 {
        for z in -30..=32 {
            core.edit(IVec3::new(x, 64, z), 3);
        }
    }
    for (id, x, model) in [(900, 0.5, "Cow"), (901, 12.5, "Horse")] {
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
                position: [x, 65., 0.],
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
    for (id, x) in [(owner, 0.5), (core.join("Observer".into(), None)?.0, 8.5)] {
        core.disconnect(id);
        core.simulation.configure_player(id, |a| {
            a.view.position = [x, course_spawn[1], 2.5];
            a.view.yaw = 0.;
            a.view.pitch = -0.23;
            a.body = None;
            a.view.inventory = sc_world::inventory::Inventory::default();
            a.view.selected = 0;
        })?;
    }
    core.save()
}

pub fn footsteps(core: &mut Core) -> Result<(), String> {
    if !core.simulation.flat() {
        return Err("Footsteps course requires flat terrain".into());
    }
    core.simulation
        .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 8.5]);
    core.simulation.clear_creatures();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().calendar.mode = 1;
    for x in -1..=1 {
        for z in -3..=1 {
            core.simulation.terrain_mut().ensure(IVec2::new(x, z));
        }
    }
    for x in -2..=2 {
        for z in -30..=12 {
            let ground = if z >= 4 || z <= -21 {
                21
            } else if z >= -4 {
                7
            } else {
                3
            };
            core.edit(IVec3::new(x, 64, z), ground);
            core.edit(
                IVec3::new(x, 65, z),
                if (-20..=-13).contains(&z) { 18 } else { 0 },
            );
        }
    }
    Ok(())
}

pub fn health(core: &mut Core) -> Result<(), String> {
    level(core)?;
    for x in -5..=0 {
        for z in -3..=3 {
            core.edit(IVec3::new(x, 90, z), 3);
        }
    }
    core.simulation
        .set_spawn_point([-1.5, 91. + sc_world::locomotion::EYE, 0.5]);
    let course_spawn = core.simulation.spawn_point();
    let (owner, _) = core.join("Player".into(), None)?;
    core.disconnect(owner);
    core.local_owner = Some(owner);
    core.simulation.configure_player(owner, |a| {
        a.view.position = course_spawn;
        a.body = None;
        a.view.level = 10.;
        a.view.inventory.add_slot(0, 9, 7);
        a.view.inventory.add_slot(10, 3, 4);
    })?;
    let (observer, _) = core.join("Observer".into(), None)?;
    core.disconnect(observer);
    core.simulation.configure_player(observer, |observer| {
        observer.view.position = [-3.5, 91. + sc_world::locomotion::EYE, 0.5];
        observer.body = None;
    })?;
    core.save()
}

pub fn ladder(core: &mut Core) -> Result<(), String> {
    if !core.simulation.flat() {
        return Err("Ladder course requires flat terrain".into());
    }
    core.simulation
        .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 1.1]);
    core.simulation.clear_creatures();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().calendar.mode = 1;
    for x in -1..=1 {
        for z in -1..=1 {
            core.simulation.terrain_mut().ensure(IVec2::new(x, z));
        }
    }
    for x in -8..=12 {
        for z in -8..=8 {
            core.edit(IVec3::new(x, 64, z), 3);
        }
    }
    // Supporting wall exists before placing ladders; subsequent changes use normal callbacks.
    for x in -1..=4 {
        for y in 65..=69 {
            core.edit(IVec3::new(x, y, -1), 3);
        }
    }
    for x in -1..=4 {
        for z in -3..=-1 {
            core.edit(IVec3::new(x, 69, z), 3);
        }
    }
    for y in 65..=69 {
        core.edit(IVec3::new(0, y, 0), 59);
        core.edit(IVec3::new(3, y, 0), 213);
    }
    core.edit(IVec3::new(6, 66, 3), 2);
    core.edit(IVec3::new(6, 66, 4), 59);
    Ok(())
}

pub fn level(core: &mut Core) -> Result<(), String> {
    if !core.simulation.flat() {
        return Err("Level course requires flat terrain".into());
    }
    core.simulation
        .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 0.5]);
    core.simulation.clear_creatures();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().calendar.mode = 1;
    core.simulation.set_naked_spawn(false);
    for x in -1..=1 {
        for z in -1..=1 {
            core.simulation.terrain_mut().ensure(IVec2::new(x, z));
        }
    }
    for x in -8..=18 {
        for z in -8..=14 {
            core.edit(IVec3::new(x, 64, z), 3);
        }
    }
    for x in 2..=12 {
        for z in 0..=2 {
            core.edit(IVec3::new(x, 65, z), 3);
        }
    }
    // An ordinary raycast/mining target for independent server probes.
    core.edit(IVec3::new(0, 66, -2), 15);
    Ok(())
}

pub fn navigation(core: &mut Core) -> Result<(), String> {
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

pub fn quadruped(core: &mut Core) -> Result<(), String> {
    death(core)?;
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
