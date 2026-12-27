use super::*;
use piston::PistonMode::*;

const BASE: IVec3 = IVec3::new(5, 80, 5);

fn config(mode: PistonMode, face: u8) -> u32 {
    piston::with_settings(
        piston::with_face(BLOCK_ID | ((mode as u32) << 15), face),
        piston::PistonSettings {
            max_extension: 8,
            pull_count: 2,
            speed: 0,
        },
    )
}

fn fixture(mode: PistonMode) -> App {
    let mut app = crate::simulation::tests::fixture().0;
    put(app.world_mut(), 0, config(mode, 1));
    app
}

fn put(world: &mut World, i: i32, value: u32) {
    world
        .resource_mut::<Terrain>()
        .edit(BASE + IVec3::X * i, value);
}

fn at(world: &World, i: i32) -> u32 {
    world.resource::<Terrain>().value(BASE + IVec3::X * i)
}

fn request(world: &mut World, target: u8) {
    world
        .resource_mut::<circuits::Runtime>()
        .piston_requests
        .insert(BASE.to_array(), target);
}

fn step(world: &mut World) {
    let mut frame = world.resource_mut::<Frame>();
    frame.tick += 1;
    frame.dt = 0.125;
    frame.game_time += 0.125;
    frame.age = frame.game_time;
    run_action(world, false).unwrap();
    run_pistons(world, false).unwrap();
}

fn active(world: &World) -> Option<&Set> {
    let entity = world.resource::<Registry>().active.values().next()?;
    Some(&world.get::<MovingSet>(*entity).unwrap().0)
}

fn settle(world: &mut World) {
    for _ in 0..60 {
        step(world);
        if active(world).is_none() {
            return;
        }
    }
    panic!("Motion did not finish")
}

fn check(world: &World, length: i32) {
    let value = at(world, 0);
    assert!(piston::valid(value));
    assert_eq!(piston::is_extended(value), length > 0);
    let face = piston::face(value);
    let terrain = world.resource::<Terrain>();
    assert_eq!(extension_length(terrain, BASE, face), length);
    for i in 1..=length {
        assert_eq!(
            terrain.value(BASE + NORMALS[face as usize] * i),
            piston::head_value(piston::mode(value).unwrap(), face, i < length)
        );
    }
}

#[test]
fn piston_empty_partial_and_full_strokes_on_each_axis() {
    let mut app = fixture(Pushing);
    let w = app.world_mut();
    for face in 0..6 {
        put(w, 0, config(Pushing, face));
        for length in [3, 8, 2, 0] {
            request(w, length);
            settle(w);
            check(w, i32::from(length));
        }
    }
}

#[test]
fn piston_push_limit_and_blocked_retry_are_atomic() {
    for count in [1, 8, 9] {
        let mut app = fixture(Pushing);
        let w = app.world_mut();
        for i in 1..=count {
            put(w, i, 2);
        }
        request(w, 1);
        if count == 9 {
            step(w);
            check(w, 0);
            assert!((1..=9).all(|i| at(w, i) == 2));
            put(w, 9, 0);
        }
        settle(w);
        check(w, 1);
        assert!((2..=count.min(8) + 1).all(|i| at(w, i) == 2));
    }
    let mut app = fixture(Pushing);
    let w = app.world_mut();
    put(w, 1, 27);
    request(w, 4);
    step(w);
    assert!(active(w).is_none());
    assert_eq!(at(w, 1), 27);
    put(w, 1, 0);
    put(w, 2, 19);
    put(w, 3, 27);
    settle(w);
    check(w, 2);
    assert_eq!(at(w, 3), 27);
    put(w, 3, 0);
    settle(w);
    check(w, 4);
}

