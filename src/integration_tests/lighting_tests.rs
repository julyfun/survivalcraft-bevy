use sc_world::lighting::*;
use std::{collections::BTreeMap, sync::OnceLock};
use sc_world::lighting_wire::Packet;
use serde_json::{Value, json};
use std::io::Read;
fn reference() -> &'static Value {
    static R: OnceLock<Value> = OnceLock::new();
    R.get_or_init(|| {
        serde_json::from_reader(flate2::read::GzDecoder::new(
            &include_bytes!("../../tests/fixtures/lighting24/reference.json.gz")[..],
        ))
        .unwrap()
    })
}
fn binary() -> &'static [u8] {
    static R: OnceLock<Vec<u8>> = OnceLock::new();
    R.get_or_init(|| {
        let mut b = Vec::new();
        flate2::read::GzDecoder::new(
            &include_bytes!("../../tests/fixtures/lighting24/snapshots.bin.gz")[..],
        )
        .read_to_end(&mut b)
        .unwrap();
        b
    })
}
fn word(offset: usize) -> u32 {
    u32::from_le_bytes(binary()[offset..offset + 4].try_into().unwrap())
}
#[derive(Default)]
struct W {
    chunks: BTreeMap<[i32; 2], Vec<u32>>,
}
impl World for W {
    fn value(&self, p: [i32; 3]) -> u32 {
        if !(0..256).contains(&p[1]) {
            return 0;
        }
        self.chunks
            .get(&key(p))
            .map_or(0, |c| c[index(p[0] & 15, p[1], p[2] & 15)])
    }
}
fn fixture_index(i: usize) -> usize {
    index(((i >> 8) & 15) as i32, (i & 255) as i32, (i >> 12) as i32)
}
fn fixture_shaft(word: u32) -> Shaft {
    Shaft {
        top: word as u8 as u16,
        climate: (word >> 8) as u8,
        bottom: (word >> 16) as u8 as u16,
        sun: (word >> 24) as u16,
    }
}
fn declared(case: &Value) -> (W, State) {
    let mut w = W::default();
    let mut s = State::default();
    let mut at = case["snapshots"][0]["offset"].as_u64().unwrap() as usize;
    for k in case["chunks"].as_array().unwrap() {
        let k: [i32; 2] = serde_json::from_value(k.clone()).unwrap();
        let cells: Vec<_> = (0..65536).map(|i| word(at + 4 * i)).collect();
        at += 4 * 65536;
        s.ensure(k);
        let c = s.chunks.get_mut(&k).unwrap();
        for (i, &v) in cells.iter().enumerate() {
            c.light.set_index(fixture_index(i), ((v >> 10) & 15) as u8);
        }
        for i in 0..256 {
            c.shafts[i] = fixture_shaft(word(at + 4 * i));
        }
        at += 4 * 256;
        let mut data = vec![0; cells.len()];
        for (i, v) in cells.into_iter().enumerate() {
            data[fixture_index(i)] = v;
        }
        w.chunks.insert(k, data);
    }
    assert_eq!(
        at,
        case["snapshots"][0]["offset"].as_u64().unwrap() as usize
            + case["snapshots"][0]["bytes"].as_u64().unwrap() as usize
    );
    (w, s)
}
fn compare(w: &W, s: &State, case: &Value, stage: usize) -> usize {
    let name = case["name"].as_str().unwrap();
    let phase = case["snapshots"][stage]["phase"].as_str().unwrap();
    let mut at = case["snapshots"][stage]["offset"].as_u64().unwrap() as usize;
    let mut n = 0;
    for k in case["chunks"].as_array().unwrap() {
        let k: [i32; 2] = serde_json::from_value(k.clone()).unwrap();
        let c = &s.chunks[&k];
        for i in 0..65536 {
            let actual = (w.chunks[&k][fixture_index(i)] & !0x3c00)
                | (u32::from(c.light.get_index(fixture_index(i))) << 10);
            let expected = word(at);
            assert_eq!(
                actual,
                expected,
                "{name}/{phase} chunk{k:?} cell{i} p{:?}",
                point(k, fixture_index(i))
            );
            at += 4;
            n += 1;
        }
        for i in 0..256 {
            assert_eq!(
                c.shafts[i],
                fixture_shaft(word(at)),
                "{name}/{phase} chunk{k:?} shaft{i}"
            );
            at += 4;
            n += 1;
        }
    }
    n
}
#[test]
fn lighting_1024_properties_dynamic_emission_and_sky_math() {
    let r = reference();
    assert_eq!(
        r["metadata"],
        serde_json::from_str::<Value>(include_str!("../../data/lighting24.json")).unwrap()
    );
    assert_eq!(DATA.get().unwrap().items.len(), 1024);
    assert_eq!(r["torch_placements"].as_array().unwrap().len(), 48);
    for row in r["torch_placements"].as_array().unwrap() {
        assert_eq!(
            sc_core::torch::placement(
                row["value"].as_i64().unwrap() as u32,
                row["face"].as_i64().unwrap() as usize
            )
            .unwrap(),
            row["placed"].as_i64().unwrap() as u32,
            "{row}"
        );
    }
    for row in r["emissions"].as_array().unwrap() {
        let value = row["value"].as_i64().unwrap() as u32;
        assert_eq!(
            u64::from(emitted(value)),
            row["emitted"].as_u64().unwrap(),
            "{row}"
        );
    }
    for row in r["sky_lookups"].as_array().unwrap() {
        let light = row["intensity"].as_f64().unwrap() as f32;
        assert_eq!(
            u64::from(sky(light, 0)),
            row["normal"].as_u64().unwrap(),
            "{row}"
        );
        assert_eq!(
            u64::from(sky(light, 4)),
            row["moonless"].as_u64().unwrap(),
            "{row}"
        );
    }
    assert_eq!(r["emissions"].as_array().unwrap().len(), 2700);
    assert_eq!(r["sky_lookups"].as_array().unwrap().len(), 1001);
}
#[test]
fn lighting_original_all_sunlight_sources_edges_fifo_cells_shafts_and_capped_work() {
    let r = reference();
    let (mut cells, mut chunks, mut sources, mut errors) = (0usize, 0usize, 0usize, 0usize);
    for case in r["cases"].as_array().unwrap() {
        let (w, mut s) = declared(case);
        let ks: Vec<[i32; 2]> = serde_json::from_value(case["chunks"].clone()).unwrap();
        let sky = case["sky"].as_u64().unwrap() as u8;
        for &k in &ks {
            s.sunlight(&w, k, sky).unwrap();
        }
        if !case["error"].is_null() {
            assert_eq!(case["name"], "solid");
            for k in &ks {
                let c = &s.chunks[k];
                assert!(c.shafts.iter().all(|s| s.top == 255 && s.sun == 256));
                assert_eq!(c.light.get(15, 255, 15), 0);
                assert_eq!(c.light.get(15, 256, 15), sky);
            }
            errors += 1;
            continue;
        }
        cells += compare(&w, &s, case, 1);
        if case["name"] == "queue-cap" {
            s.generate_sources(&w, ks[0]);
            assert_eq!(s.sources.len(), 2);
            s.sources = vec![
                Source {
                    p: [0, 0, 0],
                    light: 0
                };
                120001
            ];
            s.sources[119999] = Source {
                p: [8, 66, 8],
                light: 15,
            };
            s.sources[120000] = Source {
                p: [4, 80, 4],
                light: 15,
            };
            assert_eq!(s.propagate(&w), 120000);
            assert_eq!(s.sources.len() as u64, case["total"].as_u64().unwrap());
            assert_eq!(s.level([4, 80, 4]), 15);
            assert_eq!(s.level([5, 80, 4]), 0);
            assert_eq!(s.level([9, 66, 8]), 14);
        } else {
            for (k, row) in ks.iter().copied().zip(case["stages"].as_array().unwrap()) {
                let (a, b) = s.propagate_chunk(&w, k);
                assert_eq!(
                    (a as u64, b as u64),
                    (
                        row["initial"].as_u64().unwrap(),
                        row["total"].as_u64().unwrap()
                    ),
                    "{} {k:?}",
                    case["name"]
                );
                sources += b;
                chunks += 1;
            }
        }
        cells += compare(&w, &s, case, 2);
    }
    assert_eq!(r["cases"].as_array().unwrap().len(), 27);
    assert_eq!(errors, 1);
    std::fs::create_dir_all("validation").unwrap();
    std::fs::write("validation/lighting-source-execution.json",serde_json::to_vec_pretty(&json!({"cases":27,"compared_words":cells,"propagated_chunks":chunks,"queued_sources":sources,"observed_original_invalid_top_boundary":errors,"bit_differences":0,"source_queue_cap":120000})).unwrap()).unwrap();
}
#[test]
fn lighting_budgeted_scheduler_settles_and_has_no_idle_work() {
    for case in reference()["cases"].as_array().unwrap() {
        if !case["error"].is_null() || case["name"] == "queue-cap" {
            continue;
        }
        let (w, mut s) = declared(case);
        let sky = case["sky"].as_u64().unwrap() as u8;
        for _ in 0..1000 {
            if s.settled() {
                break;
            }
            let a = s.work.sunlight + s.work.propagated;
            s.step(&w, sky, 1, &[]);
            assert!(s.work.sunlight + s.work.propagated <= a + 1);
        }
        assert!(s.settled());
        compare(&w, &s, case, 2);
        let before = serde_json::json!([
            s.work.sunlight,
            s.work.propagated,
            s.work.processed,
            s.work.changes,
            s.serial
        ]);
        for _ in 0..120 {
            s.step(&w, sky, 2, &[]);
        }
        assert_eq!(
            before,
            serde_json::json!([
                s.work.sunlight,
                s.work.propagated,
                s.work.processed,
                s.work.changes,
                s.serial
            ])
        );
    }
}

