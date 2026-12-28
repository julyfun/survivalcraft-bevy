//! Standalone settlement planner. Build its offline atlas with tools/settlement.py.
use bevy::math::{IVec2, ivec2};
use sc_core::noise::{Random, hash};
use sc_world::{generation::continent_through_pass, geography::Geography, terrain::Chunk};
use serde::Serialize;
use serde_json::json;
use std::collections::VecDeque;

#[path = "settlement/buildings.rs"]
mod buildings;
#[path = "settlement/scene.rs"]
mod scene;

const REGION: i32 = 34;
const SEPARATION: i32 = 8;
const GRID: i32 = 4;
const ORIGIN: i32 = -192;
const WIDTH: i32 = 15 * 16;
const HEIGHT: i32 = 11 * 16;
const MID: IVec2 = ivec2(WIDTH / 2, HEIGHT / 2);
const RADIUS: i32 = 68;
const AXES: [IVec2; 4] = [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y];
const PLAZA: i32 = 11;
const MAX_RELIEF: i32 = 2;

fn random(seed: u32, p: IVec2) -> Random {
    Random::new(hash(
        seed ^ 10387312 ^ hash(p.x as u32) ^ hash(p.y as u32).rotate_left(13),
    ))
}

// Display samples: elevation in sixteenths of a block, climate, surface block.
fn pixel(y: f32, (t, h): (u8, u8), block: u16) -> u32 {
    (y * 16.) as u32 | (t as u32) << 12 | (h as u32) << 16 | (block as u32) << 20
}

fn surface(chunk: &Chunk, x: i32, z: i32) -> u32 {
    let y = chunk.top_y(x, z).unwrap_or_default();
    pixel(
        y as f32,
        chunk.climate[(x + 16 * z) as usize],
        chunk.id(x, y, z),
    )
}

fn wet(cell: u32) -> bool {
    matches!(cell >> 20, 18 | 92)
}
fn height(cell: u32) -> i32 {
    ((cell >> 4) & 255) as i32
}

#[derive(Serialize)]
struct Site {
    x: i32,
    z: i32,
    y: i32,
    relief: i32,
    water: bool,
}

impl Site {
    fn accepted(&self) -> bool {
        !self.water && self.relief <= MAX_RELIEF
    }
}

