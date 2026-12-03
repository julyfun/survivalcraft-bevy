use super::*;

struct Oracle {
    terrain: Terrain,
    age: f64,
    chunks: BTreeSet<[i32; 2]>,
    invalidations: bool,
    destroyed: Vec<[i32; 3]>,
}
impl thermal::World for Oracle {
    fn value(&self, point: IVec3) -> u32 {
        self.terrain.value(point)
    }
    fn column(&self, x: i32, z: i32) -> Option<thermal::Column> {
        thermal::TerrainWorld {
            world: &self.terrain,
            time: self.age,
        }
        .column(x, z)
    }
    fn season(&self) -> f32 {
        thermal::TerrainWorld {
            world: &self.terrain,
            time: self.age,
        }
        .season()
    }
    fn sky(&self) -> f32 {
        thermal::TerrainWorld {
            world: &self.terrain,
            time: self.age,
        }
        .sky()
    }
    fn rain(&self) -> f32 {
        self.terrain.weather.precipitation
    }
    fn ray_blocked(&self, a: Vec3, b: Vec3) -> bool {
        thermal::TerrainWorld {
            world: &self.terrain,
            time: self.age,
        }
        .ray_blocked(a, b)
    }
}
impl crate::meters_parity::SourceWorld for Oracle {
    fn destroy(&mut self, point: IVec3) {
        self.terrain.edit(point, 0);
        self.destroyed.push(point.to_array());
    }
    fn invalidate(&mut self, _point: IVec3) {
        self.invalidations = true;
    }
}
impl Oracle {
    // Independent reconstruction of the removed Core discovery and polling path.
    fn update(&mut self, state: &mut crate::meters_parity::Source, dt: f32) {
        let loaded: BTreeSet<_> = self.terrain.chunks.keys().map(IVec2::to_array).collect();
        let stale: BTreeSet<_> = state
            .cells()
            .map(|m| [m.point[0].div_euclid(16), m.point[2].div_euclid(16)])
            .filter(|key| !loaded.contains(key))
            .collect();
        for key in stale {
            state.discard(key);
        }
        let added: Vec<_> = loaded.difference(&self.chunks).copied().collect();
        for key in added {
            let origin = IVec3::new(16 * key[0], 0, 16 * key[1]);
            for point in self.terrain.chunks[&IVec2::from_array(key)].positions_of(120) {
                let point = origin + point;
                if !state.cells().any(|meter| meter.point == point.to_array()) {
                    state.register(self, point);
                }
            }
        }
        self.chunks = loaded;
        state.update(self, self.age, dt);
        state.process_modified(self);
    }
}
fn terrain() -> Terrain {
    let (mut app, _) = crate::simulation::tests::fixture();
    let mut terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    for chunk in terrain.chunks.values_mut() {
        chunk.climate.fill((12, 12));
    }
    terrain
}
fn run(
    authority: &mut AuthorityWorld,
    terrain: &mut Terrain,
    catalog: &mut Catalog,
    age: f64,
    operation: Operation,
) -> Events {
    authority
        .gauges(
            Context {
                terrain,
                catalog,
                frame: Frame {
                    age,
                    ..Default::default()
                },
            },
            operation,
        )
        .unwrap()
}
fn change(
    authority: &mut AuthorityWorld,
    terrain: &mut Terrain,
    catalog: &mut Catalog,
    source: &mut crate::meters_parity::Source,
    oracle: &mut Oracle,
    point: IVec3,
    value: u32,
) {
    terrain.edit(point, value);
    oracle.terrain.edit(point, value);
    source.changed(oracle, point);
    let events = run(
        authority,
        terrain,
        catalog,
        oracle.age,
        Operation::Changed(point),
    );
    assert_eq!(events.invalidate, oracle.invalidations);
    oracle.invalidations = false;
}
#[test]
fn ecs_gauges_match_source_polling_dictionary_reuse_support_and_chunk_reload_for_240_ticks() {
    for count in [1, 2, 5, 9] {
        let mut terrain = terrain();
        let mut oracle = Oracle {
            terrain: self::terrain(),
            age: 0.,
            chunks: BTreeSet::new(),
            invalidations: false,
            destroyed: Vec::new(),
        };
        let mut catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
        let mut authority = AuthorityWorld::new().unwrap();
        let mut source = crate::meters_parity::Source::default();
        for x in 0..count {
            for (point, value) in [(IVec3::new(x, 65, -1), 3), (IVec3::new(x, 65, 0), 120)] {
                change(
                    &mut authority,
                    &mut terrain,
                    &mut catalog,
                    &mut source,
                    &mut oracle,
                    point,
                    value,
                );
            }
        }
        change(
            &mut authority,
            &mut terrain,
            &mut catalog,
            &mut source,
            &mut oracle,
            IVec3::new(-1, 65, 0),
            3,
        );
        let first = *authority.world.resource::<Store>().slots[0]
            .as_ref()
            .unwrap();
        let steady = authority
            .world
            .resource::<Store>()
            .cells
            .get(&[3, 65, 0])
            .map(|&slot| authority.world.resource::<Store>().slots[slot].unwrap());
        for tick in 0..240 {
            oracle.age = tick as f64 * f64::from(DT);
            if tick == 10 {
                terrain.weather.precipitation = 0.7;
                oracle.terrain.weather.precipitation = 0.7;
            }
            let edit = match tick {
                50 if count >= 2 => Some((IVec3::new(1, 65, 0), 0)),
                80 if count >= 2 => Some((IVec3::new(1, 65, 0), 120)),
                90 => Some((IVec3::new(0, 65, 0), 120 | (1 << 14))),
                100 => Some((IVec3::new(-1, 65, 0), 0)),
                185 => Some((IVec3::new(3, 65, 0), 209 | (15 << 14))),
                _ => None,
            };
            if let Some((point, value)) = edit {
                change(
                    &mut authority,
                    &mut terrain,
                    &mut catalog,
                    &mut source,
                    &mut oracle,
                    point,
                    value,
                );
            }
            if tick == 110 {
                terrain.chunks.remove(&IVec2::ZERO);
                oracle.terrain.chunks.remove(&IVec2::ZERO);
            }
            if tick == 160 {
                for world in [&mut terrain, &mut oracle.terrain] {
                    let mut chunk = crate::terrain::Chunk::empty();
                    chunk.climate.fill((12, 12));
                    chunk.set(2, 65, 0, 120);
                    world.chunks.insert(IVec2::ZERO, chunk);
                }
            }
            oracle.update(&mut source, DT);
            let events = run(
                &mut authority,
                &mut terrain,
                &mut catalog,
                oracle.age,
                Operation::Update,
            );
            assert_eq!(
                events.invalidate, oracle.invalidations,
                "count {count}, tick {tick}"
            );
            oracle.invalidations = false;
            let writes = authority
                .terrain_emissions(Frame {
                    age: oracle.age,
                    ..Default::default()
                })
                .unwrap()
                .writes;
            assert_eq!(
                writes,
                std::mem::take(&mut oracle.destroyed),
                "support order at {tick}"
            );
            assert_eq!(
                serde_json::to_value(authority.saved_meters()).unwrap(),
                serde_json::to_value(&source).unwrap(),
                "count {count}, tick {tick}"
            );
            assert!(authority.saved_meters().unwrap().valid());
            assert_eq!(authority.world.resource::<Store>().chunks, oracle.chunks);
            assert_eq!(terrain.edits, oracle.terrain.edits, "terrain at {tick}");
            if tick < 100 {
                assert!(authority.world.get::<Gauge>(first).is_some());
                if let Some(entity) = steady {
                    assert!(authority.world.get::<Gauge>(entity).is_some());
                }
            }
            if tick >= 110 {
                assert!(authority.world.get::<Gauge>(first).is_none());
            }
        }
    }
}

