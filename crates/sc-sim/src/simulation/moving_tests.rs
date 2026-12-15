use super::*;
const CELL: IVec3 = IVec3::new(4, 70, 4);
fn fixture() -> App {
    crate::simulation::tests::fixture().0
}
fn run(app: &mut App, tick: u64) {
    app.world_mut().insert_resource(Frame {
        tick,
        age: tick as f64 / sc_world::protocol::HZ,
        ..Default::default()
    });
    app.world_mut().run_schedule(MovingStep);
    assert!(app.world().resource::<Events>().error.is_none());
}
fn column(id: u64, p: IVec3) -> Set {
    Set {
        id,
        kind: Kind::LooseColumn,
        position: p.as_vec3().to_array(),
        start: p.as_vec3().to_array(),
        target: [p.x as f32, -2., p.z as f32],
        speed: 0.,
        acceleration: 10.,
        drag: 0.7,
        velocity: [0.; 3],
        blocks: vec![Block {
            offset: [0; 3],
            value: 7,
        }],
    }
}

#[test]
fn ecs_moving_column_keeps_entity_and_block_allocation_through_motion_and_retirement() {
    let mut app = fixture();
    for (dy, value) in [(0, 7), (1, 6), (2, 7)] {
        app.world_mut()
            .resource_mut::<Terrain>()
            .edit(CELL + IVec3::Y * dy, value);
    }
    app.world_mut()
        .resource_mut::<State>()
        .pending
        .insert(CELL.to_array());
    run(&mut app, 1);
    let mut query = app
        .world_mut()
        .query_filtered::<(Entity, &MovingSet), Without<Retired>>();
    let (entity, set) = query.single(app.world()).unwrap();
    let pointer = set.0.blocks.as_ptr();
    assert_eq!(set.0.blocks.len(), 3);
    assert_eq!(app.world().resource::<Terrain>().value(CELL), 0);
    let mut landed = None;
    for tick in 2..=150 {
        run(&mut app, tick);
        assert_eq!(
            app.world()
                .get::<MovingSet>(entity)
                .unwrap()
                .0
                .blocks
                .as_ptr(),
            pointer
        );
        if app.world().get::<Retired>(entity).is_some() {
            landed = Some(tick);
            break;
        }
        let terrain = app.world().resource::<Terrain>();
        assert!(
            terrain
                .moving
                .in_box(Vec3::new(3., 63., 3.), Vec3::new(6., 75., 6.))
                .next()
                .is_some()
        );
    }
    let landed = landed.unwrap();
    for (dy, value) in [(0, 7), (1, 6), (2, 7)] {
        assert_eq!(
            app.world()
                .resource::<Terrain>()
                .value(IVec3::new(4, 65 + dy, 4)),
            value
        );
    }
    assert!(app.world().resource::<Events>().save);
    assert_eq!(app.world().resource::<Events>().impacts.len(), 1);
    assert!(
        app.world()
            .resource::<Terrain>()
            .moving
            .in_box(Vec3::new(3., 63., 3.), Vec3::new(6., 75., 6.))
            .next()
            .is_none()
    );
    run(&mut app, landed + 119);
    assert!(app.world().get::<MovingSet>(entity).is_some());
    run(&mut app, landed + 120);
    assert!(app.world().get::<MovingSet>(entity).is_none());
}

#[test]
fn ecs_moving_idle_terrain_is_not_scanned_and_pending_work_has_a_fixed_budget() {
    let mut app = fixture();
    app.world_mut().resource_mut::<Terrain>().edit(CELL, 7);
    run(&mut app, 1);
    assert_eq!(app.world().resource::<Terrain>().value(CELL), 7);
    assert_eq!(app.world().resource::<State>().next, 0);
    app.world_mut()
        .resource_mut::<State>()
        .pending
        .extend((100..400).map(|x| [x, 90, 0]));
    let chunks = app.world().resource::<Terrain>().chunks.len();
    run(&mut app, 2);
    assert_eq!(app.world().resource::<State>().pending.len(), 44);
    assert_eq!(app.world().resource::<Terrain>().chunks.len(), chunks);
    assert!(!app.world().resource::<Events>().publish);
}