#[test]
fn piston_pull_modes_and_strict_retry() {
    for (mode, count, pulled) in [
        (Pushing, 2, 0),
        (Pulling, 1, 1),
        (StrictPulling, 1, 2),
        (StrictPulling, 2, 2),
        (StrictPulling, 3, 2),
    ] {
        let mut app = fixture(mode);
        let w = app.world_mut();
        request(w, 3);
        settle(w);
        for i in 1..=count {
            put(w, 3 + i, 2);
        }
        request(w, 0);
        if count < pulled {
            step(w);
            assert!(active(w).is_none());
            check(w, 3);
            put(w, 5, 2);
        }
        settle(w);
        check(w, 0);
        for i in 1..=count.max(pulled) {
            assert_eq!(at(w, i), if i <= pulled { 2 } else { 0 });
            assert_eq!(at(w, 3 + i), if i <= pulled { 0 } else { 2 });
        }
    }
}

#[test]
fn piston_shaft_tracks_travel_and_latest_target_waits_for_next_period() {
    let mut app = fixture(Pushing);
    let w = app.world_mut();
    let chunk = w
        .resource_mut::<Terrain>()
        .chunks
        .remove(&IVec2::ONE)
        .unwrap();
    request(w, 8);
    step(w);
    assert!(active(w).is_none());
    w.resource_mut::<Terrain>().chunks.insert(IVec2::ONE, chunk);
    step(w);
    assert_eq!(active(w).unwrap().blocks.len(), 1);
    let advance_four = |w: &mut World| {
        for _ in 0..4 {
            let revision = w.resource::<State>().revision;
            step(w);
            assert!(w.resource::<State>().revision > revision);
        }
    };
    advance_four(w);
    let set = active(w).unwrap();
    assert_eq!(set.blocks.len(), 3);
    assert!(
        set.blocks[1..]
            .iter()
            .all(|b| piston::head_is_shaft(b.value))
    );
    request(w, 6);
    request(w, 0);
    settle(w);
    check(w, 8);
    step(w);
    assert_eq!(active(w).unwrap().blocks.len(), 8);
    advance_four(w);
    assert_eq!(active(w).unwrap().blocks.len(), 6);
    request(w, 2);
    settle(w);
    check(w, 0);
    settle(w);
    check(w, 2);
}

#[test]
fn piston_opposing_sets_stop_without_overlapping() {
    let mut app = fixture(Pushing);
    let w = app.world_mut();
    put(w, 7, config(Pushing, 3));
    request(w, 8);
    w.resource_mut::<circuits::Runtime>()
        .piston_requests
        .insert((BASE + IVec3::X * 7).to_array(), 8);
    step(w);
    assert_eq!(w.resource::<Registry>().active.len(), 2);
    settle(w);
    check(w, 3);
    assert_eq!(
        extension_length(w.resource::<Terrain>(), BASE + IVec3::X * 7, 3),
        3
    );
}

#[test]
fn piston_breaking_any_part_drops_one_configured_base() {
    for i in [0, 2, 4] {
        let mut app = fixture(Pulling);
        let w = app.world_mut();
        request(w, 4);
        settle(w);
        w.run_system_cached_with(terrain_changes::destroy_cell, (BASE + IVec3::X * i, 0, 0))
            .unwrap();
        terrain_changes::publish_shapes(w, false).unwrap();
        assert!((0..=4).all(|j| at(w, j) == 0));
        let drops: Vec<_> = w
            .query::<&items::DroppedItem>()
            .iter(w)
            .map(|d| (d.state.value, d.state.count))
            .collect();
        assert_eq!(drops, [(config(Pulling, 0), 1)]);
    }
}