#[test]
fn gauges_unchanged_readings_do_not_mark_components_and_bad_restore_or_clock_is_atomic() {
    let mut terrain = terrain();
    let mut catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
    let mut authority = AuthorityWorld::new().unwrap();
    let point = IVec3::new(0, 65, 0);
    for offset in [
        IVec3::X,
        IVec3::NEG_X,
        IVec3::Y,
        IVec3::NEG_Y,
        IVec3::Z,
        IVec3::NEG_Z,
    ] {
        terrain.edit(point + offset, 3);
    }
    terrain.edit(point, 120);
    run(
        &mut authority,
        &mut terrain,
        &mut catalog,
        0.,
        Operation::Changed(point),
    );
    let entity = authority.world.resource::<Store>().slots[0].unwrap();
    let reading = authority.world.get::<Gauge>(entity).unwrap().reading;
    run(
        &mut authority,
        &mut terrain,
        &mut catalog,
        0.,
        Operation::Update,
    );
    authority.world.clear_trackers();
    for tick in 1..=180 {
        run(
            &mut authority,
            &mut terrain,
            &mut catalog,
            tick as f64 * f64::from(DT),
            Operation::Update,
        );
        assert_eq!(
            authority.world.get::<Gauge>(entity).unwrap().reading,
            reading
        );
        assert_eq!(
            authority
                .world
                .query_filtered::<Entity, Changed<Gauge>>()
                .iter(&authority.world)
                .count(),
            0
        );
        authority.world.clear_trackers();
    }
    let before = serde_json::to_value(authority.saved_meters()).unwrap();
    let mut invalid = authority.saved_meters().unwrap();
    invalid.slots.push(invalid.slots[0].clone());
    assert!(authority.restore_meters(Some(invalid)).is_err());
    assert!(authority.world.get::<Gauge>(entity).is_some());
    assert_eq!(
        serde_json::to_value(authority.saved_meters()).unwrap(),
        before
    );
    assert!(
        authority
            .gauges(
                Context {
                    terrain: &mut terrain,
                    catalog: &mut catalog,
                    frame: Frame {
                        age: f64::NAN,
                        ..Default::default()
                    }
                },
                Operation::Update
            )
            .is_err()
    );
    assert_eq!(
        serde_json::to_value(authority.saved_meters()).unwrap(),
        before
    );
    assert!(authority.world.get::<Gauge>(entity).is_some());
    authority.restore_meters(None).unwrap();
    assert!(authority.world.get::<Gauge>(entity).is_none());
    run(
        &mut authority,
        &mut terrain,
        &mut catalog,
        10.,
        Operation::Changed(point),
    );
    assert!(!authority.meters_initialized());
    run(
        &mut authority,
        &mut terrain,
        &mut catalog,
        10.,
        Operation::Update,
    );
    assert!(authority.meters_initialized());
    assert_eq!(authority.meter_cells().count(), 1);
}
