//! Original natural group callbacks; creation stays behind the authority interface.
use crate::natural_spawn::{self as rules, Terrain};
use sc_core::noise::Random;
pub trait World: Terrain {
    fn extra_spawns(&self) -> &[rules::ExtraSpawnEntry] {
        &[]
    }
    fn count_template(&self, name: &str) -> usize;
    /// Validate/create the template before drawing yaw, just like CreateEntity.
    fn create(
        &mut self,
        template: &str,
        position: [f32; 3],
        constant: bool,
        random: &mut Random,
    ) -> bool;
}
pub(crate) fn adjusted(w: &impl World, name: &str, weight: f32) -> f32 {
    if w.count_template(name) > 8 {
        weight * 0.25
    } else {
        weight
    }
}

pub fn suitability(w: &impl World, kind: usize, point: [i32; 3]) -> f32 {
    adjusted(
        w,
        &rules::data().metadata[kind].name,
        rules::weight(kind, w.habitat(point)),
    )
}

pub fn extra_suitability(w: &impl World, entry: &rules::ExtraSpawnEntry, point: [i32; 3]) -> f32 {
    adjusted(w, &entry.template, entry.rule.suitable(w.habitat(point)))
}

pub fn spawn_extra(
    w: &mut impl World,
    random: &mut Random,
    entry: &rules::ExtraSpawnEntry,
    point: [i32; 3],
) -> usize {
    spawn_template(w, random, &entry.template, point, 1, (0, false), |w, p| {
        extra_suitability(w, entry, p)
    })
}

pub fn spawn_group(
    w: &mut impl World,
    random: &mut Random,
    kind: usize,
    template: &str,
    point: [i32; 3],
    count: i32,
) -> usize {
    let k = &rules::data().metadata[kind];
    spawn_template(
        w,
        random,
        template,
        point,
        count,
        (k.location, k.constant),
        |w, p| suitability(w, kind, p),
    )
}

fn spawn_template<W: World>(
    w: &mut W,
    random: &mut Random,
    template: &str,
    point: [i32; 3],
    mut count: i32,
    (location, constant): (u8, bool),
    suitability: impl Fn(&W, [i32; 3]) -> f32,
) -> usize {
    let mut added = 0;
    for attempt in 0..50 {
        if count <= 0 {
            break;
        }
        let mut p = point;
        if attempt > 0 {
            p[0] = p[0].wrapping_add(random.range(-8, 8));
            p[1] = p[1].wrapping_add(random.range(-4, 8));
            p[2] = p[2].wrapping_add(random.range(-8, 8));
        }
        if let Some(p) = rules::process_point(w, p, location)
            && suitability(w, p) > 0.
        {
            let x = p[0] as f32 + (0.4 + random.unit() * (0.6 - 0.4));
            let y = p[1] as f32 + 1.1;
            let z = p[2] as f32 + (0.4 + random.unit() * (0.6 - 0.4));
            if w.create(template, [x, y, z], constant, random) {
                added += 1;
                count -= 1;
            }
        }
    }
    added
}
pub fn spawn_kind(w: &mut impl World, r: &mut Random, kind: usize, p: [i32; 3]) -> usize {
    if matches!(kind, 6 | 7) {
        let total = r.range(3, 5);
        let bulls = r.range(1, 3).min(total);
        let (bull, cow) = if kind == 6 {
            ("Bull_Brown", "Cow_Brown")
        } else {
            ("Bull_Black", "Cow_Black")
        };
        return spawn_group(w, r, kind, bull, p, bulls)
            + spawn_group(w, r, kind, cow, p, total - bulls);
    }
    if kind == 14 {
        let t = w.habitat(p).temperature;
        let mut n = 0;
        for (name, chance) in [
            ("Horse_Black", 0.35),
            ("Horse_Bay", 0.5),
            ("Horse_Chestnut", 0.5),
        ] {
            if r.unit() < chance {
                n += spawn_group(w, r, kind, name, p, 1);
            }
        }
        if t > 8 && r.unit() < 0.3 {
            n += spawn_group(w, r, kind, "Horse_Palomino", p, 1);
        }
        if t < 8 && r.unit() < 0.3 {
            n += spawn_group(w, r, kind, "Horse_White", p, 1);
        }
        return n;
    }
    if kind == 32 {
        let name = if r.range(0, 1) == 0 {
            "Bear_Black"
        } else {
            "Bear_Brown"
        };
        return spawn_group(w, r, kind, name, p, 1);
    }
    if kind == 44 {
        let (mut dirt, mut sand) = (0, 0);
        // Keep the 5x5 scan sampling the central column.
        for _ in 0..25 {
            if w.cell(p) & 1023 == 18 {
                for y in (1..p[1]).rev() {
                    match w.cell([p[0], y, p[2]]) & 1023 {
                        2 => {
                            dirt += 1;
                            break;
                        }
                        7 => {
                            sand += 1;
                            break;
                        }
                        _ => {}
                    }
                }
            }
        }
        return spawn_group(
            w,
            r,
            kind,
            if dirt >= sand {
                "Ray_Brown"
            } else {
                "Ray_Yellow"
            },
            p,
            1,
        );
    }
    let template = match kind {
        0 => "Duck",
        1 => "Raven",
        2 => "Seagull",
        3 => "Pigeon",
        4 => "Sparrow",
        5 => "Wildboar",
        8 => "Bull_White",
        9 | 48 => "Wolf_Gray",
        10 | 49 => "Wolf_Coyote",
        11 | 50 => "Bear_Brown",
        12 | 51 | 52 => "Bear_Black",
        13 => "Bear_Polar",
        15 => "Camel",
        16 => "Donkey",
        17 => "Giraffe",
        18 => "Rhino",
        19 | 33 | 53 => "Tiger",
        20 => "Tiger_White",
        21 | 34 | 54 => "Lion",
        22 | 35 | 55 => "Jaguar",
        23 | 36 | 56 => "Leopard",
        24 => "Zebra",
        25 => "Gnu",
        26 => "Reindeer",
        27 => "Moose",
        28 => "Bison",
        29 => "Ostrich",
        30 => "Cassowary",
        31 | 37 | 57 => "Hyena",
        38 => "Shark_Bull",
        39 => "Shark_Tiger",
        40 => "Shark_GreatWhite",
        41 => "Barracuda",
        42 => "Bass_Sea",
        43 => "Bass_Freshwater",
        45 => "Piranha",
        46 => "Orca",
        47 => "Beluga",
        _ => panic!("Unknown original natural group"),
    };
    let count = match kind {
        4 | 15 | 17 | 24 | 25 | 29 | 31 | 43 | 54 | 57 => r.range(1, 2),
        9 | 10 | 26 | 48 | 49 => r.range(1, 3),
        27 => r.range(1, 1), // The original consumes a draw even for a one-element range.
        28 => r.range(1, 4),
        45 => r.range(2, 4),
        _ => 1,
    };
    spawn_group(w, r, kind, template, p, count)
}
