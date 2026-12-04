#[cfg(test)]
use crate::{
    campfire::{State, World},
    explosions::Request,
};
use bevy::math::IVec3;
#[cfg(test)]
use bevy::math::Vec3;
#[cfg(test)]
use serde::{Deserialize, Serialize};
#[cfg(test)]
use std::collections::BTreeMap;
#[derive(Deserialize)]
#[cfg(test)]
struct Reference {
    cases: Vec<Case>,
    fuels: Vec<Fuel>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Case {
    name: String,
    ticks: usize,
    data: u32,
    rain: f32,
    top: i32,
    dt: f32,
    actions: Vec<Action>,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Action {
    tick: usize,
    kind: String,
    value: Option<u32>,
    count: Option<i32>,
    point: Option<[i32; 3]>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Frame {
    tick: usize,
    time: f64,
    result: Option<bool>,
    cells: Vec<[i32; 4]>,
    systems: Vec<System>,
    random: u64,
    index: i32,
    volume: f32,
    sounds: Vec<Sound>,
    explosions: Vec<Request>,
}
#[derive(Deserialize, Debug, PartialEq)]
#[cfg(test)]
struct System {
    point: [i32; 3],
    position: [f32; 3],
    size: f32,
    distance: f32,
}
#[derive(Deserialize, Debug, PartialEq)]
#[cfg(test)]
struct Sound {
    name: String,
    volume: f32,
    pitch: f32,
    time: f64,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Fuel {
    value: u32,
    result: bool,
    next: u32,
    random: u64,
    explosions: Vec<Request>,
}
#[derive(Default)]
#[cfg(test)]
struct Grid {
    cells: BTreeMap<[i32; 3], u32>,
    rain: f32,
    top: i32,
    time: f64,
    sounds: Vec<Sound>,
    explosions: Vec<Request>,
}
#[cfg(test)]
impl World for Grid {
    fn value(&self, p: IVec3) -> u32 {
        self.cells.get(&p.to_array()).copied().unwrap_or(0)
    }
    fn change(&mut self, p: IVec3, value: u32) {
        self.cells.insert(p.to_array(), value);
    }
    fn destroy(&mut self, p: IVec3) {
        self.change(p, 0);
    }
    fn explode(&mut self, p: IVec3, value: u32) -> bool {
        let b = crate::explosions::properties(value);
        let pressure = b.pressure[((value >> 14) & 15) as usize];
        if pressure > 0. {
            self.explosions.push(Request {
                cell: p.to_array(),
                pressure,
                incendiary: b.incendiary,
                silent: false,
            });
            true
        } else {
            false
        }
    }
    fn precipitation(&self, _: IVec3) -> (f32, i32) {
        (self.rain, self.top + 1)
    }
    fn listener_squared(&self, p: IVec3) -> f32 {
        let d = p.as_vec3() - Vec3::new(17., 73., -11.);
        d.x * d.x + d.y * d.y + d.z * d.z
    }
    fn sound(&mut self, p: IVec3, increase: bool) {
        let d = self.listener_squared(p).sqrt();
        self.sounds.push(Sound {
            name: if increase {
                "Audio/BlockPlaced"
            } else {
                "Audio/Sizzles/Probe"
            }
            .into(),
            volume: if d > 3. {
                3. / (3. + 2. * (d - 3.))
            } else {
                1.
            },
            pitch: 0.,
            time: self.time
                + if increase {
                    0.
                } else {
                    f64::from((d / 120.).min(3.))
                },
        });
    }
}
#[derive(Default, Serialize)]
#[cfg(test)]
pub struct Report {
    pub cases: usize,
    pub snapshots: usize,
    pub fuels: usize,
    pub impacts: usize,
    pub differences: Vec<String>,
}
#[cfg(test)]
pub fn verify() -> Result<Report, String> {
    let profiles = crate::campfire::Profiles::load()?;
    let r: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        include_bytes!("../tests/fixtures/campfire24/reference.json.gz").as_slice(),
    ))
    .map_err(|e| e.to_string())?;
    let mut report = Report::default();
    let p = IVec3::new(0, 65, 0);
    for c in r.cases {
        report.cases += 1;
        let mut s = State::new(42);
        let mut g = Grid {
            rain: c.rain,
            top: c.top,
            ..Default::default()
        };
        for x in 0..3 {
            g.cells.insert([x, 64, 0], 3);
        }
        g.change(p, 209 | (c.data << 14));
        s.changed(p, g.value(p));
        s.process_modified(&profiles, &mut g);
        let mut frames = c.frames.into_iter().peekable();
        for tick in 0..=c.ticks {
            let mut result = None;
            for a in c.actions.iter().filter(|a| a.tick == tick) {
                match a.kind.as_str() {
                    "fuel" => {
                        result =
                            Some(s.fuel(&profiles, &mut g, p, a.value.unwrap(), a.count.unwrap()))
                    }
                    "support" => {
                        let q = p - IVec3::Y;
                        g.change(q, a.value.unwrap());
                        s.changed(q, g.value(q));
                    }
                    "write" => {
                        let q = IVec3::from_array(a.point.unwrap());
                        g.change(q, a.value.unwrap());
                        s.changed(q, g.value(q));
                    }
                    "discard" => s.discard(&mut g, [0, 0]),
                    _ => return Err("unknown campfire action".into()),
                }
            }
            if tick > 0 {
                g.time += f64::from(c.dt);
                s.update(
                    &mut g,
                    f64::from(c.dt) * tick as f64,
                    c.dt,
                    f64::from(c.dt) * tick as f64,
                    c.dt,
                );
            }
            s.process_modified(&profiles, &mut g);
            if frames.peek().is_some_and(|f| f.tick == tick) {
                let f = frames.next().unwrap();
                report.snapshots += 1;
                let systems: Vec<_> = s
                    .cells()
                    .map(|p| {
                        let v = g.value(IVec3::from_array(*p));
                        System {
                            point: *p,
                            position: (IVec3::from_array(*p).as_vec3() + Vec3::new(0.5, 0.15, 0.5))
                                .to_array(),
                            size: 0.2 + (0.5 - 0.2) * ((v >> 14) as f32 / 15.),
                            distance: 256.,
                        }
                    })
                    .collect();
                let cells: Vec<_> = f
                    .cells
                    .iter()
                    .map(|v| {
                        [
                            v[0],
                            v[1],
                            v[2],
                            g.value(IVec3::new(v[0], v[1], v[2])) as i32,
                        ]
                    })
                    .collect();
                for (field, ok) in [
                    ("time", g.time == f.time),
                    ("result", result == f.result),
                    ("cells", cells == f.cells),
                    ("systems", systems == f.systems),
                    ("random", s.random.state() == f.random),
                    ("index", s.index == f.index),
                    ("volume", s.volume == f.volume),
                    ("sounds", g.sounds == f.sounds),
                    ("explosions", g.explosions == f.explosions),
                ] {
                    if !ok && report.differences.len() < 15 {
                        report
                            .differences
                            .push(format!("{} tick {tick} {field}", c.name));
                    }
                }
            }
        }
    }
    for f in r.fuels {
        report.fuels += 1;
        let mut s = State::new(42);
        let mut g = Grid::default();
        g.change(p, 209 | (3 << 14));
        s.changed(p, g.value(p));
        let result = s.fuel(&profiles, &mut g, p, f.value, 1);
        if (result != f.result
            || g.value(p) != f.next
            || s.random.state() != f.random
            || g.explosions != f.explosions)
            && report.differences.len() < 15
        {
            report.differences.push(format!("fuel {}", f.value));
        }
    }
    #[derive(Deserialize)]
    struct Impacts {
        cases: Vec<Impact>,
    }
    #[derive(Deserialize)]
    struct Impact {
        data: u32,
        value: u32,
        kind: String,
        count: i32,
        removed_before: bool,
        removed_after: bool,
        next: u32,
        random: u64,
        explosions: Vec<Request>,
    }
    let impacts: Impacts =
        serde_json::from_str(include_str!("../tests/fixtures/campfire24/impacts.json"))
            .map_err(|e| e.to_string())?;
    for f in impacts.cases {
        report.impacts += 1;
        let mut s = State::new(42);
        let mut g = Grid::default();
        g.change(p, 209 | (f.data << 14));
        s.generated(p, g.value(p));
        let removed = f.removed_before
            || s.fuel(
                &profiles,
                &mut g,
                p,
                f.value,
                if f.kind == "Pickable" { f.count } else { 1 },
            );
        if (removed != f.removed_after
            || g.value(p) != f.next
            || s.random.state() != f.random
            || g.explosions != f.explosions)
            && report.differences.len() < 15
        {
            report
                .differences
                .push(format!("impact {}", report.impacts));
        }
    }
    Ok(report)
}
pub fn prepare_course(core: &mut crate::authority::Core) -> Result<(), String> {
    crate::fire_parity::prepare_course(core)?;
    for x in -1..=1 {
        core.edit(IVec3::new(x, 65, 1), 0);
    }
    core.simulation.clear_tables();
    core.simulation
        .set_spawn_point([0.5, 65. + crate::locomotion::EYE, 4.5]);
    for (x, data) in [(-2, 1), (0, 3), (2, 15), (4, 0)] {
        core.edit(IVec3::new(x, 65, 0), 209 | (data << 14));
    }
    let course_spawn = core.simulation.spawn_point();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |a| {
            a.view.position = course_spawn;
            a.view.yaw = 0.;
            a.view.pitch = -0.35;
            a.body = None;
            a.view.inventory = crate::inventory::Inventory::default();
            for (i, value, count) in [
                (0, 9, 16),
                (1, 85, 16),
                (2, 209, 8),
                (3, 21, 16),
                (4, 105, 8),
            ] {
                a.view.inventory.add_slot(i, value, count);
            }
            a.view.selected = 0;
        })?;
    }
    core.save()
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_campfire() {
        let r = super::verify().unwrap();
        assert!(r.differences.is_empty(), "{:?}", r.differences);
    }
}
