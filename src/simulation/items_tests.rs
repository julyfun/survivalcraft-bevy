use super::*;

#[test]
fn resident_objects_keep_entities_across_pickup_brains_and_explosion_phases() {
    let (mut app, _) = crate::simulation::tests::fixture();
    let mut terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let mut catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    let mut authority = AuthorityWorld::new().unwrap();
    authority.restore_pickables(Pickables::new(17)).unwrap();
    let id = authority.add_pickable(2, 3, [5., 68., 5.], Some([0.; 3]), None, 0.);
    let entity = authority.pickable_entity(id).unwrap();
    let mut fluids = Fluids::default();
    let mut spread = crate::spread::Spread::default();
    let mut chests = BTreeMap::new();
    let mut campfire = None;
    let mut light = crate::lighting::State::default();
    let mut spatial = crate::body_space::BodySpace::default();
    let mut paths = crate::pathfinding::Scheduler::default();
    for tick in 0..180 {
        let frame = || Frame {
            tick,
            age: tick as f64 * crate::protocol::DT as f64,
            game_time: tick as f64 * crate::protocol::DT as f64,
            ..Default::default()
        };
        authority
            .pickup(
                Context {
                    terrain: &mut terrain,
                    catalog: &mut catalog,
                    fluids: &mut fluids,
                    spread: &mut spread,
                    chests: &mut chests,
                    campfire: &mut campfire,
                    frame: frame(),
                    rules: Rules::default(),
                    revision: 0,
                },
                BTreeMap::new(),
            )
            .unwrap();
        authority
            .actors(
                actors::Context {
                    terrain: &mut terrain,
                    catalog: &mut catalog,
                    fluids: &mut fluids,
                    lighting: &mut light,
                    spatial: &mut spatial,
                    paths: &mut paths,
                    frame: frame(),
                    rules: Rules::default(),
                    sky: 1.,
                },
                actors::Batch {
                    players: BTreeMap::new(),
                    connected: BTreeSet::new(),
                    creatures: vec![],
                    shared: None,
                    audio: None,
                    friendly_fire: true,
                },
            )
            .unwrap();
        assert_eq!(authority.pickable_entity(id), Some(entity));
        assert!(authority.world.resource::<Pool>().0.items.is_empty());
        assert_eq!(authority.pickable_count(), 1);
    }
    authority.apply_pickable_dynamics(&[crate::explosions::BlastPickable {
        value: 2,
        count: 3,
        position: [5., 65., 5.],
        velocity: [1., 2., 3.],
        to_remove: true,
    }]);
    assert_eq!(authority.pickable_entity(id), Some(entity));
    assert_eq!(authority.pickables().next().unwrap().velocity, [1., 2., 3.]);
    authority
        .pickup(
            Context {
                terrain: &mut terrain,
                catalog: &mut catalog,
                fluids: &mut fluids,
                spread: &mut spread,
                chests: &mut chests,
                campfire: &mut campfire,
                frame: Frame::default(),
                rules: Rules::default(),
                revision: 0,
            },
            BTreeMap::new(),
        )
        .unwrap();
    assert!(authority.pickable_entity(id).is_none());
    assert!(authority.world.get::<DroppedItem>(entity).is_none());
    assert!(
        matches!(authority.take_pickable_events().last(), Some(crate::pickables::Event::Removed(removed)) if *removed == id)
    );
}

#[test]
fn invalid_restore_is_atomic_and_save_projection_preserves_allocator_and_randomness() {
    let mut authority = AuthorityWorld::new().unwrap();
    authority.restore_pickables(Pickables::new(17)).unwrap();
    let id = authority.add_pickable(2, 3, [5., 68., 5.], None, None, 0.);
    let entity = authority.pickable_entity(id).unwrap();
    let saved = authority.pickable_snapshot();
    let mut invalid = saved.clone();
    invalid.items[0].position[0] = f32::NAN;
    assert!(authority.restore_pickables(invalid).is_err());
    assert_eq!(authority.pickable_entity(id), Some(entity));
    let mut oracle = saved.clone();
    let next = oracle.add(9, 1, [4., 68., 4.], None, None, 1.);
    let mut restored = AuthorityWorld::new().unwrap();
    let encoded = serde_json::to_vec(&saved).unwrap();
    restored
        .restore_pickables(serde_json::from_slice(&encoded).unwrap())
        .unwrap();
    assert_eq!(
        restored.add_pickable(9, 1, [4., 68., 4.], None, None, 1.),
        next
    );
    assert_eq!(
        serde_json::to_value(restored.pickable_snapshot()).unwrap(),
        serde_json::to_value(oracle).unwrap()
    );
    assert!(restored.world.resource::<Pool>().0.items.is_empty());
}