#[test]
fn piston_base_removal_and_chunk_eviction_land_payload_once() {
    for remove in [false, true] {
        let mut app = fixture(Pushing);
        let w = app.world_mut();
        put(w, 1, 2);
        request(w, 8);
        for _ in 0..5 {
            step(w);
        }
        if remove {
            terrain_changes::edit(w, BASE, 0, false, &mut None);
            assert!((0..=2).all(|i| at(w, i) == 0));
        } else {
            let retained = w
                .resource::<Terrain>()
                .chunks
                .keys()
                .filter(|&&k| k != IVec2::ONE)
                .map(IVec2::to_array)
                .collect();
            stop_unloading(w, &retained, false).unwrap();
            check(w, 2);
        }
        assert!(active(w).is_none());
        assert_eq!(at(w, 3), 2);
        assert!((4..=9).all(|i| at(w, i) == 0));
    }
}

#[test]
fn piston_mobility_is_independent_of_blocking() {
    use Mobility::*;
    for id in [
        27,
        45,
        64,
        65,
        216,
        238,
        131,
        132,
        244,
        127,
        126,
        226,
        229,
        56,
        83,
        186,
        188,
        piston::with_extended(237, true),
    ] {
        assert_eq!(mobility(id, 80, 1), Immovable);
    }
    for id in [59, 213, 98, 211, 142] {
        assert_eq!(mobility(id, 80, 0), MovableEnd);
        assert_eq!(mobility(id, 80, 1), Immovable);
    }
    assert_eq!(mobility(227, 80, 1), Movable);
    assert_eq!(mobility(237, 80, 1), Movable);
    assert_eq!(mobility(1, 1, 1), Immovable);
    assert_eq!(mobility(1, 2, 1), Movable);
    assert!(!is_blocking(19));
    assert!(is_blocking(27));
}

#[test]
fn piston_circuit_drives_a_static_world_only_on_period_boundaries() {
    let mut app = fixture(Pushing);
    let w = app.world_mut();
    put(w, -1, electricity::set_voltage(138, 10));
    w.resource_mut::<Terrain>()
        .edit(BASE - IVec3::X - IVec3::Y, 2);
    for i in 1..=64 {
        let mut frame = w.resource_mut::<Frame>();
        frame.dt = 0.0625;
        frame.tick = i;
        frame.game_time = i as f64 * 0.0625;
        frame.age = frame.game_time;
        if i == 20 {
            let value = at(w, 0);
            let mut settings = piston::settings(value);
            settings.max_extension = 1;
            terrain_changes::edit(
                w,
                BASE,
                piston::with_settings(value, settings),
                false,
                &mut None,
            );
        }
        if i == 44 {
            terrain_changes::edit(w, BASE - IVec3::X, 0, false, &mut None);
        }
        run_action(w, false).unwrap();
        circuits::run_frame(w, false).unwrap();
        run_pistons(w, false).unwrap();
        match i {
            1 => assert!(active(w).is_none()),
            2 => assert!(active(w).is_some()),
            19 => check(w, 3),
            43 => check(w, 1),
            64 => check(w, 0),
            _ => {}
        }
    }
}

#[test]
fn piston_full_payload_round_trips_at_configured_limit() {
    let mut app = fixture(StrictPulling);
    let w = app.world_mut();
    put(
        w,
        0,
        piston::with_settings(
            config(StrictPulling, 1),
            piston::PistonSettings {
                max_extension: 8,
                pull_count: 8,
                speed: 3,
            },
        ),
    );
    for i in 1..=8 {
        put(w, i, 2);
    }
    request(w, 8);
    settle(w);
    check(w, 8);
    assert!((9..=16).all(|i| at(w, i) == 2));
    request(w, 0);
    settle(w);
    check(w, 0);
    assert!((1..=8).all(|i| at(w, i) == 2));
    assert!((9..=16).all(|i| at(w, i) == 0));
    put(w, 0, piston::with_face(BLOCK_ID, 1));
    request(w, 8);
    settle(w);
    check(w, 1);
}

