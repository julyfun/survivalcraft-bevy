use super::*;

fn authority() -> AuthorityWorld {
    let mut app = App::new();
    configure(&mut app);
    AuthorityWorld {
        world: std::mem::take(app.world_mut()),
    }
}
fn projectile(value: u32, id: u64) -> Projectile {
    Projectile {
        id,
        value,
        position: [-1.1, 65.8, 3.3],
        velocity: [0.; 3],
        rotation: [0.; 3],
        angular: [0.; 3],
        water: false,
        last_noise: 0.,
        creation_time: 100.,
        removed: false,
        no_chunk: false,
        incendiary: false,
        stop: 0,
        trail: None,
        owner: None,
    }
}

#[test]
fn ecs_munitions_match_all_120_original_bomb_registration_and_expiry_boundaries() {
    let reference: serde_json::Value = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../../../tests/fixtures/bomb24/reference.json.gz")[..],
    ))
    .unwrap();
    let mut authority = authority();
    for row in reference["rows"].as_array().unwrap() {
        let value = row["value"].as_u64().unwrap() as u32;
        let mut items = vec![projectile(value, 1)];
        let mut registered = BTreeSet::new();
        let expired = authority
            .munition_bombs(
                &mut items,
                &mut registered,
                Some(Clock {
                    time: row["time"].as_f64().unwrap(),
                    elapsed: row["elapsed"].as_f64().unwrap(),
                    dt: row["dt"].as_f64().unwrap() as f32,
                }),
            )
            .unwrap();
        let body = &items[0];
        assert_eq!(registered.len() as u64, row["registered"].as_u64().unwrap());
        assert_eq!(u64::from(body.stop), row["stop"].as_u64().unwrap());
        assert_eq!(body.removed, row["removed"].as_bool().unwrap(), "{row}");
        assert_eq!(expired.len(), row["explosions"].as_array().unwrap().len());
        if let Some(expired) = expired.first() {
            assert_eq!(expired.position, body.position);
            assert_eq!(expired.value, value);
        }
        assert_eq!(body.trail.is_none(), row["trail"].is_null());
        if let Some(trail) = &body.trail {
            let expected = &row["trail"];
            assert_eq!(
                trail.size.to_bits(),
                (expected["size"].as_f64().unwrap() as f32).to_bits()
            );
            assert_eq!(
                trail.duration.to_bits(),
                (expected["duration"].as_f64().unwrap() as f32).to_bits()
            );
            for i in 0..3 {
                assert_eq!(
                    trail.offset[i].to_bits(),
                    (expected["offset"][i].as_f64().unwrap() as f32).to_bits()
                );
            }
        }
        let mut query = authority.world.query::<&ProjectileBody>();
        assert_eq!(
            query.iter(&authority.world).count(),
            0,
            "Adapter leaked a projectile entity"
        );
    }
}

#[test]
fn ecs_fuses_keep_entity_identity_countdown_bits_and_duplicate_match_random_order() {
    let mut authority = authority();
    let mut expected_random = Random::new(83);
    *authority.fuse_random_mut() = expected_random.clone();
    let random = std::ptr::from_ref(authority.fuse_random());
    let mut expected = Vec::<Fuse>::new();
    for (cell, value) in [
        ([2, 65, 0], 105),
        ([1, 65, 0], 147),
        ([2, 65, 0], 105),
        ([3, 65, 0], 1),
    ] {
        let props = sc_world::explosions::properties(value);
        let remaining = if props.keg {
            Some(6. + expected_random.unit())
        } else if props.detonator {
            Some(0.8 + 0.4 * expected_random.unit())
        } else {
            None
        };
        if let Some(remaining) = remaining
            && !expected.iter().any(|f| f.cell == cell)
        {
            expected.push(Fuse { cell, remaining });
        }
        assert_eq!(
            authority.ignite_fuse(cell, value).unwrap(),
            remaining.is_some()
        );
        assert_eq!(authority.fuse_random().state(), expected_random.state());
        assert_eq!(std::ptr::from_ref(authority.fuse_random()), random);
        assert_eq!(authority.fuses(), expected);
    }
    let identities = authority.world.resource::<Fuses>().order.clone();
    for _ in 0..240 {
        let dt = 1. / 30.;
        let mut expired = Vec::new();
        for fuse in &mut expected {
            fuse.remaining -= dt;
            if fuse.remaining <= 0. {
                expired.push(fuse.cell);
            }
        }
        assert_eq!(authority.tick_fuses(dt).unwrap(), expired);
        assert_eq!(authority.fuses(), expected);
        assert_eq!(authority.world.resource::<Fuses>().order, identities);
    }
    assert!(
        authority.has_fuses(),
        "Expiry alone must not remove an explosive whose terrain callback has not run"
    );
    authority.remove_fuse([2, 65, 0]);
    assert_eq!(authority.fuses().len(), 1);
    authority.remove_fuse([1, 65, 0]);
    assert!(!authority.has_fuses());
    assert!(
        identities
            .iter()
            .all(|&entity| !authority.world.entities().contains(entity))
    );
}

