//! Ordinary mining and bucket placement over both real transports. Scene writes
//! finish before Runtime; subsequent authority and replicas are read-only here.
use super::*;
use bevy::math::Vec3Swizzles;
fn replica(h: &Harness, peer: usize, p: IVec3) -> Option<u32> {
    let chunk = h.peers[peer].chunks.get(&key(p))?;
    let index = (p.y + 256 * ((p.x & 15) + 16 * (p.z & 15))) as u32;
    let mut offset = 0;
    for (n, v) in sc_world::terrain_wire::decode_chunk(&chunk.data).unwrap().network_runs() {
        if index < offset + n {
            return Some(v);
        }
        offset += n;
    }
    None
}
#[test]
fn terrain_support_normal_mining_and_magma_bucket_replicate_local_tcp_and_save() {
    for survival in [false, true] {
        for tcp in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("plants.server.json");
            let mut c = Core::open(
                Config {
                    natural_spawning: false,
                    seed: 42,
                    flat: true,
                    survival,
                    save: path.clone(),
                    source: None,
                },
                Catalog::load(std::path::Path::new("assets")).unwrap(),
            )
            .unwrap();
            for x in -8..=8 {
                for z in -8..=8 {
                    c.edit(IVec3::new(x, 89, z), 3);
                }
            }
            let sand = IVec3::new(0, 90, 0);
            c.edit(sand, 7);
            for y in 1..=3 {
                c.edit(sand + IVec3::Y * y, 127);
            }
            c.edit(sand + IVec3::X, 9);
            let mut tokens = Vec::new();
            for (i, name) in ["Miner", "Observer"].into_iter().enumerate() {
                let (id, token) = c.join(name.into(), None).unwrap();
                c.disconnect(id);
                let mut a = c.player(id).unwrap().saved();
                a.view.position = [0.5 + 5. * i as f32, 91.65, 3.5];
                a.view.level = 15.;
                a.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
                    a.view.position,
                )));
                a.view
                    .inventory
                    .slots
                    .fill(sc_world::inventory::Slot::default());
                a.view.inventory.add_slot(0, 115, 1);
                a.view.inventory.add_slot(1, 93, 1);
                a.view.selected = 0;
                c.put_player(a.view.id, a);
                tokens.push(token);
            }
            c.save().unwrap();
            let runtime = Runtime::new(
                c,
                Some("127.0.0.1:0".parse().unwrap()),
                Arc::new(AtomicBool::new(false)),
                None,
            )
            .unwrap();
            let mut h = Harness {
                runtime,
                peers: Vec::new(),
                _dir: dir,
            };
            let who = h.add(tcp, Some(tokens[0].clone())).unwrap();
            let other = h.add(!tcp, Some(tokens[1].clone())).unwrap();
            h.peers[other]
                .send(Intent::Input(Input::default()))
                .unwrap();
            for _ in 0..180 {
                if h.runtime.core.simulation.terrain().get(sand) == 0 {
                    break;
                }
                let eye = Vec3::from_array(h.peers[who].you.as_ref().unwrap().position);
                let d = sand.as_vec3() + Vec3::splat(0.5) - eye;
                let target = h.target(sand);
                h.peers[who]
                    .send(Intent::Input(Input {
                        axes: [0.; 3],
                        yaw: (-d.x).atan2(-d.z),
                        pitch: d.y.atan2(d.xz().length()),
                        target: Some(target),
                        dig: true,
                        active: true,
                        selected: 0,
                        ..Default::default()
                    }))
                    .unwrap();
                h.pump().unwrap();
            }
            assert_eq!(
                h.runtime.core.simulation.terrain().get(sand),
                0,
                "normal dig failed: survival={survival}, tcp={tcp}"
            );
            h.peers[who]
                .send(Intent::Input(Input {
                    active: true,
                    ..Default::default()
                }))
                .unwrap();
            h.wait(|h| {
                (1..=3).all(|y| h.runtime.core.simulation.terrain().get(sand + IVec3::Y * y) == 0)
                    && [who, other].iter().all(|&peer| {
                        (0..=3).all(|y| {
                            replica(h, peer, sand + IVec3::Y * y).is_some_and(|v| v & 1023 == 0)
                        })
                    })
            })
            .unwrap();
            assert_eq!(
                h.runtime
                    .core
                    .simulation
                    .pickables()
                    .filter(|p| p.value & 1023 == 127)
                    .map(|p| p.count)
                    .sum::<u32>(),
                3
            );
            let support = sand - IVec3::Y;
            let eye = Vec3::from_array(h.peers[who].you.as_ref().unwrap().position);
            let d = support.as_vec3() + Vec3::new(0.5, 1., 0.5) - eye;
            // Mining and use share the normal action cooldown. Hold ordinary
            // use inputs until the bucket is consumed, then release it so the
            // resulting empty bucket cannot immediately scoop the source back.
            for _ in 0..60 {
                if h.runtime
                    .core
                    .player(h.peers[who].id)
                    .unwrap()
                    .view
                    .inventory
                    .slots[1]
                    .value
                    & 1023
                    == 90
                {
                    break;
                }
                let target = h.target(support);
                h.peers[who]
                    .send(Intent::Input(Input {
                        yaw: (-d.x).atan2(-d.z),
                        pitch: d.y.atan2(d.xz().length()),
                        target: Some(target),
                        selected: 1,
                        use_item: true,
                        active: true,
                        ..Default::default()
                    }))
                    .unwrap();
                h.pump().unwrap();
            }
            h.peers[who]
                .send(Intent::Input(Input {
                    selected: 1,
                    active: true,
                    ..Default::default()
                }))
                .unwrap();
            let flame = sand + IVec3::X + IVec3::Y;
            let result = h.wait(|h| {
                h.runtime.core.simulation.terrain().get(sand) == 92
                    && h.runtime.core.simulation.terrain().get(flame) == 104
                    && [who, other]
                        .iter()
                        .all(|&peer| replica(h, peer, flame).is_some_and(|v| v & 1023 == 104))
            });
            assert!(
                result.is_ok(),
                "magma placement: source={}, fire={}, bucket={:?}, results={:?}",
                h.runtime.core.simulation.terrain().value(sand),
                h.runtime.core.simulation.terrain().value(flame),
                h.runtime
                    .core
                    .player(h.peers[who].id)
                    .unwrap()
                    .view
                    .inventory
                    .slots[1],
                h.peers[who]
                    .results
                    .iter()
                    .rev()
                    .take(4)
                    .collect::<Vec<_>>()
            );
            let seq = h.peers[who].send(Intent::Save).unwrap();
            h.wait(|h| h.peers[who].saved && h.peers[who].accepted(seq) == Some(true))
                .unwrap();
            let reloaded = Core::open(
                sc_sim::world_extensions::saved_config(&path).unwrap(),
                h.runtime.core.simulation.catalog().clone(),
            )
            .unwrap();
            assert_eq!(reloaded.simulation.terrain().get(flame), 104);
            assert!((1..=3).all(|y| reloaded.simulation.terrain().get(sand + IVec3::Y * y) != 127));
        }
    }
}
