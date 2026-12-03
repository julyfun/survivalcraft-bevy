use super::*;
const CELL: IVec3 = IVec3::new(4, 70, 4);
fn fixture() -> App {
    crate::simulation::tests::fixture().0
}
fn run(app: &mut App, tick: u64) {
    app.world_mut().insert_resource(Frame {
        tick,
        age: tick as f64 / crate::protocol::HZ,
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
fn moving_adapter_preserves_storage_and_returns_original_sets_on_invalid_clock() {
    let mut app = fixture();
    let mut terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let mut catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    let mut spread = crate::spread::Spread::default();
    let chunk = std::ptr::from_ref(terrain.chunks.get(&IVec2::ZERO).unwrap());
    let set = column(1, CELL);
    let blocks = set.blocks.as_ptr();
    let mut authority = AuthorityWorld::new().unwrap();
    let state = moving_blocks::State {
        next: 1,
        sets: vec![set],
        ..Default::default()
    };
    let before = serde_json::to_value(&state).unwrap();
    let (state, events) = authority
        .moving(
            Context {
                terrain: &mut terrain,
                catalog: &mut catalog,
                spread: &mut spread,
                frame: Frame {
                    dt: f32::NAN,
                    ..Default::default()
                },
                enabled: true,
            },
            state,
        )
        .unwrap();
    assert!(events.error.is_some());
    assert_eq!(serde_json::to_value(&state).unwrap(), before);
    assert_eq!(state.sets[0].blocks.as_ptr(), blocks);
    assert_eq!(
        std::ptr::from_ref(terrain.chunks.get(&IVec2::ZERO).unwrap()),
        chunk
    );
    assert_eq!(
        authority
            .world
            .query::<&MovingSet>()
            .iter(&authority.world)
            .count(),
        0
    );
}