#[test]
fn piston_reload_rebuilds_input_and_lands_payload() {
    use crate::authority::{Config, Core};
    let dir = tempfile::tempdir().unwrap();
    let open = || {
        Core::open(
            Config {
                natural_spawning: false,
                seed: 42,
                flat: true,
                survival: true,
                save: dir.path().join("world.server.json"),
                source: None,
            },
            Catalog::load(std::path::Path::new("assets")).unwrap(),
        )
        .unwrap()
    };
    let mut core = open();
    for x in -1..=1 {
        for z in -1..=1 {
            core.simulation.terrain_mut().ensure(IVec2::new(x, z));
        }
    }
    let w = &mut core.simulation.world;
    put(w, 0, config(Pushing, 1));
    put(w, 1, 2);
    put(w, -1, electricity::set_voltage(138, 10));
    w.resource_mut::<Terrain>()
        .edit(BASE - IVec3::X - IVec3::Y, 2);
    request(w, 6);
    for _ in 0..5 {
        step(w);
    }
    let saved = active(w).unwrap().clone();
    assert!(saved.blocks.len() > 2);
    core.save().unwrap();
    for (obstacle, length) in [(None, 6), (Some(5), 3), (Some(0), 2)] {
        let mut restored = open();
        let w = &mut restored.simulation.world;
        let set = active(w).unwrap();
        assert_eq!(set.blocks, saved.blocks);
        assert_eq!(set.position, saved.position);
        assert_eq!(set.kind, saved.kind);
        if let Some(i) = obstacle {
            put(w, i, if i == 0 { 0 } else { 27 });
        }
        step(w);
        circuits::run_frame(w, false).unwrap();
        if obstacle == Some(0) {
            assert!(active(w).is_none());
            assert!((0..=length).all(|i| at(w, i) == 0));
        } else {
            assert_eq!(
                w.resource::<circuits::Runtime>().piston_requests[&BASE.to_array()],
                3
            );
            settle(w);
            check(w, length);
        }
        assert_eq!(at(w, length + 1), 2);
    }
}

#[test]
fn switched_analog_gate_drives_display_and_loaded_pull_piston_through_delay() {
    let mut app = fixture(StrictPulling);
    let w = app.world_mut();
    let gate = BASE + 3 * IVec3::Z;
    let switch = gate - IVec3::X;
    let display = BASE + IVec3::Z - IVec3::X;
    let lever = |on| electricity::set_data(141, 8 + u32::from(on));
    let mut tr = w.resource_mut::<Terrain>();
    for (p, value) in [
        (switch, lever(false)),
        (gate, electricity::set_data(137, 16)),
        (gate + IVec3::X, electricity::set_voltage(138, 10)),
        (gate - IVec3::Z, electricity::set_data(224, 16 | (19 << 5))),
        (BASE + IVec3::Z, electricity::set_data(133, 16)),
        (display, electricity::set_data(182, 4 | (3 << 3))),
    ] {
        tr.edit(p - IVec3::Y, 3);
        tr.edit(p, value);
    }
    put(w, 1, 3);
    put(w, 2, 4);
    let advance = |w: &mut World, frames| {
        for _ in 0..frames {
            let mut frame = w.resource_mut::<Frame>();
            frame.dt = 0.0625;
            frame.tick += 1;
            frame.game_time += 0.0625;
            frame.age = frame.game_time;
            run_action(w, false).unwrap();
            circuits::run_frame(w, false).unwrap();
            run_pistons(w, false).unwrap();
        }
    };
    let read = |w: &World| w.resource::<Terrain>().value(display) >> 20 & 15;
    advance(w, 8);
    check(w, 0);
    terrain_changes::edit(w, switch, lever(true), false, &mut None);
    advance(w, 2);
    assert_eq!(read(w), 0);
    advance(w, 24);
    assert_eq!(read(w), 10);
    check(w, 3);
    assert_eq!((at(w, 4), at(w, 5)), (3, 4));
    terrain_changes::edit(w, switch, lever(false), false, &mut None);
    advance(w, 26);
    assert_eq!(read(w), 0);
    check(w, 0);
    assert_eq!((at(w, 1), at(w, 2)), (3, 4));
}