#[test]
fn ecs_fuse_expiry_is_a_stable_batch_before_terrain_callbacks_and_restore_is_atomic() {
    let mut authority = authority();
    let unrelated = authority.world.spawn_empty().id();
    let fuses = vec![
        Fuse {
            cell: [2, 65, 0],
            remaining: 0.01,
        },
        Fuse {
            cell: [1, 65, 0],
            remaining: 0.01,
        },
        Fuse {
            cell: [2, 65, 0],
            remaining: -0.0,
        },
    ];
    authority.restore_fuses(fuses.clone()).unwrap();
    let identities = authority.world.resource::<Fuses>().order.clone();
    assert_eq!(authority.fuses(), fuses);
    for invalid in [
        Fuse {
            cell: [1, sc_core::WORLD_HEIGHT, 0],
            remaining: 1.,
        },
        Fuse {
            cell: [1, 65, 0],
            remaining: f32::NAN,
        },
    ] {
        assert!(authority.restore_fuses(vec![invalid]).is_err());
        assert_eq!(authority.world.resource::<Fuses>().order, identities);
        assert_eq!(authority.fuses(), fuses);
    }
    assert!(authority.tick_fuses(f32::NAN).is_err());
    assert_eq!(authority.fuses(), fuses);
    let expired = authority.tick_fuses(0.02).unwrap();
    authority.remove_fuse([2, 65, 0]);
    assert_eq!(
        expired,
        vec![[2, 65, 0], [1, 65, 0], [2, 65, 0]],
        "A terrain callback cannot cancel a source expiry batch already collected"
    );
    assert_eq!(
        authority.fuses().iter().map(|f| f.cell).collect::<Vec<_>>(),
        vec![[1, 65, 0]]
    );
    authority.clear_fuses();
    assert!(authority.world.entities().contains(unrelated));
    assert!(
        identities
            .iter()
            .all(|&e| !authority.world.entities().contains(e))
    );
}

#[test]
fn ecs_bombs_preserve_registration_once_expiry_order_and_invalid_clock_ownership() {
    let mut authority = authority();
    let mut items = vec![projectile(201, 9), projectile(228, 3), projectile(192, 5)];
    let mut registered = BTreeSet::new();
    authority
        .munition_bombs(&mut items, &mut registered, None)
        .unwrap();
    items[0].trail.as_mut().unwrap().position = [4., 5., 6.];
    items[0].trail.as_mut().unwrap().stopped = true;
    items[0].removed = true;
    let before = items.clone();
    let before_registered = registered.clone();
    assert!(
        authority
            .munition_bombs(
                &mut items,
                &mut registered,
                Some(Clock {
                    elapsed: f64::NAN,
                    time: 1.,
                    dt: 0.03
                })
            )
            .is_err()
    );
    assert_eq!(items, before);
    assert_eq!(registered, before_registered);
    let expired = authority
        .munition_bombs(
            &mut items,
            &mut registered,
            Some(Clock {
                elapsed: 105.1,
                time: 10.,
                dt: 0.03,
            }),
        )
        .unwrap();
    assert_eq!(
        expired.iter().map(|e| e.value).collect::<Vec<_>>(),
        vec![201, 228]
    );
    assert_eq!(
        items[0].trail, before[0].trail,
        "Registered bombs must not restart their trail"
    );
    assert!(items[0].removed && items[1].removed && !items[2].removed);
}

