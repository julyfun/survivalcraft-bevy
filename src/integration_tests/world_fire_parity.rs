use sc_render::{
    campfire_particles::{Particle, Pool},
    world_fire_effects::{Emitters, Kind},
};
use sc_audio::{fire_sound::Scan, sound_settings};
use bevy::math::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Default, Serialize)]
pub struct Report {
    pub lifecycle_steps: usize,
    pub draw_queries: usize,
    pub furnace_frames: usize,
    pub furnace_particle_states: usize,
    pub sound_cases: usize,
    pub sound_frames: usize,
    pub mix_frames: usize,
    pub differences: Vec<String>,
}
pub fn verify() -> Result<Report, String> {
    #[derive(Deserialize)]
    struct Ref {
        lifecycle: Vec<Life>,
        draws: Vec<Draw>,
        position: [f32; 3],
        size: f32,
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Life {
        action: String,
        systems: Vec<System>,
        registered: usize,
        old_registered: bool,
        old_stopped: bool,
    }
    #[derive(Debug, PartialEq, Deserialize)]
    struct System {
        point: [i32; 3],
        position: [f32; 3],
        size: f32,
        distance: f32,
        same_as_added: bool,
    }
    #[derive(Deserialize)]
    struct Draw {
        distance: f32,
        position: [f32; 3],
        camera: [f32; 3],
        forward: [f32; 3],
        visible: bool,
    }
    #[derive(Deserialize)]
    struct Frame {
        dt: f32,
        visible: bool,
        stopped: bool,
        finished: bool,
        age: f32,
        generate: f32,
        random: u64,
        particles: Vec<Particle>,
    }
    let r: Ref = serde_json::from_reader(flate2::read::GzDecoder::new(
        include_bytes!("../../tests/fixtures/worldfire24/furnace.json.gz").as_slice(),
    ))
    .map_err(|e| e.to_string())?;
    let mut report = Report::default();
    let mut emitters = Emitters::default();
    let mut cells = BTreeMap::new();
    let mut old = None;
    for f in r.lifecycle {
        report.lifecycle_steps += 1;
        match f.action.as_str() {
            "added_hot" | "generated_hot" => {
                cells.insert([0, 65, 0], Kind::Furnace);
            }
            "removed_hot" | "discard" => cells.clear(),
            _ => {}
        }
        emitters.sync(&cells);
        if f.action == "added_hot" {
            old = emitters.items.first().map(|e| e.serial);
        }
        let systems: Vec<_> = emitters
            .items
            .iter()
            .map(|e| System {
                point: e.point,
                position: e.pool.position.to_array(),
                size: e.pool.size,
                distance: e.pool.distance,
                same_as_added: Some(e.serial) == old,
            })
            .collect();
        let registered = emitters.items.len();
        let old_registered = emitters.items.iter().any(|e| Some(e.serial) == old);
        let old_stopped = emitters
            .items
            .iter()
            .any(|e| Some(e.serial) == old && e.pool.stopped);
        if systems != f.systems
            || registered != f.registered
            || old_registered != f.old_registered
            || old_stopped != f.old_stopped
        {
            report
                .differences
                .push(format!("furnace lifecycle {}", f.action));
        }
    }
    for f in r.draws {
        let mut p = Pool::new(42, Vec3::from_array(f.position), r.size);
        p.distance = f.distance;
        report.draw_queries += 1;
        if p.draw(Vec3::from_array(f.camera), Vec3::from_array(f.forward)) != f.visible {
            report
                .differences
                .push(format!("draw {}", report.draw_queries));
        }
    }
    let mut p = Pool::new(42, Vec3::from_array(r.position), r.size);
    p.distance = 16.;
    for f in r.frames {
        p.visible = f.visible;
        p.stopped = f.stopped;
        let done = p.simulate(f.dt);
        report.furnace_frames += 1;
        report.furnace_particle_states += 10;
        if (done != f.finished
            || p.age != f.age
            || p.generate != f.generate
            || p.random.state() != f.random
            || p.particles != f.particles)
            && report.differences.len() < 10
        {
            report
                .differences
                .push(format!("furnace frame {}", report.furnace_frames));
        }
    }
    #[derive(Deserialize)]
    struct SoundRef {
        cases: Vec<Case>,
        mix_frames: Vec<MixFrame>,
    }
    #[derive(Deserialize)]
    struct MixFrame {
        dt: f32,
        settings_volume: f32,
        target: f32,
        volume: f32,
        playing: bool,
        reset: f32,
    }
    #[derive(Deserialize)]
    struct Case {
        count: usize,
        actions: Vec<Action>,
        frames: Vec<SoundFrame>,
    }
    #[derive(Deserialize)]
    struct Action {
        tick: usize,
        point: [i32; 3],
        value: u32,
    }
    #[derive(Deserialize)]
    struct SoundFrame {
        tick: usize,
        dt: f32,
        listener: [f32; 3],
        copy: Vec<[i32; 3]>,
        index: usize,
        remainder: f32,
        intensity: f32,
        volume: f32,
    }
    let r: SoundRef = serde_json::from_reader(flate2::read::GzDecoder::new(
        include_bytes!("../../tests/fixtures/worldfire24/sound.json.gz").as_slice(),
    ))
    .map_err(|e| e.to_string())?;
    for c in r.cases {
        let mut scan = Scan::default();
        report.sound_cases += 1;
        for n in 0..c.count {
            scan.set([(n % 16) as i32, 65, (n / 16) as i32], true);
        }
        for f in c.frames {
            for a in c.actions.iter().filter(|a| a.tick == f.tick) {
                scan.set(a.point, a.value & 1023 == 104);
            }
            scan.update(f.dt, Vec3::from_array(f.listener));
            report.sound_frames += 1;
            for (field, ok) in [
                ("copy", scan.copy == f.copy),
                ("index", scan.index == f.index),
                ("remainder", scan.remainder == f.remainder),
                ("intensity", scan.intensity == f.intensity),
                ("volume", scan.volume == f.volume),
            ] {
                if !ok && report.differences.len() < 10 {
                    report
                        .differences
                        .push(format!("sound {} frame {} {field}", c.count, f.tick));
                }
            }
        }
    }
    let mut volume = 0.;
    for f in r.mix_frames {
        let (v, playing) = sound_settings::mix_ambient(volume, f.target, f.dt, f.settings_volume);
        volume = v;
        report.mix_frames += 1;
        if (v != f.volume || playing != f.playing || f.reset != 0.) && report.differences.len() < 10
        {
            report
                .differences
                .push(format!("mix frame {}", report.mix_frames));
        }
    }
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_world_fire_effects() {
        let r = super::verify().unwrap();
        assert!(r.differences.is_empty(), "{:?}", r.differences);
    }
}
