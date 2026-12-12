//! The Runtime remains read only after initial private scene construction.
use super::*;
use serde_json::json;
fn setup(survival: bool, tcp: bool) -> (Harness, usize, usize) {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival,
            save: dir.path().join("lighting.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    let mut tokens = Vec::new();
    for name in ["Lighting player", "Lighting observer"] {
        let (id, t) = c.join(name.into(), None).unwrap();
        c.disconnect(id);
        tokens.push(t);
    }
    sc_validation::electric_course::prepare(&mut c).unwrap();
    c.simulation.time_mut().calendar.mode = 2;
    for player_id in c.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        c.simulation
            .configure_player(player_id, |a| {
                assert!(a.view.inventory.add_slot(6, 31, 16));
            })
            .unwrap();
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
    for p in 0..2 {
        inventory_command(&mut h, p, Intent::Input(Input::default()), true).unwrap();
    }
    drive(
        &mut h,
        who,
        |_| Input::default(),
        |h| {
            h.runtime.core.simulation.lighting().settled()
                && h.peers.iter().all(|p| p.lights.contains_key(&IVec2::ZERO))
        },
    );
    assert_eq!(
        h.runtime
            .core
            .simulation
            .time()
            .calendar
            .view(h.runtime.core.simulation.time().elapsed)
            .moon,
        4
    );
    assert_eq!(
        sc_world::lighting::sky(
            h.runtime
                .core
                .simulation
                .time()
                .calendar
                .view(h.runtime.core.simulation.time().elapsed)
                .sky,
            4
        ),
        0
    );
    (h, who, other)
}
fn observed(h: &Harness, p: usize, cell: IVec3) -> Option<Target> {
    let c = h.peers[p].chunks.get(&key(cell))?;
    let index = (cell.y + 256 * ((cell.x & 15) + 16 * (cell.z & 15))) as u32;
    let mut at = 0;
    for (n, value) in sc_world::terrain_wire::decode_chunk(&c.data).unwrap().network_runs() {
        if index < at + n {
            return Some(Target {
                cell: cell.to_array(),
                value,
                revision: c.revision,
            });
        }
        at += n;
    }
    None
}
fn aim(h: &Harness, p: usize, cell: IVec3, use_item: bool, dig: bool, slot: u8) -> Input {
    let eye = Vec3::from_array(h.peers[p].you.as_ref().unwrap().position);
    let height = if cell.y == 64 { 0.9999 } else { 0.1 };
    let d = cell.as_vec3() + Vec3::new(0.5, height, 0.5) - eye;
    Input {
        active: true,
        selected: slot,
        yaw: (-d.x).atan2(-d.z),
        pitch: (d.y / d.length()).asin(),
        target: observed(h, p, cell),
        use_item,
        dig,
        ..Default::default()
    }
}
#[track_caller]
fn drive(
    h: &mut Harness,
    p: usize,
    mut input: impl FnMut(&Harness) -> Input,
    done: impl Fn(&Harness) -> bool,
) {
    for i in 0..1600 {
        if i % 4 == 0 {
            let request = input(h);
            h.peers[p].send(Intent::Input(request)).unwrap();
        }
        h.pump().unwrap();
        if done(h) {
            return;
        }
    }
    let request = input(h);
    let eye = Vec3::from_array(h.peers[p].you.as_ref().unwrap().position);
    let dir = Vec3::new(
        -request.yaw.sin() * request.pitch.cos(),
        request.pitch.sin(),
        -request.yaw.cos() * request.pitch.cos(),
    );
    std::fs::write("target/lighting-runtime-debug.json",serde_json::to_vec_pretty(&json!({"input":request,"you":h.peers[p].you,"actor":h.runtime.core.player(h.peers[p].id),"core_cell":h.runtime.core.simulation.terrain().value(IVec3::new(0,65,2)),"ray":sc_world::raycast::cast(h.runtime.core.simulation.terrain(),eye,dir,sc_world::raycast::Mode::Digging,5.).map(|r|(r.cell.to_array(),r.face,r.distance)),"game_time":h.runtime.core.simulation.time().calendar.game_time,"physical_revision":h.runtime.core.revision(),"lamp":h.runtime.core.simulation.terrain().value(IVec3::new(3,65,0)),"light_levels":h.peers.iter().map(|p|p.lights.get(&IVec2::ZERO).map(|l|l.revision)).collect::<Vec<_>>()})).unwrap()).unwrap();
    panic!(
        "Lighting runtime timeout tick={} work={:?} ready={} peer_lights={:?}",
        h.runtime.core.tick(),
        h.runtime.core.simulation.lighting().work,
        h.runtime.core.simulation.lighting().settled(),
        h.peers.iter().map(|p| p.lights.len()).collect::<Vec<_>>()
    );
}
fn level(h: &Harness, p: usize, cell: IVec3) -> Option<u8> {
    let packet = h.peers[p].lights.get(&key(cell))?;
    let index = (cell.y + 256 * ((cell.x & 15) + 16 * (cell.z & 15))) as u32;
    let mut at = 0;
    for (n, l) in packet.decode().unwrap().to_runs() {
        if index < at + n {
            return Some(l);
        }
        at += n;
    }
    None
}
fn settled(h: &Harness) -> bool {
    h.runtime.core.simulation.lighting().settled()
        && h.runtime.core.simulation.terrain().light_dirty.is_empty()
}
fn save(h: &mut Harness) {
    for p in 0..2 {
        inventory_command(h, p, Intent::Input(Input::default()), true).unwrap();
    }
    h.peers[0].saved = false;
    inventory_command(h, 0, Intent::Save, true).unwrap();
    h.wait(|h| h.peers[0].saved).unwrap();
}
fn restart(h: Harness, tcp: bool) -> Harness {
    let cfg = h.runtime.core.launch_config();
    let cat = h.runtime.core.simulation.catalog().clone();
    let tokens: Vec<_> = h.peers.iter().map(|p| p.token.clone()).collect();
    let Harness {
        runtime,
        peers,
        _dir,
    } = h;
    drop(peers);
    drop(runtime);
    let c = Core::open(cfg, cat).unwrap();
    assert!(c.simulation.lighting().chunks.is_empty());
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
        _dir,
    };
    h.add(tcp, Some(tokens[0].clone())).unwrap();
    h.add(!tcp, Some(tokens[1].clone())).unwrap();
    for p in 0..2 {
        inventory_command(&mut h, p, Intent::Input(Input::default()), true).unwrap();
    }
    h
}
#[test]
fn lighting_authority_ordinary_torch_place_remove_and_actual_restart_local_tcp_modes() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let (mut h, who, other) = setup(survival, tcp);
            let cell = IVec3::new(0, 65, 2);
            let floor = cell - IVec3::Y;
            let neighbor = cell + IVec3::X;
            assert_eq!(level(&h, who, neighbor), Some(0));
            let physical = h.runtime.core.simulation.chunk_revisions()[&IVec2::ZERO];
            let before = h.peers[who].you.as_ref().unwrap().inventory.slot(6).count;
            drive(
                &mut h,
                who,
                |h| aim(h, who, floor, true, false, 6),
                |h| observed(h, who, cell).is_some_and(|t| t.value & 1023 == 31),
            );
            drive(
                &mut h,
                who,
                |h| aim(h, who, cell, false, false, 6),
                |h| {
                    settled(h)
                        && level(h, who, neighbor) == Some(14)
                        && level(h, other, neighbor) == Some(14)
                },
            );
            assert_eq!(
                h.runtime
                    .core
                    .simulation
                    .lighting()
                    .level(neighbor.to_array()),
                14
            );
            assert_eq!(
                h.peers[who].you.as_ref().unwrap().inventory.slot(6).count,
                if survival { before - 1 } else { before }
            );
            let after = h.runtime.core.simulation.chunk_revisions()[&IVec2::ZERO];
            assert!(after > physical);
            for p in 0..2 {
                inventory_command(&mut h, p, Intent::Input(Input::default()), true).unwrap();
            }
            drive(&mut h, who, |_| Input::default(), settled);
            let time = h.runtime.core.simulation.time().elapsed;
            let work = h.runtime.core.simulation.lighting().work.clone();
            let serial = h.runtime.core.simulation.lighting().serial;
            for _ in 0..120 {
                h.pump().unwrap();
            }
            assert_eq!(h.runtime.core.simulation.time().elapsed, time);
            assert_eq!(h.runtime.core.simulation.lighting().work, work);
            assert_eq!(h.runtime.core.simulation.lighting().serial, serial);
            assert_eq!(
                h.runtime.core.simulation.chunk_revisions()[&IVec2::ZERO],
                after
            );
            save(&mut h);
            let saved: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&h.runtime.core.storage.save).unwrap())
                    .unwrap();
            assert!(saved.get("lighting").is_none());
            h = restart(h, tcp);
            drive(
                &mut h,
                who,
                |_| Input::default(),
                |h| {
                    settled(h)
                        && level(h, who, neighbor) == Some(14)
                        && level(h, other, neighbor) == Some(14)
                },
            );
            assert_eq!(h.runtime.core.simulation.terrain().value(cell) & 1023, 31);
            drive(
                &mut h,
                who,
                |h| aim(h, who, cell, false, true, 5),
                |h| observed(h, who, cell).is_some_and(|t| t.value & 1023 == 0),
            );
            drive(
                &mut h,
                who,
                |h| aim(h, who, floor, false, false, 5),
                |h| {
                    settled(h)
                        && level(h, who, neighbor) == Some(0)
                        && level(h, other, neighbor) == Some(0)
                },
            );
            assert_eq!(
                h.runtime
                    .core
                    .simulation
                    .lighting()
                    .level(neighbor.to_array()),
                0
            );
            drive(
                &mut h,
                who,
                |h| aim(h, who, floor, true, false, 6),
                |h| observed(h, who, cell).is_some_and(|t| t.value == (31 | (4 << 14))),
            );
            drive(
                &mut h,
                who,
                |h| aim(h, who, cell, false, false, 6),
                |h| {
                    settled(h)
                        && level(h, who, neighbor) == Some(14)
                        && level(h, other, neighbor) == Some(14)
                },
            );
            // Aim at the floor's exposed front face, outside the narrow torch box.
            drive(
                &mut h,
                who,
                |h| {
                    let mut request = aim(h, who, floor, false, true, 5);
                    let eye = Vec3::from_array(h.peers[who].you.as_ref().unwrap().position);
                    let d = floor.as_vec3() + Vec3::new(0.85, 0.9999, 0.5) - eye;
                    request.yaw = (-d.x).atan2(-d.z);
                    request.pitch = (d.y / d.length()).asin();
                    request
                },
                |h| observed(h, who, floor).is_some_and(|t| t.value == 0),
            );
            drive(
                &mut h,
                who,
                |h| aim(h, who, floor, false, false, 5),
                |h| {
                    settled(h)
                        && observed(h, who, cell).is_some_and(|t| t.value == 0)
                        && level(h, who, neighbor) == Some(0)
                        && level(h, other, neighbor) == Some(0)
                },
            );
            // Apply the exact production presentation decoder to the observed packets.
            let mut replica = Terrain::new(42, true);
            replica.replica = true;
            let chunk = h.peers[who].chunks[&IVec2::ZERO].clone();
            let revision = chunk.revision;
            sc_client::client::apply_chunk(&mut replica, chunk).unwrap();
            sc_client::client::apply_light(
                &mut replica,
                Some(revision),
                h.peers[who].lights[&IVec2::ZERO].clone(),
            )
            .unwrap();
            assert!(replica.lights.contains_key(&IVec2::ZERO));
            reports.push(json!({"survival":survival,"owner_tcp":tcp,"observer_tcp":!tcp,"normal_place_light_15_neighbor_14":true,"normal_dig_clears_propagated_light":true,"support_removal_detaches_and_clears_light":true,"paused_120_cycles_no_light_or_clock_work":true,"physical_revision_only_changes_for_edits":true,"actual_restart_rebuilds_derived_light":true,"production_replica_decoder":true,"post_runtime_injection":false}));
        }
    }
    std::fs::write(
        "validation/lighting-authority-torch.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
#[test]
fn lighting_authority_real_switch_and_dynamic_bulb_local_tcp_modes() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let (mut h, who, other) = setup(survival, tcp);
            let switch = IVec3::new(0, 65, 0);
            let lamp = IVec3::new(3, 65, 0);
            let neighbor = lamp + IVec3::Y;
            assert_eq!(level(&h, who, neighbor), Some(0));
            let input = aim(&h, who, switch, true, false, 0);
            inventory_command(&mut h, who, Intent::Input(input), true).unwrap();
            drive(
                &mut h,
                who,
                |h| aim(h, who, switch, false, false, 0),
                |h| {
                    settled(h)
                        && level(h, who, neighbor) == Some(14)
                        && level(h, other, neighbor) == Some(14)
                },
            );
            assert_eq!(
                sc_world::lighting::emitted(h.runtime.core.simulation.terrain().value(lamp)),
                15
            );
            let input = aim(&h, who, switch, true, false, 0);
            inventory_command(&mut h, who, Intent::Input(input), true).unwrap();
            drive(
                &mut h,
                who,
                |h| aim(h, who, switch, false, false, 0),
                |h| {
                    settled(h)
                        && level(h, who, neighbor) == Some(0)
                        && level(h, other, neighbor) == Some(0)
                },
            );
            assert_eq!(
                sc_world::lighting::emitted(h.runtime.core.simulation.terrain().value(lamp)),
                0
            );
            reports.push(json!({"survival":survival,"owner_tcp":tcp,"normal_switch_electricity_data_light_chain":true,"two_replicas_on_14_off_0":true,"post_runtime_injection":false}));
        }
    }
    std::fs::write(
        "validation/lighting-authority-bulb.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