#[test]
fn resident_fuses_keep_save_schema_loaded_chunks_and_exact_rng_on_actual_reload() {
    use crate::authority::{Config, Core};
    let directory = tempfile::tempdir().unwrap();
    let catalog = Catalog {
        blocks: Default::default(),
        recipes: Vec::new(),
        bodies: sc_world::body_profile::reference_profiles().unwrap().clone(),
        database: None,
    };
    let config = Config {
        natural_spawning: false,
        seed: 42,
        flat: true,
        survival: true,
        save: directory.path().join("world.json"),
        source: None,
    };
    let mut core = Core::open(config.clone(), catalog.clone()).unwrap();
    core.edit(IVec3::new(2, 65, 0), 105);
    core.edit(IVec3::new(1, 65, 0), 147 | (4 << 14));
    assert!(core.ignite_fuse(IVec3::new(2, 65, 0)));
    assert!(core.ignite_fuse(IVec3::new(1, 65, 0)));
    core.simulation.tick_fuses(0.125).unwrap();
    let expected = core.simulation.fuses();
    let random = core.simulation.fuse_random().state();
    fn draw_impacts(simulation: &mut AuthorityWorld) -> [u32; 4] {
        let mut streams = simulation.blast_runtime_mut();
        [
            streams.grass_random.unit().to_bits(),
            streams.arrow_random.unit().to_bits(),
            streams.bullet_random.unit().to_bits(),
            streams.attack_random.unit().to_bits(),
        ]
    }
    draw_impacts(&mut core.simulation);
    core.save().unwrap();
    let bytes = std::fs::read(&config.save).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        serde_json::from_value::<Vec<Fuse>>(saved["blast"]["state"]["fuses"].clone()).unwrap(),
        expected
    );
    assert!(saved["blast"]["state"].get("imported_fuses").is_none());
    let mut loaded = Core::open(config.clone(), catalog).unwrap();
    assert_eq!(loaded.simulation.fuses(), expected);
    assert_eq!(loaded.simulation.fuse_random().state(), random);
    assert_eq!(
        loaded.simulation.terrain().chunks.len(),
        core.simulation.terrain().chunks.len()
    );
    loaded.save().unwrap();
    let after: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&config.save).unwrap()).unwrap();
    assert_eq!(saved["blast"], after["blast"]);
    for _ in 0..32 {
        assert_eq!(
            draw_impacts(&mut core.simulation),
            draw_impacts(&mut loaded.simulation)
        );
    }
}

#[test]
fn fireworks_expire_and_skip_collided_projectiles() {
    let mut authority = AuthorityWorld::new().unwrap();
    let mut high = projectile(215 | (2 << 14), 10);
    high.creation_time = 1.0;
    let mut alt = projectile(215 | (1 << 17), 11);
    alt.creation_time = 1.0;
    let mut collided = projectile(215, 12);
    collided.creation_time = 1.0;
    collided.removed = true;
    let mut items = vec![high, alt, collided];
    let mut registered = BTreeSet::new();

    let first = authority
        .munition_bombs(
            &mut items,
            &mut registered,
            Some(Clock {
                elapsed: 1.85,
                time: 1.85,
                dt: 0.05,
            }),
        )
        .unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].value, 215 | (2 << 14));
    assert!(items[0].removed && !items[1].removed && items[2].removed);

    let second = authority
        .munition_bombs(
            &mut items,
            &mut registered,
            Some(Clock {
                elapsed: 2.35,
                time: 2.35,
                dt: 0.05,
            }),
        )
        .unwrap();
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].value, 215 | (1 << 17));
    assert!(items.iter().all(|p| p.removed));
}
