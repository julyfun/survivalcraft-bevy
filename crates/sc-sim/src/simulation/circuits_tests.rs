use super::*;
use sc_electric::electricity::World as _;
use std::io::Read;

fn terrain(values: &[u32]) -> Terrain {
    let mut terrain = Terrain::new(42, true);
    terrain
        .chunks
        .insert(IVec2::ZERO, sc_world::terrain::Chunk::empty());
    for (x, &value) in values.iter().enumerate() {
        terrain.edit(IVec3::new(x as i32, 65, 0), value);
    }
    terrain
}
fn authority(preindexed: bool) -> AuthorityWorld {
    let mut app = App::new();
    configure(&mut app);
    app.insert_resource(Terrain::new(0, true));
    if preindexed {
        app.world_mut()
            .resource_mut::<Runtime>()
            .chunks
            .insert([0, 0]);
    }
    AuthorityWorld {
        world: std::mem::take(app.world_mut()),
    }
}
#[derive(Default)]
struct Scalar {
    terrain: Option<Terrain>,
    notifications: kernel::Notifications,
    writes: Vec<kernel::Write>,
}
impl sc_electric::electricity::World for Scalar {
    fn value(&self, cell: kernel::Point) -> u32 {
        TerrainView(self.terrain.as_ref().unwrap()).read(cell)
    }
    fn loaded(&self, cell: kernel::Point) -> bool {
        TerrainView(self.terrain.as_ref().unwrap()).is_loaded(cell)
    }
    fn change(&mut self, cell: kernel::Point, value: u32) {
        self.writes.push(kernel::Write { cell, value });
        if self.value(cell) != value {
            self.terrain
                .as_mut()
                .unwrap()
                .edit(IVec3::from_array(cell), value);
            self.notifications.notify(cell, true);
        }
    }
}
fn apply(authority: &mut AuthorityWorld, write: kernel::Write) {
    if TerrainView(authority.terrain()).read(write.cell) != write.value {
        authority
            .terrain_mut()
            .edit(IVec3::from_array(write.cell), write.value);
        authority.circuit_modified(write.cell);
    }
}
fn run(authority: &mut AuthorityWorld, dt: f32) -> (Vec<kernel::Write>, bool) {
    let mut begin = Some(dt);
    let mut writes = Vec::new();
    loop {
        match authority.circuit_step(begin.take()).unwrap() {
            Signal::Write(write) => {
                writes.push(write);
                apply(authority, write);
            }
            Signal::Complete { save } => return (writes, save),
        }
        assert!(writes.len() < 1000, "Circuit did not finish its frame");
    }
}
fn reference() -> serde_json::Value {
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("../../../../tests/fixtures/electricity24/reference.json.gz")[..],
    )
    .read_to_end(&mut bytes)
    .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}