#[test]
fn ecs_moving_static_environment_disables_new_columns_but_advances_existing_ones() {
    let mut app = fixture();
    app.world_mut().resource_mut::<Policy>().enabled = false;
    app.world_mut().resource_mut::<Terrain>().edit(CELL, 7);
    app.world_mut()
        .resource_mut::<State>()
        .pending
        .insert(CELL.to_array());
    let moving = column(1, CELL + IVec3::X * 2);
    let entity = app.world_mut().spawn((MovingSet(moving), Order(0))).id();
    app.world_mut().resource_mut::<State>().next = 1;
    run(&mut app, 1);
    assert!(app.world().resource::<State>().pending.is_empty());
    assert_eq!(app.world().resource::<Terrain>().value(CELL), 7);
    assert!(app.world().get::<MovingSet>(entity).unwrap().0.position[1] < 70.);
}

#[test]
fn ecs_moving_unloaded_chunks_do_not_advance_generate_or_retire_their_sets() {
    let mut app = fixture();
    let set = column(1, IVec3::new(100, 70, 100));
    let before = serde_json::to_value(&set).unwrap();
    let entity = app.world_mut().spawn((MovingSet(set), Order(0))).id();
    app.world_mut().resource_mut::<State>().next = 1;
    let chunks = app.world().resource::<Terrain>().chunks.len();
    run(&mut app, 1);
    assert_eq!(
        serde_json::to_value(&app.world().get::<MovingSet>(entity).unwrap().0).unwrap(),
        before
    );
    assert_eq!(app.world().resource::<Terrain>().chunks.len(), chunks);
    assert!(app.world().get::<Retired>(entity).is_none());
    assert_eq!(app.world().resource::<State>().revision, 1);
}

#[test]
fn ecs_moving_stopped_lower_set_remains_in_the_frame_until_upper_set_lands() {
    let mut app = fixture();
    let lower = app
        .world_mut()
        .spawn((MovingSet(column(1, IVec3::new(4, 65, 4))), Order(0)))
        .id();
    let upper = app
        .world_mut()
        .spawn((MovingSet(column(2, IVec3::new(4, 66, 4))), Order(1)))
        .id();
    app.world_mut().resource_mut::<State>().next = 2;
    run(&mut app, 1);
    for (entity, y) in [(lower, 65), (upper, 66)] {
        assert!(app.world().get::<Retired>(entity).is_some());
        assert_eq!(
            app.world().resource::<Terrain>().value(IVec3::new(4, y, 4)),
            7
        );
    }
    assert_eq!(app.world().get::<Retired>(lower).unwrap().order, 0);
    assert_eq!(app.world().get::<Retired>(upper).unwrap().order, 1);
    assert_eq!(app.world().resource::<Events>().impacts.len(), 2);
}

#[test]
fn moving_chunk_index_matches_all_set_pairs_before_and_after_cross_chunk_updates() {
    let mut world = World::new();
    let mut index = Index::default();
    let mut entries = Vec::new();
    for x in (-32..=32).step_by(4) {
        for z in (-32..=32).step_by(4) {
            let entity = world.spawn_empty().id();
            let lo = Vec3::new(x as f32 - 0.25, 65., z as f32 - 0.25);
            let bounds = (lo, lo + Vec3::new(5., 3., 5.));
            index.insert(entity, bounds);
            entries.push((entity, bounds));
        }
    }
    for (entity, bounds) in &entries {
        assert_eq!(
            index.collides(Some(*entity), *bounds),
            entries
                .iter()
                .any(|(other, b)| other != entity && intersects(*bounds, *b))
        );
    }
    let moved = entries[0].0;
    let next = (Vec3::new(100., 65., 100.), Vec3::new(101., 68., 101.));
    index.insert(moved, next);
    entries[0].1 = next;
    for x in (-33..=101).step_by(3) {
        let bounds = (
            Vec3::new(x as f32, 65., -32.),
            Vec3::new(x as f32 + 1., 66., -31.),
        );
        assert_eq!(
            index.collides(None, bounds),
            entries.iter().any(|(_, b)| intersects(bounds, *b))
        );
    }
    assert!(!index.collides(Some(moved), next));
    assert!(index.collides(None, next));
}