#[test]
fn lighting_prioritizes_the_spawn_view_and_matches_settled_light() {
    let mut world = W::default();
    let mut priority = State::default();
    let mut reference = State::default();
    for k in [[-5, 0], [-1, 0], [0, 0], [1, 0]] {
        world.chunks.insert(k, vec![0; 65536]);
        priority.ensure(k);
        reference.ensure(k);
    }
    // A torch lighting across a chunk boundary still reaches the same cells.
    world.chunks.get_mut(&[0, 0]).unwrap()[index(15, 20, 8)] = 31;
    priority.step(&world, 0, 4, &[[0, 0]]);
    assert_eq!(priority.chunks[&[0, 0]].phase, Phase::Ready);
    assert!(!priority.ready([0, 0]));
    assert!(!priority.ready([-5, 0]));

    priority.step(&world, 0, 2, &[[0, 0]]);
    assert!(priority.ready([0, 0]));
    assert!(!priority.ready([-5, 0]));

    priority.step(&world, 0, 16, &[[0, 0]]);
    reference.step(&world, 0, 16, &[]);
    assert!(priority.settled() && reference.settled());
    assert!(reference.level([16, 20, 8]) > 0);
    for (k, chunk) in &priority.chunks {
        assert_eq!(chunk.light, reference.chunks[k].light, "chunk {k:?}");
    }
}