fn compare(actual: &kernel::State, expected: &kernel::State) {
    assert_eq!(
        (
            actual.step,
            actual.frame_start,
            actual.remaining.to_bits(),
            actual.simulated
        ),
        (
            expected.step,
            expected.frame_start,
            expected.remaining.to_bits(),
            expected.simulated
        )
    );
    assert_eq!(actual.by_face, expected.by_face);
    assert_eq!(
        format!("{:?}", actual.nodes),
        format!("{:?}", expected.nodes)
    );
    assert_eq!(actual.persistent.active(), expected.persistent.active());
    assert_eq!(
        actual
            .persistent
            .all()
            .iter()
            .map(|(p, v)| (*p, v.to_bits()))
            .collect::<Vec<_>>(),
        expected
            .persistent
            .all()
            .iter()
            .map(|(p, v)| (*p, v.to_bits()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn piston_requests_follow_index_edits_and_unload() {
    use sc_electric::piston;
    let mut authority = authority(false);
    let cell = [0, 65, 0];
    let source = [1, 65, 0];
    authority.set_terrain(terrain(&[piston::BLOCK_ID, 138]));
    let edit = |authority: &mut AuthorityWorld, point, value| {
        authority
            .terrain_mut()
            .edit(IVec3::from_array(point), value);
        notify_terrain_changed(&mut authority.world, point, value);
    };
    assert_eq!(run(&mut authority, 0.05), (vec![], false));
    assert_eq!(authority.circuit().piston_requests[&cell], 8);
    edit(&mut authority, source, kernel::set_voltage(138, 10));
    run(&mut authority, 0.05);
    assert_eq!(
        authority.circuit().piston_requests,
        BTreeMap::from([(cell, 3)])
    );
    authority.circuit_mut().piston_requests.clear();
    edit(&mut authority, cell, piston::with_face(piston::BLOCK_ID, 5));
    run(&mut authority, 0.05);
    assert_eq!(authority.circuit().piston_requests[&cell], 3);
    edit(&mut authority, cell, 0);
    run(&mut authority, 0.05);
    assert!(!authority.circuit().state.observes(cell));
    assert!(authority.circuit().piston_requests.is_empty());
    edit(&mut authority, cell, piston::BLOCK_ID);
    run(&mut authority, 0.05);
    assert_eq!(authority.circuit().piston_requests[&cell], 3);
    authority.discard_circuits(&BTreeSet::new());
    assert!(authority.circuit().piston_requests.is_empty());
}

#[test]
fn ecs_circuits_match_scalar_clock_topology_and_ordered_writes() {
    for trace in reference()["networks"].as_array().unwrap() {
        let initial: Vec<_> = trace["initial"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u32)
            .collect();
        for dt in [trace["dt"].as_f64().unwrap() as f32, 0.004, 0.087, 0.35] {
            let mut authority = authority(true);
            authority.set_terrain(terrain(&initial));
            let mut scalar = Scalar {
                terrain: Some(terrain(&initial)),
                ..Default::default()
            };
            let mut expected = kernel::State::default();
            for x in 0..4 {
                expected.changed([x, 65, 0]);
                authority.circuit_mut().state.changed([x, 65, 0]);
            }
            let mut evaluations = 0;
            for frame in trace["frames"].as_array().unwrap() {
                // The abstract source fixture can hide all chunks; here both runners
                // use real, loaded terrain and the same source edit sequence.
                let edit = match frame["action"].as_str() {
                    Some("switch") => {
                        let value = scalar.value([0, 65, 0]);
                        Some(([0, 65, 0], kernel::set_data(value, (value >> 14) ^ 1)))
                    }
                    Some("cut") => Some(([2, 65, 0], 0)),
                    Some("connect") => Some(([2, 65, 0], initial[1])),
                    Some("notify_chunks") => {
                        for x in 1..=2 {
                            expected.changed([x, 65, 0]);
                            authority.circuit_mut().state.changed([x, 65, 0]);
                        }
                        None
                    }
                    None => None,
                    action => panic!("Unknown action {action:?}"),
                };
                if let Some((cell, value)) = edit {
                    scalar.change(cell, value);
                    apply(&mut authority, kernel::Write { cell, value });
                }
                for (cell, reset) in scalar.notifications.drain() {
                    expected.notify(cell, reset);
                }
                scalar.writes.clear();
                expected.update(&mut scalar, dt);
                for (cell, reset) in scalar.notifications.drain() {
                    expected.notify(cell, reset);
                }
                let save = expected.persistent.take_dirty();
                let (writes, actual_save) = run(&mut authority, dt);
                assert_eq!(
                    writes, scalar.writes,
                    "{} dt={dt} frame={frame}",
                    trace["name"]
                );
                assert_eq!(actual_save, save);
                compare(&authority.circuit().state, &expected);
                evaluations += expected.simulated as u64;
                assert_eq!(authority.circuit().evaluated, evaluations);
                assert!(!authority.circuit().detached);
                for x in 0..4 {
                    assert_eq!(
                        TerrainView(authority.terrain()).read([x, 65, 0]),
                        scalar.value([x, 65, 0])
                    );
                }
            }
        }
    }
}

#[test]
fn ecs_circuits_preserve_deferred_notifications_and_resume_guards() {
    let mut authority = authority(true);
    authority.set_terrain(terrain(&[131213, 262277, 262277, 65675]));
    for x in 0..4 {
        authority.circuit_mut().state.changed([x, 65, 0]);
    }
    let mut first = None;
    for _ in 0..20 {
        if let Signal::Write(write) = authority.circuit_step(Some(0.1)).unwrap() {
            first = Some(write);
            break;
        }
    }
    let write = first.expect("Powered lamp must yield a terrain write");
    assert!(authority.circuit().detached);
    let step = authority.circuit().state.step;
    assert!(authority.circuit_step(Some(0.01)).is_err());
    assert_eq!(authority.circuit().state.step, step);
    apply(&mut authority, write);
    authority.terrain_mut().edit(IVec3::new(0, 65, 0), 0);
    authority.circuit_modified([0, 65, 0]);
    assert!(authority.circuit().state.observes([0, 65, 0]));
    let entries = authority.world.resource_mut::<Inbox>().0.drain();
    assert!(entries.contains(&([0, 65, 0], true)));
    for (cell, reset) in entries {
        authority
            .world
            .resource_mut::<Inbox>()
            .0
            .notify(cell, reset);
    }
    while let Signal::Write(write) = authority.circuit_step(None).unwrap() {
        apply(&mut authority, write);
    }
    // Native callbacks were merged only after the complete frame, never midtick.
    assert!(authority.circuit().state.observes([0, 65, 0]));
    run(&mut authority, 0.1);
    assert!(!authority.circuit().state.observes([0, 65, 0]));
    assert!(authority.circuit_step(None).is_err());
}

#[test]
fn ecs_circuits_index_once_and_do_no_evaluation_for_quiet_networks() {
    let mut authority = authority(false);
    authority.set_terrain(terrain(&[131213, 262277, 262277, 65675]));
    for _ in 0..100 {
        run(&mut authority, 0.1);
    }
    let indexed = authority.circuit().indexed_cells;
    let evaluated = authority.circuit().evaluated;
    let step = authority.circuit().state.step;
    assert!(indexed > 0 && evaluated > 0);
    for _ in 0..100 {
        run(&mut authority, 0.1);
    }
    assert_eq!(authority.circuit().indexed_cells, indexed);
    assert_eq!(authority.circuit().evaluated, evaluated);
    assert!(authority.circuit().state.step > step);
    authority.terrain_mut().chunks.remove(&IVec2::ZERO);
    authority.discard_circuits(&BTreeSet::new());
    run(&mut authority, 0.1);
    assert!(authority.circuit().state.nodes.is_empty());
    authority
        .terrain_mut()
        .chunks
        .insert(IVec2::ZERO, sc_world::terrain::Chunk::empty());
    authority.terrain_mut().edit(IVec3::new(0, 65, 0), 131213);
    run(&mut authority, 0.1);
    assert_eq!(authority.circuit().indexed_cells, indexed * 2);
    assert!(authority.circuit().state.observes([0, 65, 0]));
}

#[test]
fn ecs_circuits_reject_invalid_delta_without_indexing_or_advancing() {
    let mut authority = authority(false);
    authority.set_terrain(terrain(&[131213]));
    for dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.01] {
        assert!(authority.circuit_step(Some(dt)).is_err());
        assert_eq!(authority.circuit().indexed_cells, 0);
        assert_eq!(authority.circuit().state.step, 0);
        assert!(!authority.circuit().detached);
    }
    assert_eq!(run(&mut authority, 0.).0.len(), 0);
}

#[test]
fn circuit_notifications_keep_first_order_and_last_reset_flag() {
    let mut notifications = kernel::Notifications::default();
    notifications.notify([2, 65, 0], true);
    notifications.notify([1, 65, 0], false);
    notifications.notify([2, 65, 0], false);
    notifications.notify([1, 65, 0], true);
    assert_eq!(
        notifications.drain(),
        vec![([2, 65, 0], false), ([1, 65, 0], true)]
    );
    notifications.notify([2, 65, 0], true);
    assert_eq!(notifications.drain(), vec![([2, 65, 0], true)]);
}

#[test]
fn dispenser_consumes_one_item_per_rising_edge_and_obeys_mode() {
    let (mut app, _) = crate::simulation::tests::fixture();
    let w = app.world_mut();
    let cell = IVec3::new(4, 65, 4);
    let lever = cell - IVec3::X;
    w.resource_mut::<Terrain>().edit(cell, 216);
    let mut chest = stores::ensure_chest(w, cell, 42).unwrap();
    assert_eq!(chest.slots.len(), 8);
    assert!(chest.add(7, 116, 1));
    let run = |w: &mut World, on| {
        terrain_changes::edit(
            w,
            lever,
            kernel::set_data(141, 8 + u32::from(on)),
            false,
            &mut None,
        );
        run_frame(w, false).unwrap();
        run_frame(w, false).unwrap();
    };
    run(w, false);
    run(w, true);
    assert_eq!(stores::ensure_chest(w, cell, 42).unwrap().slot(7).count, 0);
    assert_eq!(w.query::<&items::DroppedItem>().iter(w).count(), 1);
    run(w, false);
    terrain_changes::edit(w, cell, 216 | (8 << 14), false, &mut None);
    assert!(stores::ensure_chest(w, cell, 42).unwrap().add(0, 2, 3));
    run(w, true);
    assert_eq!(stores::ensure_chest(w, cell, 42).unwrap().slot(0).count, 2);
    assert_eq!(flight::projectiles(w).next().unwrap().value, 2);
}

#[test]
fn pressure_plate_drives_display_until_the_player_steps_off() {
    let (mut app, actor) = crate::simulation::tests::fixture();
    let w = app.world_mut();
    let player = entities::spawn_player(w, actor, true).unwrap();
    let display = IVec3::new(1, 65, 0);
    w.resource_mut::<Terrain>()
        .edit(IVec3::new(0, 65, 0), kernel::set_data(144, 8));
    w.resource_mut::<Terrain>()
        .edit(display, kernel::set_data(182, 4));
    for _ in 0..4 {
        run_frame(w, false).unwrap();
    }
    assert_eq!(w.resource::<Terrain>().value(display) >> 20 & 15, 12);
    w.get_mut::<PhysicalBody>(player).unwrap().body.position[0] += 3.;
    for _ in 0..10 {
        run_frame(w, false).unwrap();
    }
    assert_eq!(w.resource::<Terrain>().value(display) >> 20 & 15, 0);
}
