//! Generate a local two-player stream with the native game encoder.
use bevy::math::{IVec2, Vec3};
use sc_sim::authority::{Config, Core};
use sc_transport::wire::Wire;
use sc_world::{catalog::Catalog, protocol::*, terrain_wire};
use std::{
    fs::File,
    io,
    net::{TcpListener, TcpStream},
    path::Path,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let mut core = Core::open(
        Config {
            seed: 42,
            flat: false,
            survival: true,
            natural_spawning: false,
            save: dir.path().join("world.json"),
            source: None,
        },
        Catalog::load(Path::new("assets"))?,
    )?;
    let (id, _) = core.join("One".into(), None)?;
    let (other, _) = core.join("Two".into(), None)?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let mut read = TcpStream::connect(listener.local_addr()?)?;
    let mut tx = Wire::new(listener.accept()?.0)?;
    let mut file = File::create_new(std::env::args_os().nth(1).ok_or("expected output path")?)?;
    let mut transfer = |size: usize| -> io::Result<()> {
        use io::Read;
        assert_eq!(
            io::copy(&mut (&mut read).take(size as u64), &mut file)?,
            size as u64
        );
        Ok(())
    };
    let origin = Vec3::from_array(core.player(id).ok_or("missing player")?.view.position);
    let center = sc_world::terrain::key(origin.floor().as_ivec3());
    let sy = (origin.y as u16) / 16;
    let band = sy.saturating_sub(10)..sy + 11;
    let mut frames = Vec::new();
    for seq in 1..=300_u64 {
        let t = seq as f32 * DT;
        let tick = core.tick();
        let input = Input {
            active: true,
            prediction_frame: seq,
            axes: [(t * 3.).sin(), 0., 0.],
            yaw: t.sin(),
            pitch: t.cos() * 0.15,
            aim: true,
            fire_weapon: seq % 6 == 0,
            ..Default::default()
        };
        let intent = Intent::Input(input.clone());
        transfer(tx.send_frame(&ClientMessage::Command {
            sequence: seq,
            tick,
            intent: intent.clone(),
        })?)?;
        core.command(id, seq, tick, intent)?;
        core.command(
            other,
            seq,
            tick,
            Intent::Input(Input {
                yaw: input.yaw + std::f32::consts::PI,
                ..input
            }),
        )?;
        core.step();
        if let Some(e) = &core.simulation_error {
            return Err(e.clone().into());
        }
        let snapshot = core.snapshot(id);
        assert!(matches!(
            &snapshot, ServerMessage::Snapshot { you, others, .. }
                if you.acknowledged == seq && others.len() == 1
        ));
        frames.push(snapshot);
    }
    tx.compress_output();
    for frame in &frames {
        transfer(tx.send_server(frame)?)?;
    }
    for i in 0..frames.len() as i32 {
        let k = center + IVec2::new(i % 20 - 10, i / 20 - 7);
        core.simulation.terrain_mut().ensure(k);
        let chunk = core.simulation.terrain().subscription(
            k,
            band.clone(),
            (k - center).abs().max_element() <= 2,
        );
        let data = terrain_wire::encode_chunk(&chunk);
        terrain_wire::decode_chunk(&data)?;
        transfer(tx.send_server(&ServerMessage::Chunk(ChunkData {
            key: k.to_array(),
            revision: 0,
            data,
        }))?)?;
    }
    Ok(())
}
