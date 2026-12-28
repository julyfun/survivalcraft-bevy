//! Course setup helpers that combine authority Core setup with parity courses.
use bevy::math::IVec3;
use sc_sim::authority::Core;

pub fn prepare_thermometer_course(core: &mut Core) -> Result<(), String> {
    crate::campfire_parity::prepare_course(core)?;
    for x in -4..=6 {
        for y in 65..=67 {
            for z in -2..=2 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    core.simulation.clear_tables();
    core.simulation.clear_furnaces();
    core.simulation
        .restore_meters(Some(sc_world::meters::State::default()))
        .unwrap_or_else(|error| core.simulation_error = Some(error));
    core.edit(IVec3::new(3, 65, 0), 209 | (15 << 14));
    for x in [-2, 2] {
        core.edit(IVec3::new(x, 65, -1), 3);
        core.edit(IVec3::new(x, 65, 0), 120);
    }
    core.simulation
        .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 3.5]);
    let course_spawn = core.simulation.spawn_point();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |a| {
            a.view.position = course_spawn;
            a.view.yaw = 0.;
            a.view.pitch = -0.15;
            a.body = None;
            a.view.inventory = sc_world::inventory::Inventory::default();
            a.view.inventory.add_slot(0, 120, 8);
            a.view.inventory.add_slot(1, 3, 16);
            a.view.inventory.add_slot(2, 105, 8);
            a.view.selected = 3;
        })?;
    }
    core.update_meters();
    core.save()
}

pub fn prepare_vitals_course(core: &mut Core) -> Result<(), String> {
    crate::fluid_parity::prepare_course(core);
    if core.simulation.player_count() == 0 {
        let (id, _) = core.join("Player".into(), None)?;
        core.disconnect(id);
        core.local_owner = Some(id);
    }
    core.simulation.set_naked_spawn(false);
    core.edit(IVec3::new(-5, 69, -2), 209 | (15 << 14));
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |a| {
            let mut clothes = sc_world::clothing::State::starter(a.view.id as u32);
            clothes.set(0, vec![203 | (18 << 14)]);
            let mut torso = clothes.layers[1].clone();
            torso.push(203 | (6 << 14));
            clothes.set(1, torso);
            let mut legs = clothes.layers[2].clone();
            legs.push(203 | (7 << 14));
            clothes.set(2, legs);
            let mut feet = clothes.layers[3].clone();
            feet.pop();
            feet.push(203 | (8 << 14));
            clothes.set(3, feet);
            a.view.clothes = (&clothes).into();
            a.clothing = Some(clothes);
            a.vitals = Default::default();
            a.view.vitals = (&a.vitals).into();
            a.vital_sounds = None;
            a.view.inventory = sc_world::inventory::Inventory::default();
            a.view.inventory.add_slot(0, 9, 10);
            a.view.yaw = -std::f32::consts::FRAC_PI_2;
            a.view.pitch = -0.15;
        })?;
    }
    core.save()
}

pub fn prepare_blast_course(core: &mut Core) -> Result<(), String> {
    crate::furnace_parity::prepare_course(core)?;
    core.simulation
        .restore_blast_state(sc_sim::blast::State::new(core.simulation.seed()))?;
    core.simulation.clear_deferred_blasts();
    for x in -8..=8 {
        for z in -8..=8 {
            core.edit(IVec3::new(x, 64, z), 1);
        }
    }
    for x in -2..=2 {
        for y in 65..=67 {
            core.edit(IVec3::new(x, y, -1), if x == 0 && y == 66 { 15 } else { 2 });
        }
    }
    let table = IVec3::new(1, 65, 1);
    core.edit(table, 27);
    let mut slots = sc_world::crafting_table::Table::new(3, core.revision(), 42);
    sc_world::crafting_table::Container::add(&mut slots, 0, 105, 1, core.simulation.catalog(), 1.);
    core.simulation
        .set_table(table.to_array(), slots)
        .unwrap_or_else(|error| core.simulation_error = Some(error));
    core.edit(IVec3::new(4, 65, 1), 105);
    core.simulation.clear_creatures();
    core.import_creature(sc_sim::authority::Creature {
        constant_spawn: false,
        udder: None,
        navigation: None,
        model_state: None,
        loot: None,
        life: None,
        view: sc_world::protocol::CreatureView {
            pose: None,
            id: 900,
            model: "Cow".into(),
            position: [2.5, 65., 0.5],
            yaw: 0.,
            phase: 0.,
            speed: 0.,
            health: 1.,
        },
        body: None,
        home: [2.5, 0.5],
    });
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |a| {
            a.view.inventory = sc_world::inventory::Inventory::default();
            a.view.inventory.add_slot(0, 249, 3);
            a.view.inventory.add_slot(1, 105, 1);
            a.view.inventory.add_slot(2, 108, 8);
            a.view.inventory.add_slot(3, 64, 1);
        })?;
    }
    core.save()
}

pub fn prepare_world_fire_course(core: &mut Core) -> Result<(), String> {
    crate::fire_parity::prepare_course(core)?;
    for x in -1..=1 {
        core.edit(IVec3::new(x, 65, 1), 0);
    }
    core.simulation.clear_tables();
    core.simulation
        .set_spawn_point([-0.5, 65. + sc_world::locomotion::EYE, 4.5]);
    let course_spawn = core.simulation.spawn_point();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |a| {
            a.view.position = course_spawn;
            a.view.yaw = 0.;
            a.view.pitch = -0.3;
            a.body = None;
        })?;
    }
    for (x, rotation, hot) in [(-4, 0, false), (-1, 0, true), (2, 1, true), (5, 2, true)] {
        let p = IVec3::new(x, 65, 0);
        core.edit(p, 64 | (rotation << 14));
        if hot {
            let mut f = core
                .simulation
                .furnace_mut(&p.to_array())
                .ok_or("Fire course furnace is missing")?;
            assert!(f.add(0, 249, 16));
            let fuel = f.fuel_index();
            assert!(f.add(fuel, 22, 3));
        }
    }
    let wood = IVec3::new(-1, 65, 2);
    core.edit(wood, 9);
    core.edit(wood + IVec3::Y, 104);
    core.simulation
        .terrain_fire_mut()
        .state
        .as_mut()
        .ok_or("World-fire course state is missing")?
        .burn
        .push((wood.to_array(), 0.));
    core.simulation.time_mut().elapsed = 4.;
    core.save()
}