#[test]
fn moving_adapter_preserves_resident_entities_and_storage_on_invalid_clock() {
    let mut app = fixture();
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    let chunk = std::ptr::from_ref(terrain.chunks.get(&IVec2::ZERO).unwrap());
    let set = column(1, CELL);
    let blocks = set.blocks.as_ptr();
    let mut authority = AuthorityWorld::new().unwrap();
    authority.set_terrain(terrain);
    authority.set_catalog(catalog);
    let state = moving_blocks::State {
        next: 1,
        sets: vec![set],
        ..Default::default()
    };
    let before = serde_json::to_value(&state).unwrap();
    authority.restore_moving(state).unwrap();
    let events = authority
        .moving(Context {
            frame: Frame {
                dt: f32::NAN,
                ..Default::default()
            },
            enabled: true,
        })
        .unwrap();
    assert!(events.error.is_some());
    assert_eq!(
        serde_json::to_value(authority.saved_moving()).unwrap(),
        before
    );
    assert_eq!(
        authority.moving_active().next().unwrap().blocks.as_ptr(),
        blocks
    );
    assert_eq!(
        std::ptr::from_ref(authority.terrain().chunks.get(&IVec2::ZERO).unwrap()),
        chunk
    );
    assert_eq!(
        authority
            .world
            .query::<&MovingSet>()
            .iter(&authority.world)
            .count(),
        1
    );
}