fn site(geo: &Geography, seed: u32, region: IVec2) -> Site {
    let mut r = random(seed, region);
    let k = region * REGION
        + ivec2(
            r.range(0, REGION - SEPARATION - 1),
            r.range(0, REGION - SEPARATION - 1),
        )
        + IVec2::splat(ORIGIN / 16 + SEPARATION / 2);
    let p = k * 16 + IVec2::splat(8);
    let chunk = continent_through_pass(geo, seed, k, 3);
    let y = height(surface(&chunk, 8, 8));
    let (mut lo, mut hi, mut water) = (y, y, false);
    let half = PLAZA / 2;
    for z in 8 - half..=8 + half {
        for x in 8 - half..=8 + half {
            let cell = surface(&chunk, x, z);
            lo = lo.min(height(cell));
            hi = hi.max(height(cell));
            water |= wet(cell);
        }
    }
    Site {
        x: p.x,
        z: p.y,
        y,
        relief: hi - lo,
        water,
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn overview(seed: u32) -> String {
    let geo = Geography::new(seed, Default::default());
    let span = REGION * GRID * 16;
    let mut tiles = Vec::with_capacity((span * span / 16) as usize);
    for z in (ORIGIN..ORIGIN + span).step_by(4) {
        for x in (ORIGIN..ORIGIN + span).step_by(4) {
            let (x, z) = (x as f32, z as f32);
            let y = geo.height(x, z, geo.shore(x, z));
            let water = y < geo.continent().ocean_level() as f32;
            tiles.push(pixel(y, geo.climate(x, z), if water { 18 } else { 0 }));
        }
    }
    let mut sites = Vec::new();
    for z in 0..GRID {
        for x in 0..GRID {
            let s = site(&geo, seed, ivec2(x, z));
            sites.push(json!({"site":s,"ok":s.accepted()}));
        }
    }
    json!({"tiles":tiles,"origin":ORIGIN,"span":span,"grid":GRID,"sites":sites}).to_string()
}

fn terrain(geo: &Geography, seed: u32, center: IVec2) -> Vec<u32> {
    let mut tiles = vec![0; (WIDTH * HEIGHT) as usize];
    for cz in 0..HEIGHT / 16 {
        for cx in 0..WIDTH / 16 {
            let k = (center - MID) / 16 + ivec2(cx, cz);
            let chunk = continent_through_pass(geo, seed, k, 3);
            for z in 0..16 {
                for x in 0..16 {
                    tiles[((16 * cz + z) * WIDTH + 16 * cx + x) as usize] = surface(&chunk, x, z);
                }
            }
        }
    }
    tiles
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
struct Piece {
    kind: &'static str,
    // First cell inside the incoming socket. Local +Z points into the piece.
    door: [i32; 2],
    dir: [i32; 2],
    width: i32,
    length: i32,
    depth: u8,
}

impl Piece {
    fn at(self, side: i32, along: i32) -> IVec2 {
        let d = IVec2::from(self.dir);
        IVec2::from(self.door) + d * along + d.perp() * side
    }

    fn bounds(self) -> (IVec2, IVec2) {
        let a = self.at(-self.width / 2, 0);
        let b = self.at(self.width / 2, self.length - 1);
        (a.min(b), a.max(b))
    }
}

fn index(p: IVec2) -> usize {
    (p.x + p.y * WIDTH) as usize
}

struct Plan<'a> {
    ground: &'a [u32],
    taken: Vec<bool>,
    pieces: Vec<Piece>,
}

impl Plan<'_> {
    fn place(&mut self, p: Piece) -> bool {
        let (min, max) = p.bounds();
        if (min - MID).min_element() < -RADIUS || (max - MID).max_element() > RADIUS {
            return false;
        }
        let road = p.kind == "road";
        let mut lo = 255;
        let mut hi = 0;
        for z in min.y..=max.y {
            for x in min.x..=max.x {
                let pos = ivec2(x, z);
                let i = index(pos);
                let cell = self.ground[i];
                if self.taken[i] || wet(cell) {
                    return false;
                }
                let y = height(cell);
                lo = lo.min(y);
                hi = hi.max(y);
                if road {
                    for d in [IVec2::X, IVec2::Y] {
                        let next = pos + d;
                        if next.cmple(max).all() && (y - height(self.ground[index(next)])).abs() > 1
                        {
                            return false;
                        }
                    }
                } else if hi - lo > MAX_RELIEF {
                    return false;
                }
            }
        }
        if p.depth != 0 {
            let sill = height(self.ground[index(p.at(0, 0))]);
            if (sill - height(self.ground[index(p.at(0, -1))])).abs() > 1 {
                return false;
            }
        }
        for z in min.y..=max.y {
            for x in min.x..=max.x {
                self.taken[index(ivec2(x, z))] = true;
            }
        }
        self.pieces.push(p);
        true
    }
}

// Width, depth and relative weight. Every building faces the parent street.
const LOTS: &[(&str, i32, i32, i32)] = &[
    ("cottage", 7, 7, 6),
    ("hall", 11, 9, 2),
    ("smith", 9, 7, 3),
    ("farm", 9, 11, 5),
    ("store", 7, 9, 3),
    ("hut", 5, 5, 3),
];

fn layout(seed: u32, center: IVec2, ground: &[u32]) -> Vec<Piece> {
    let mut plan = Plan {
        ground,
        taken: vec![false; ground.len()],
        pieces: Vec::new(),
    };
    if !plan.place(Piece {
        kind: "plaza",
        door: (MID - IVec2::Y * (PLAZA / 2)).to_array(),
        dir: [0, 1],
        width: PLAZA,
        length: PLAZA,
        depth: 0,
    }) {
        return Vec::new();
    }
    let mut rng = random(seed, center);
    let mut sockets = VecDeque::from(AXES.map(|d| (MID + d * (PLAZA / 2 + 1), d, 1)));
    while let Some((door, dir, depth)) = sockets.pop_front() {
        let mut length = 13 + 4 * rng.range(0, 2);
        while length >= 7 {
            let p = Piece {
                kind: "road",
                door: door.to_array(),
                dir: dir.to_array(),
                width: 3,
                length,
                depth,
            };
            if plan.place(p) {
                if depth < 4 {
                    let end = p.at(0, length - 2);
                    let side = if rng.range(0, 1) == 0 {
                        dir.perp()
                    } else {
                        -dir.perp()
                    };
                    // Straight, corner, T, crossroads or dead end.
                    let mask = match rng.range(0, 9) {
                        0 => 0,
                        1..=2 => 1,
                        3..=4 => 2,
                        5..=7 => 3,
                        8 => 6,
                        _ => 7,
                    };
                    for (bit, d) in [(1, dir), (2, side), (4, -side)] {
                        if mask & bit != 0 {
                            sockets.push_back((end + 2 * d, d, depth + 1));
                        }
                    }
                }
                break;
            }
            length -= 4;
        }
    }
    // Reserve all streets before fitting frontages into the remaining space.
    let total = LOTS.iter().map(|l| l.3).sum::<i32>();
    for i in 1..plan.pieces.len() {
        let road = plan.pieces[i];
        for side in [-1, 1] {
            let dir = IVec2::from(road.dir).perp() * side;
            let mut x = rng.range(0, 2);
            while x + 5 <= road.length {
                let mut roll = rng.range(1, total + 3);
                let Some(&(kind, width, length, _)) = LOTS.iter().find(|l| {
                    roll -= l.3;
                    roll <= 0
                }) else {
                    x += 5;
                    continue;
                };
                let door = road.at(2 * side, x + width / 2);
                if x + width <= road.length
                    && plan.place(Piece {
                        kind,
                        door: door.to_array(),
                        dir: dir.to_array(),
                        width,
                        length,
                        depth: road.depth + 1,
                    })
                {
                    x += width + 1;
                } else {
                    x += 1;
                }
            }
        }
    }
    plan.pieces
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn detail(seed: u32, region: u32) -> String {
    let geo = Geography::new(seed, Default::default());
    let s = site(
        &geo,
        seed,
        ivec2(region as i32 % GRID, region as i32 / GRID),
    );
    let center = ivec2(s.x, s.z);
    let tiles = terrain(&geo, seed, center);
    let pieces = layout(seed, center, &tiles);
    json!({"tiles":tiles,"pieces":pieces,"width":WIDTH,"plaza":PLAZA}).to_string()
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn village_mesh(seed: u32, x: i32, z: i32, tiles: &[u32]) -> Vec<f32> {
    let center = ivec2(x, z);
    scene::mesh(seed, center, tiles, &layout(seed, center, tiles))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotated_templates_fill_their_lots_and_leave_an_open_aisle() {
        let ground = vec![pixel(70., (9, 10), 8); (WIDTH * HEIGHT) as usize];
        for &(kind, width, length, _) in LOTS {
            for dir in AXES {
                let p = Piece {
                    kind,
                    door: MID.to_array(),
                    dir: dir.to_array(),
                    width,
                    length,
                    depth: 1,
                };
                let (min, max) = p.bounds();
                let mut visited = std::collections::HashSet::new();
                p.build(&ground, |pos, y, column| {
                    assert!(visited.insert(pos) && pos.cmpge(min).all() && pos.cmple(max).all());
                    assert_eq!(y, 70);
                    assert_ne!(column[0], 0);
                    for &cell in column.iter().filter(|&&cell| cell != 0) {
                        assert!(
                            sc_world::block_properties::profile(cell).is_some(),
                            "{kind}: {cell}"
                        );
                    }
                    if kind != "farm" && (0..length - 2).any(|i| p.at(0, i) == pos) {
                        assert!(
                            matches!(column[1] & 1023, 0 | 208) && column[2] == 0,
                            "{kind}"
                        );
                        assert!(column[3..].iter().any(|&v| v != 0));
                    }
                });
                assert_eq!(visited.len(), (width * length) as usize);
            }
        }
    }

    #[test]
    fn placement_excludes_water_steep_plazas_and_disconnected_doors() {
        let land = pixel(70., (9, 10), 8);
        let mut ground = vec![land; (WIDTH * HEIGHT) as usize];
        for hazard in [pixel(70., (9, 10), 18), pixel(73., (9, 10), 8)] {
            ground[index(MID + ivec2(5, 5))] = hazard;
            assert!(layout(42, MID, &ground).is_empty());
            ground[index(MID + ivec2(5, 5))] = land;
            ground[index(MID + ivec2(6, 0))] = hazard;
            assert!(
                !layout(42, MID, &ground)
                    .iter()
                    .any(|p| p.door == (MID + ivec2(6, 0)).to_array())
            );
            ground[index(MID + ivec2(6, 0))] = land;
        }
    }

    #[test]
    fn seeded_footprints_match_the_world_and_connect_without_overlaps() {
        for seed in [42, 1, u32::MAX] {
            let geo = Geography::new(seed, Default::default());
            let s = (0..GRID * GRID)
                .map(|i| site(&geo, seed, ivec2(i % GRID, i / GRID)))
                .find(Site::accepted);
            let Some(s) = s else {
                panic!("No site on seed {seed}")
            };
            let center = ivec2(s.x, s.z);
            let ground = terrain(&geo, seed, center);
            assert_eq!(height(ground[index(MID)]), s.y);
            let pieces = layout(seed, center, &ground);
            assert_eq!(pieces, layout(seed, center, &ground));
            assert!(pieces.iter().any(|p| p.kind != "road" && p.kind != "plaza"));
            let mut occupied = std::collections::HashMap::new();
            for p in pieces {
                if p.depth > 0 {
                    assert!(matches!(
                        occupied.get(&p.at(0, -1)),
                        Some(&"plaza" | &"road")
                    ));
                    assert!(
                        (height(ground[index(p.at(0, -1))]) - height(ground[index(p.at(0, 0))]))
                            .abs()
                            <= 1
                    );
                }
                for z in 0..p.length {
                    for x in -p.width / 2..=p.width / 2 {
                        let q = p.at(x, z);
                        assert!(!wet(ground[index(q)]));
                        assert!(occupied.insert(q, p.kind).is_none());
                    }
                }
            }
        }
    }
}