#[test]
fn lighting_invalidation_removes_cross_chunk_ghosts_and_preserves_logical_values() {
    let case = reference()["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "negative-cross-edge")
        .unwrap();
    let (mut w, mut s) = declared(case);
    for _ in 0..100 {
        if s.settled() {
            break;
        }
        s.step(&w, 0, 2, &[]);
    }
    assert!(s.settled());
    assert_eq!(s.level([-2, 66, -1]), 14);
    let before = s.serial;
    for p in [[-1, 66, -1], [15, 66, 0], [0, 66, 15]] {
        w.chunks.get_mut(&key(p)).unwrap()[index(p[0] & 15, p[1], p[2] & 15)] = 0;
        s.invalidate(key(p));
    }
    for _ in 0..100 {
        if s.settled() {
            break;
        }
        s.step(&w, 0, 2, &[]);
    }
    assert!(s.settled());
    assert!(s.serial > before);
    assert!(
        s.chunks
            .values()
            .all(|c| c.light.to_runs().iter().all(|&(_, v)| v == 0))
    );
    let work = s.work.clone();
    let serial = s.serial;
    for _ in 0..120 {
        s.step(&w, 0, 2, &[]);
    }
    assert_eq!(s.work, work);
    assert_eq!(s.serial, serial);
}
#[test]
fn lighting_packet_replica_rejects_malformed_and_ignores_stale_physical_or_light_revisions() {
    let mut w = sc_world::terrain::Terrain::new(42, true);
    w.replica = true;
    w.chunks
        .insert(bevy::math::IVec2::ZERO, sc_world::terrain::Chunk::empty());
    let p = Packet {
        key: [0, 0],
        revision: 2,
        terrain_revision: 7,
        data: sc_world::terrain_wire::encode_light(&[(sc_world::sections::CHUNK_CELLS as u32, 15)]),
    };
    sc_client::client::apply_light(&mut w, Some(6), p.clone()).unwrap();
    assert!(w.lights.is_empty());
    sc_client::client::apply_light(&mut w, Some(7), p.clone()).unwrap();
    let mut old = p.clone();
    old.revision = 1;
    old.data = sc_world::terrain_wire::encode_light(&[(sc_world::sections::CHUNK_CELLS as u32, 0)]);
    sc_client::client::apply_light(&mut w, Some(7), old).unwrap();
    assert_eq!(w.lights[&bevy::math::IVec2::ZERO].revision, 2);
    assert_eq!(
        w.chunks[&bevy::math::IVec2::ZERO]
            .light
            .as_ref()
            .unwrap()
            .to_runs(),
        vec![(sc_world::sections::CHUNK_CELLS as u32, 15)]
    );
    for i in 0..5 {
        let mut bad = p.clone();
        match i {
            0 => bad.revision = 0,
            1 => bad.data = "!!!".into(),
            2 => bad.data = sc_world::terrain_wire::encode_light(&[(65535, 15)]),
            3 => {
                bad.data = sc_world::terrain_wire::encode_light(&[
                    (sc_world::sections::CHUNK_CELLS as u32, 15),
                    (1, 15),
                ])
            }
            _ => bad.data.clear(),
        }
        assert!(sc_client::client::apply_light(&mut w, Some(7), bad).is_err());
    }
    sc_client::client::apply_chunk(
        &mut w,
        sc_world::protocol::ChunkData {
            key: [0, 0],
            revision: 8,
            data: sc_world::terrain_wire::encode_chunk(
                &[(sc_world::sections::CHUNK_CELLS as u32, 0)],
                &[(12, 12); 256],
            ),
        },
    )
    .unwrap();
    assert!(w.lights.is_empty());
}

#[test]
fn lighting_core_paused_bounded_jobs_sky_epochs_climate_eviction_and_reload() {
    use sc_sim::authority::{Config, Core};
    use bevy::math::{IVec2, IVec3};
    let dir = tempfile::tempdir().unwrap();
    let mut c = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival: true,
            save: dir.path().join("lighting.json"),
            source: None,
        },
        sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    c.simulation.time_mut().calendar.mode = 1;
    for x in -1..=1 {
        for z in -1..=1 {
            c.simulation.terrain_mut().ensure(IVec2::new(x, z));
        }
    }
    // Stand the torch on a solid block so support updates keep it in place.
    c.edit(IVec3::new(-1, 65, -1), 3);
    c.edit(IVec3::new(-1, 66, -1), 31 | (4 << 14));
    let elapsed = c.simulation.time().elapsed;
    let physical = c.revision();
    for _ in 0..1000 {
        let work = c.simulation.lighting().work.clone();
        c.step();
        assert!(
            c.simulation.lighting().work.sunlight - work.sunlight
                + c.simulation.lighting().work.propagated
                - work.propagated
                <= 2
        );
        if c.simulation.lighting().settled() {
            break;
        }
    }
    assert!(c.simulation.lighting().settled());
    assert_eq!(c.simulation.time().elapsed, elapsed);
    assert_eq!(c.revision(), physical);
    assert!(c.lighting_ready([0, 0]));
    assert_eq!(c.simulation.lighting().level([8, 80, 8]), 15);
    let (t, h) = c.simulation.terrain().chunks[&IVec2::ZERO].climate[0];
    assert_eq!(
        c.simulation.lighting().chunks[&[0, 0]].shafts[0].climate,
        t | (h << 4)
    );
    // Component-level sky epoch injection is separate from ordinary Runtime proofs.
    c.simulation.time_mut().calendar.mode = 2;
    assert!(!c.lighting_ready([0, 0]));
    for _ in 0..1000 {
        c.step();
        if c.simulation.lighting().settled() {
            break;
        }
    }
    assert_eq!(c.simulation.lighting().level([8, 80, 8]), 0);
    assert_eq!(c.simulation.lighting().level([-2, 66, -1]), 14);
    c.edit(IVec3::new(-1, 66, -1), 0);
    assert!(!c.lighting_ready([0, 0]));
    for _ in 0..1000 {
        c.step();
        if c.simulation.lighting().settled() {
            break;
        }
    }
    assert_eq!(c.simulation.lighting().level([-2, 66, -1]), 0);
    c.simulation.terrain_mut().chunks.remove(&IVec2::ZERO);
    c.step();
    assert!(!c.simulation.lighting().chunks.contains_key(&[0, 0]));
    c.simulation.terrain_mut().ensure(IVec2::ZERO);
    for _ in 0..1000 {
        c.step();
        if c.simulation.lighting().settled() {
            break;
        }
    }
    assert!(c.lighting_ready([0, 0]));
    let work = c.simulation.lighting().work.clone();
    let serial = c.simulation.lighting().serial;
    for _ in 0..120 {
        c.step();
    }
    assert_eq!(c.simulation.lighting().work, work);
    assert_eq!(c.simulation.lighting().serial, serial);
    c.save().unwrap();
    let mut reloaded = Core::open(c.launch_config(), c.simulation.catalog().clone()).unwrap();
    assert!(reloaded.simulation.lighting().chunks.is_empty());
    assert!(!reloaded.lighting_ready([0, 0]));
    for _ in 0..1000 {
        reloaded.step();
        if reloaded.simulation.lighting().settled() {
            break;
        }
    }
    assert_eq!(reloaded.simulation.lighting().level([8, 80, 8]), 0);
    std::fs::write("validation/lighting-authority-lifecycle.json",serde_json::to_vec_pretty(&json!({"paused_without_players":true,"maximum_original_stages_per_cycle":2,"sky_epoch_gate":true,"edit_epoch_gate":true,"climate_preserved":true,"eviction_reallocation":true,"derived_reload":true,"idle_cycles":120,"idle_added_work":0,"component_level_declared_sky_change_not_gameplay_proof":true})).unwrap()).unwrap();
    reloaded.simulation.lighting_mut().serial = u64::MAX;
    reloaded.simulation.lighting_mut().invalidate_all();
    reloaded.update_lighting();
    assert_eq!(
        reloaded.simulation_error.as_deref(),
        Some("Logical light revision counter exhausted")
    );
    assert!(!reloaded.lighting_ready([0, 0]));
}

