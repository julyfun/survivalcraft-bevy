use super::*;
use sc_world::spread::Spread;

fn grave_world(path: &std::path::Path) -> crate::authority::Core {
    crate::authority::Core::open(
        crate::authority::Config {
            natural_spawning: false,
            seed: 49,
            flat: true,
            survival: true,
            save: path.join("graves.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap()
}

#[test]
fn grave_exposure_chains_once_across_chunks_and_survives_reload() {
    for exposed in [0, 18 | (3 << 14)] {
        let dir = tempfile::tempdir().unwrap();
        let mut core = grave_world(dir.path());
        let first = IVec3::new(15, 90, 4);
        let second = first + IVec3::X;
        let cover = first + IVec3::Y;
        core.edit(cover, 2);
        core.edit(first, 190);
        core.edit(second, 190);
        core.edit(cover, 3);
        assert_eq!(core.simulation.terrain().get(first), 190);
        assert_eq!(core.simulation.terrain().get(second), 190);
        assert_eq!(core.simulation.pickable_count(), 0);

        core.save().unwrap();
        drop(core);
        let mut core = grave_world(dir.path());
        core.simulation
            .terrain_mut()
            .ensure(sc_world::terrain::key(first));
        assert_eq!(core.simulation.terrain().get(first), 190);
        core.edit(cover, exposed);
        assert_eq!(core.simulation_error, None);
        assert_eq!(core.simulation.terrain().get(first), 0);
        assert_eq!(core.simulation.terrain().get(second), 0);
        // Seed 49 hits both draws. Each cell has its own item and XP counts.
        assert_eq!(core.simulation.pickable_count(), 13);
        for (cell, variant, count, xp) in [(first, 6, 3, 6), (second, 7, 1, 3)] {
            let mut totals = (0, 0);
            for item in core.simulation.pickables() {
                let pos = Vec3::from_array(item.position);
                if pos.floor().as_ivec3() != cell {
                    continue;
                }
                assert_eq!(item.velocity, [0.; 3]);
                assert_eq!(item.count, 1);
                assert!((0.1..=0.4).contains(&pos.distance(cell.as_vec3() + Vec3::splat(0.5))));
                if item.value == 248 {
                    totals.1 += 1;
                } else {
                    assert_eq!(item.value, 173 | (variant << 14));
                    totals.0 += 1;
                }
            }
            assert_eq!(totals, (count, xp));
        }
        core.save().unwrap();
        drop(core);
        let mut restored = grave_world(dir.path());
        for cell in [first, second] {
            restored.simulation
                .terrain_mut()
                .ensure(sc_world::terrain::key(cell));
            assert_eq!(restored.simulation.terrain().get(cell), 0);
            restored.edit(cell - IVec3::Y, 2);
            restored.edit(cell - IVec3::Y, 0);
        }
        // The third draw misses. Resetting the stream or drawing twice would hit.
        let third = first + 4 * IVec3::Z;
        restored.edit(third, 190);
        for side in [IVec3::Y, IVec3::Z] {
            restored.edit(third + side, 2);
            restored.edit(third + side, 0);
        }
        assert_eq!(restored.simulation.terrain().get(third), 0);
        assert_eq!(restored.simulation_error, None);
        assert_eq!(restored.simulation.pickable_count(), 13);
    }
}

#[test]
fn placed_gravestone_only_drops_itself() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = grave_world(dir.path());
    let cell = IVec3::new(4, 90, 4);
    let value = 189 | (11 << 14);
    core.edit(cell - IVec3::Y, 2);
    core.edit(cell, value);
    assert_eq!(core.simulation.terrain().get(cell - 2 * IVec3::Y), 0);
    core.destroy(cell, 0);
    core.edit(cell - IVec3::Y, 0);
    assert_eq!(core.simulation_error, None);
    assert_eq!(core.simulation.pickable_count(), 1);
    assert_eq!(core.simulation.pickables().next().unwrap().value, value);
}

fn drain(spread: &mut Spread, trace: &mut Vec<serde_json::Value>) -> Vec<IVec3> {
    let writes = spread.take_writes();
    let magma = spread.take_added_magma();
    let drops = std::mem::take(&mut spread.drops);
    let debris: Vec<_> = std::mem::take(&mut spread.debris)
        .into_iter()
        .map(|d| (d.value, d.position, d.strength))
        .collect();
    trace.push(
        serde_json::json!({"writes": writes, "magma": magma, "drops": drops, "debris": debris}),
    );
    writes.into_iter().map(IVec3::from_array).collect()
}
// Independent copy of the removed native traversal, preserving each flush boundary.
fn source_support(
    world: &mut Terrain,
    catalog: &Catalog,
    spread: &mut sc_world::spread::Spread,
    p: IVec3,
    trace: &mut Vec<serde_json::Value>,
) {
    use std::collections::VecDeque;
    const NEIGHBORS: [IVec3; 6] = [
        IVec3::Z,
        IVec3::X,
        IVec3::NEG_Z,
        IVec3::NEG_X,
        IVec3::Y,
        IVec3::NEG_Y,
    ];
    let mut pending: VecDeque<_> = std::iter::once((p, false))
        .chain(NEIGHBORS.map(|d| (p + d, true)))
        .collect();
    while let Some((cell, neighbor_changed)) = pending.pop_front() {
        let value = world.value(cell);
        if let Some(direction) = sc_world::shapes::stair_direction(value) {
            let next = sc_world::shapes::corner(
                value,
                world.value(cell + direction),
                world.value(cell - direction),
            );
            if next != value {
                world.ensure(sc_world::terrain::key(cell));
                spread.change(world, cell, next);
                drain(spread, trace);
                pending.extend(NEIGHBORS.map(|d| (cell + d, true)));
            }
        } else if neighbor_changed && source_electric(world, catalog, spread, cell, value) {
            for changed in drain(spread, trace) {
                pending.extend(NEIGHBORS.map(|d| (changed + d, true)));
            }
        } else if neighbor_changed && let Some(face) = sc_world::shapes::torch::support_face(value) {
            let support = world.value(cell - NEIGHBORS[face]);
            if !sc_world::thermal::properties(support).collidable {
                spread.destroy(world, catalog, cell, 0);
                for changed in drain(spread, trace) {
                    pending.extend(NEIGHBORS.map(|d| (changed + d, true)));
                }
            }
        } else if let Some(no_drop) = sc_world::block_updates::unsupported(world, cell, value) {
            if no_drop {
                spread.destroy_no_drop(world, cell);
            } else {
                spread.destroy(world, catalog, cell, 0);
            }
            for changed in drain(spread, trace) {
                pending.extend(NEIGHBORS.map(|d| (changed + d, true)));
            }
        } else if neighbor_changed && sc_world::locomotion_state::is_ladder(value) {
            let face = (value >> 14 & 3) as usize;
            let support = world.value(cell - NEIGHBORS[face]);
            if sc_world::shapes::ladders::face_transparent(support, face).unwrap_or(true) {
                spread.destroy(world, catalog, cell, 0);
                for changed in drain(spread, trace) {
                    pending.extend(NEIGHBORS.map(|d| (changed + d, true)));
                }
            }
        }
    }
}
fn source_electric(
    world: &mut Terrain,
    catalog: &Catalog,
    spread: &mut sc_world::spread::Spread,
    cell: IVec3,
    value: u32,
) -> bool {
    const NORMALS: [IVec3; 6] = [
        IVec3::Z,
        IVec3::X,
        IVec3::NEG_Z,
        IVec3::NEG_X,
        IVec3::Y,
        IVec3::NEG_Y,
    ];
    let valid = |face: usize| {
        let p = cell - NORMALS[face];
        let support = world.value(p);
        supported_by(value, support, face, (0..256).contains(&p.y))
    };
    let next = match value & 1023 {
        133 => {
            let old = value >> 14 & 63;
            let mut mask = old;
            for face in 0..6 {
                if mask & (1 << face) != 0 && !valid(face) {
                    mask &= !(1 << face)
                }
            }
            if old == mask {
                return false;
            }
            if mask == 0 {
                0
            } else {
                electricity::set_data(value, ((value >> 14) & !63) | mask)
            }
        }
        id if matches!(id, 138 | 139 | 141 | 142)
            || sc_electric::logic_gates::supported(value)
            || sc_electric::delay_gates::supported(value)
            || sc_electric::stateful_electric::supported(value)
            || sc_electric::signal_converter::supported(value) =>
        {
            let face = electricity::mounted_face(value) as usize;
            if face > 5 || valid(face) {
                return false;
            }
            0
        }
        _ => return false,
    };
    spread.destroy(world, catalog, cell, next);
    true
}

fn scene() -> (Terrain, Catalog) {
    let (mut app, _) = crate::simulation::tests::fixture();
    (
        app.world_mut().remove_resource::<Terrain>().unwrap(),
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
}
fn run(ecs: &mut AuthorityWorld, handle: Handle, trace: &mut Vec<serde_json::Value>) {
    let mut completed = None;
    while let Signal::Flush = ecs.support(handle, completed.take()).unwrap() {
        completed = Some(drain(&mut ecs.spread_state_mut(), trace));
    }
}
fn setup(world: &mut Terrain, case: u32) -> IVec3 {
    let p = IVec3::new(
        if case == 5 { 15 } else { 0 },
        90,
        if case == 5 { 15 } else { 0 },
    );
    match case {
        0 | 5 => {
            for y in 1..=20 {
                world.edit(p + IVec3::Y * y, 127);
            }
        }
        1 => {
            for y in -8..=0 {
                world.edit(p + IVec3::new(0, y, -1), 197);
            }
        }
        2 => {
            world.edit(p + IVec3::Z, 31);
            world.edit(p + IVec3::X, 59 | (1 << 14));
        }
        3 => {
            world.edit(p + IVec3::Y, 133 | (63 << 14));
            world.edit(p + IVec3::Y + IVec3::X, 3);
            world.edit(p + IVec3::X, 139 | (4 << 14));
            world.edit(p + IVec3::Z, 141);
        }
        _ => {
            let stairs = (1u32..1024)
                .find(|&id| sc_world::shapes::stair_direction(id).is_some())
                .unwrap();
            world.edit(p, stairs | ((case % 4) << 14));
            for (face, d) in NEIGHBORS[..4].iter().enumerate() {
                world.edit(p + *d, stairs | (((case + face as u32 + 1) % 4) << 14));
            }
        }
    }
    p
}

#[test]
fn ecs_support_matches_native_flush_order_drops_rng_and_cross_chunk_cascades() {
    for case in 0..12 {
        let (mut terrain, catalog) = scene();
        let p = setup(&mut terrain, case);
        let (mut reference, _) = scene();
        assert_eq!(setup(&mut reference, case), p);
        let mut old_spread = Spread::default();
        let mut trace = Vec::new();
        let mut old_trace = Vec::new();
        source_support(&mut reference, &catalog, &mut old_spread, p, &mut old_trace);
        let mut ecs = AuthorityWorld::new().unwrap();
        ecs.set_catalog(catalog);
        ecs.set_terrain(terrain);
        let handle = ecs.begin_support(p);
        run(&mut ecs, handle, &mut trace);
        assert_eq!(trace, old_trace, "case {case}");
        assert_eq!(
            serde_json::to_value(ecs.spread_state()).unwrap(),
            serde_json::to_value(&old_spread).unwrap()
        );
        for x in -3..=4 {
            for y in -10..=25 {
                for z in -3..=4 {
                    let q = p + IVec3::new(x, y, z);
                    assert_eq!(
                        ecs.terrain().value(q),
                        reference.value(q),
                        "case {case} cell {q:?}"
                    );
                }
            }
        }
        assert!(ecs.world.query::<&Job>().iter(&ecs.world).next().is_none());
        if case == 0 || case == 5 {
            assert_eq!(trace.len(), 20);
        }
    }
}

#[test]
fn support_jobs_observe_synchronous_observers_and_keep_nested_traversals_separate() {
    let (mut terrain, catalog) = scene();
    let p = IVec3::new(0, 90, 0);
    let q = IVec3::new(7, 90, 0);
    for point in [p, q] {
        for y in 1..=3 {
            terrain.edit(point + IVec3::Y * y, 127);
        }
    }
    let mut ecs = AuthorityWorld::new().unwrap();
    ecs.set_catalog(catalog);
    ecs.set_terrain(terrain);
    let outer = ecs.begin_support(p);
    assert_eq!(ecs.support(outer, None).unwrap(), Signal::Flush);
    let before = serde_json::to_value(ecs.spread_state()).unwrap();
    assert!(ecs.support(outer, None).is_err());
    assert_eq!(serde_json::to_value(ecs.spread_state()).unwrap(), before);
    let mut trace = Vec::new();
    let completed = drain(&mut ecs.spread_state_mut(), &mut trace);
    // A synchronous observer changes the next block before traversal resumes.
    ecs.terrain_mut().edit(p + IVec3::Y * 2, 7);
    let inner = ecs.begin_support(q);
    run(&mut ecs, inner, &mut trace);
    assert!(ecs.world.get::<Job>(outer.0).is_some());
    let next = ecs.support(outer, Some(completed)).unwrap();
    assert_eq!(next, Signal::Complete);
    assert_eq!(ecs.terrain().get(p + IVec3::Y * 3), 127);
    assert_eq!(ecs.terrain().get(q + IVec3::Y * 3), 0);
    assert!(ecs.world.query::<&Job>().iter(&ecs.world).next().is_none());
}

#[test]
fn block_reactions_keep_priority_reentrancy_deduplication_and_fresh_heat_reads() {
    let (terrain, _) = scene();
    let mut ecs = AuthorityWorld::new().unwrap();
    ecs.set_terrain(terrain);
    assert!(!ecs.begin_block_updates());
    let p = IVec3::new(0, 90, 0);
    let lava = p + IVec3::X * 4;
    ecs.terrain_mut().edit(lava, 92);
    ecs.changed_block(p.to_array());
    ecs.changed_block(p.to_array());
    ecs.added_magma([lava.to_array(), [20, 90, 20]]);
    assert!(ecs.begin_block_updates());
    assert!(!ecs.begin_block_updates());
    let Reaction::Magma(cells) = ecs.next_block_reaction().unwrap() else {
        panic!("Magma must precede support")
    };
    assert_eq!(cells.len(), 27);
    assert_eq!(cells[0], lava - IVec3::ONE);
    assert_eq!(cells[26], lava + IVec3::ONE);
    assert_eq!(ecs.next_block_reaction().unwrap(), Reaction::Support(p));
    ecs.changed_block(p.to_array());
    ecs.changed_block(p.to_array());
    ecs.terrain_mut().edit(p + IVec3::X, 92);
    assert_eq!(ecs.next_block_reaction().unwrap(), Reaction::Magma(vec![p]));
    ecs.terrain_mut().edit(p + IVec3::Y, 92);
    ecs.added_magma([(p + IVec3::Y).to_array()]);
    assert_eq!(ecs.next_block_reaction().unwrap(), Reaction::Magma(vec![p]));
    let Reaction::Magma(cells) = ecs.next_block_reaction().unwrap() else {
        panic!("Queued magma must follow completed heat checks")
    };
    assert_eq!(cells.len(), 27);
    ecs.terrain_mut().edit(p + IVec3::X, 0);
    ecs.terrain_mut().edit(p + IVec3::Y, 0);
    assert_eq!(ecs.next_block_reaction().unwrap(), Reaction::Support(p));
    assert_eq!(ecs.next_block_reaction().unwrap(), Reaction::Complete);
    assert!(ecs.block_updates().is_empty());
    assert!(!ecs.begin_block_updates());
}