#[test]
fn resident_moving_sets_keep_entities_and_block_buffers_through_native_phases_and_receipt_expiry() {
    let mut app = fixture();
    let directory = tempfile::tempdir().unwrap();
    let mut core = crate::authority::Core::open(
        crate::authority::Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival: true,
            save: directory.path().join("resident-moving.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    *core.simulation.terrain_mut() = app.world_mut().remove_resource::<Terrain>().unwrap();
    let prepare = |core: &mut crate::authority::Core, cell: IVec3| {
        core.edit(cell - IVec3::Y, 3);
        core.edit(cell, 7);
        core.edit(cell + IVec3::Y, 6);
        core.edit(cell - IVec3::Y, 0);
    };
    prepare(&mut core, CELL);
    core.simulation.set_tick(1);
    core.update_moving_blocks().unwrap();
    let entity = *core
        .simulation
        .world
        .resource::<Registry>()
        .active
        .values()
        .next()
        .unwrap();
    let blocks = core
        .simulation
        .world
        .get::<MovingSet>(entity)
        .unwrap()
        .0
        .blocks
        .as_ptr();
    let metadata = std::ptr::from_ref(core.simulation.moving_state());
    let registry = std::ptr::from_ref(core.simulation.world.resource::<Registry>());
    let mut landed = None;
    for tick in 2..=180 {
        core.simulation.set_tick(tick);
        if tick == 3 {
            prepare(&mut core, CELL + IVec3::X * 3);
        }
        core.update_moving_blocks().unwrap();
        core.update_campfires().unwrap();
        core.update_fire().unwrap();
        core.update_actors().unwrap();
        assert!(
            core.simulation_error.is_none(),
            "{:?}",
            core.simulation_error
        );
        assert_eq!(std::ptr::from_ref(core.simulation.moving_state()), metadata);
        assert_eq!(
            std::ptr::from_ref(core.simulation.world.resource::<Registry>()),
            registry
        );
        if let Some(set) = core.simulation.world.get::<MovingSet>(entity) {
            assert_eq!(set.0.blocks.as_ptr(), blocks);
            if let Some(retired) = core.simulation.world.get::<Retired>(entity) {
                assert_eq!(*landed.get_or_insert(tick), retired.tick);
                assert!(tick - retired.tick < 120);
                assert!(core.simulation.moving_retired().any(|(_, set)| set.id == 1));
            } else {
                assert!(core.simulation.moving_active().any(|set| set.id == 1));
                assert!(
                    core.simulation
                        .terrain()
                        .moving
                        .in_box(Vec3::new(3., 63., 3.), Vec3::new(6., 75., 6.))
                        .next()
                        .is_some()
                );
            }
        } else {
            assert!(tick >= landed.unwrap() + 120);
            assert!(core.simulation.moving_retired().all(|(_, set)| set.id != 1));
        }
    }
    assert!(landed.is_some());
    assert!(core.simulation.moving_active().next().is_none());
    assert!(core.simulation.moving_retired().next().is_none());
    assert_eq!(core.simulation.moving_state().next, 2);
    assert_eq!(
        core.simulation
            .world
            .query::<&MovingSet>()
            .iter(&core.simulation.world)
            .count(),
        0
    );
    for x in [4, 7] {
        assert_eq!(core.simulation.terrain().get(IVec3::new(x, 65, 4)), 7);
        assert_eq!(core.simulation.terrain().get(IVec3::new(x, 66, 4)), 6);
    }
}

#[test]
fn moving_restore_is_atomic_and_preserves_saved_and_retired_order_without_sorting_by_id() {
    let mut authority = AuthorityWorld::new().unwrap();
    let state = moving_blocks::State {
        next: 7,
        revision: 42,
        pending: BTreeSet::from([[4, 70, 4]]),
        sets: vec![column(7, CELL), column(2, CELL + IVec3::X * 3)],
        retired: vec![(9, column(1, CELL + IVec3::X * 6))],
    };
    let before = serde_json::to_value(&state).unwrap();
    let first_buffer = state.sets[0].blocks.as_ptr();
    authority.restore_moving(state).unwrap();
    let entities: Vec<_> = authority
        .world
        .resource::<Registry>()
        .active
        .values()
        .copied()
        .collect();
    let retired: Vec<_> = authority
        .world
        .resource::<Registry>()
        .retired
        .values()
        .copied()
        .collect();
    assert_eq!(
        authority
            .moving_active()
            .map(|set| set.id)
            .collect::<Vec<_>>(),
        [7, 2]
    );
    assert_eq!(
        authority
            .moving_retired()
            .map(|(tick, set)| (tick, set.id))
            .collect::<Vec<_>>(),
        [(9, 1)]
    );
    assert_eq!(
        authority.moving_active().next().unwrap().blocks.as_ptr(),
        first_buffer
    );
    assert_eq!(authority.moving_state().revision, 42);
    let mut bad = authority.saved_moving();
    bad.retired.push((10, column(7, CELL)));
    assert!(authority.restore_moving(bad).is_err());
    let mut bad = authority.saved_moving();
    bad.sets[0].id = 0;
    assert!(authority.restore_moving(bad).is_err());
    assert_eq!(
        authority
            .world
            .resource::<Registry>()
            .active
            .values()
            .copied()
            .collect::<Vec<_>>(),
        entities
    );
    assert_eq!(
        authority
            .world
            .resource::<Registry>()
            .retired
            .values()
            .copied()
            .collect::<Vec<_>>(),
        retired
    );
    assert_eq!(
        authority.moving_active().next().unwrap().blocks.as_ptr(),
        first_buffer
    );
    assert_eq!(
        serde_json::to_value(authority.saved_moving()).unwrap(),
        before
    );
    assert_eq!(authority.moving_state().revision, 42);
}

#[test]
fn moving_legacy_column_round_trips_without_piston_fields() {
    let json = r#"{"next":1,"sets":[{"id":1,"kind":"LooseColumn","position":[4.0,70.0,4.0],"start":[4.0,70.0,4.0],"target":[4.0,-2.0,4.0],"speed":0.0,"acceleration":10.0,"drag":0.7,"velocity":[0.0,0.0,0.0],"blocks":[{"offset":[0,0,0],"value":7}]}],"pending":[]}"#;
    let mut state: moving_blocks::State = serde_json::from_str(json).unwrap();
    assert!(state.valid());
    assert_eq!(serde_json::to_string(&state).unwrap(), json);
    state.sets[0].blocks[0].offset[0] = 1;
    assert!(!state.valid());
}