#[test]
fn light_revision_exhaustion_rejects_the_whole_publication_batch() {
    struct Air;
    impl World for Air {
        fn value(&self, _: [i32; 3]) -> u32 {
            0
        }
    }
    let mut state = State {
        serial: u64::MAX - 1,
        ..Default::default()
    };
    for key in [[0, 0], [1, 0]] {
        let chunk = state.ensure(key);
        chunk.phase = Phase::Ready;
        chunk.revision = 7;
        state.changed.insert(key);
    }
    state.pending.clear();
    state.step(&Air, 15, 0, &[]);
    assert_eq!(
        state.error(),
        Some("Logical light revision counter exhausted")
    );
    assert_eq!(state.serial, u64::MAX - 1);
    assert_eq!(state.changed.len(), 2);
    for key in [[0, 0], [1, 0]] {
        assert_eq!(state.chunks[&key].revision, 7);
        assert!(!state.ready(key));
        assert!(state.packet(key, 1).is_none());
    }
    let work = state.work.clone();
    state.step(&Air, 15, 2, &[]);
    assert_eq!(state.work, work);
    assert!(!state.settled());
}

#[test]
fn evicted_light_jobs_do_not_generate_sources_or_recreate_missing_chunks() {
    struct Air;
    impl World for Air {
        fn value(&self, _: [i32; 3]) -> u32 {
            0
        }
    }
    let mut state = State::default();
    state.ensure([0, 0]);
    state.chunks.clear();
    state.set([0, 65, 0], 15);
    assert_eq!(state.propagate_chunk(&Air, [0, 0]), (0, 0));
    state.ensure([1, 0]);
    state.chunks.clear();
    state.step(&Air, 15, 2, &[]);
    assert!(state.chunks.is_empty() && state.sources.is_empty());
    assert!(state.changed.is_empty());
    assert_eq!(state.serial, 0);
    assert!(state.settled());
}
