//! One candidate per region. Plan from undecorated surfaces, then stamp only the requested chunk.
use crate::{generation::continent_through_pass, geography::Geography, terrain::Chunk};
use bevy::math::{IVec2, IVec3, ivec2};
use sc_core::noise::{Random, hash};
use serde::Serialize;
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex, OnceLock},
};
mod buildings;

pub const REGION: i32 = 34;
const SEPARATION: i32 = 8;
#[cfg(test)]
const GRID: i32 = 4;
pub const ORIGIN: i32 = -192;
pub const WIDTH: i32 = 15 * 16;
pub const HEIGHT: i32 = 11 * 16;
pub const MID: IVec2 = ivec2(WIDTH / 2, HEIGHT / 2);
const RADIUS: i32 = 68;
pub const AXES: [IVec2; 4] = [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y];
pub const PLAZA: i32 = 11;
const MAX_RELIEF: i32 = 2;

fn random(seed: u32, p: IVec2) -> Random {
    Random::new(hash(
        seed ^ 10387312 ^ hash(p.x as u32) ^ hash(p.y as u32).rotate_left(13),
    ))
}

// Display samples: elevation in sixteenths of a block, climate, surface block.
pub fn pixel(y: f32, (t, h): (u8, u8), block: u16) -> u32 {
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
pub fn height(cell: u32) -> i32 {
    ((cell >> 4) & 255) as i32
}

#[derive(Serialize)]
pub struct Site {
    pub x: i32,
    pub z: i32,
    pub y: i32,
    relief: i32,
    water: bool,
}

impl Site {
    pub fn accepted(&self) -> bool {
        !self.water && self.relief <= MAX_RELIEF
    }
}

fn candidate(seed: u32, region: IVec2) -> IVec2 {
    let mut r = random(seed, region);
    region * REGION
        + ivec2(
            r.range(0, REGION - SEPARATION - 1),
            r.range(0, REGION - SEPARATION - 1),
        )
        + IVec2::splat(ORIGIN / 16 + SEPARATION / 2)
}

pub fn site(geo: &Geography, seed: u32, region: IVec2) -> Site {
    let k = candidate(seed, region);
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

pub fn terrain(geo: &Geography, seed: u32, center: IVec2) -> Vec<u32> {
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
pub struct Piece {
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

pub fn index(p: IVec2) -> usize {
    (p.x + p.y * WIDTH) as usize
}

struct Plan<'a> {
    ground: &'a mut dyn FnMut(IVec2) -> u32,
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
                let cell = (self.ground)(pos);
                if self.taken[i] || wet(cell) {
                    return false;
                }
                let y = height(cell);
                if y + 14 > super::GENERATION_HEIGHT {
                    return false;
                }
                lo = lo.min(y);
                hi = hi.max(y);
                if road {
                    for d in [IVec2::X, IVec2::Y] {
                        let next = pos + d;
                        if next.cmple(max).all() && (y - height((self.ground)(next))).abs() > 1 {
                            return false;
                        }
                    }
                } else if hi - lo > MAX_RELIEF {
                    return false;
                }
            }
        }
        if p.depth != 0 {
            let sill = height((self.ground)(p.at(0, 0)));
            if (sill - height((self.ground)(p.at(0, -1)))).abs() > 1 {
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

pub fn layout(seed: u32, center: IVec2, ground: &[u32]) -> Vec<Piece> {
    plan(seed, center, &mut |p| ground[index(p)])
}

fn plan(seed: u32, center: IVec2, ground: &mut dyn FnMut(IVec2) -> u32) -> Vec<Piece> {
    let mut plan = Plan {
        ground,
        taken: vec![false; (WIDTH * HEIGHT) as usize],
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

// Bound the cache per geography. A shared OnceLock lets parallel chunk jobs
// wait for the same survey without blocking unrelated sites on the cache lock.
#[derive(Default)]
struct Village {
    patches: HashMap<IVec2, Patch>,
    homes: Vec<House>,
    plaza: Option<IVec3>,
}

#[derive(Clone, Copy, Debug)]
pub struct House {
    pub door: IVec3,
    pub forward: IVec2,
    pub half_width: i32,
    pub depth: i32,
    pub eave: i32,
}

impl House {
    pub fn at(self, x: i32, y: i32, z: i32) -> IVec3 {
        let offset = self.forward * z + self.forward.perp() * x;
        self.door + IVec3::new(offset.x, y, offset.y)
    }
}

type Entry = (u32, IVec2, Arc<OnceLock<Village>>);

#[derive(Clone, Default)]
pub(crate) struct Cache(Arc<Mutex<VecDeque<Entry>>>);

impl Cache {
    fn get(&self, seed: u32, center: IVec2) -> Arc<OnceLock<Village>> {
        let mut cache = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((_, _, value)) = cache.iter().find(|(s, c, _)| *s == seed && *c == center) {
            return value.clone();
        }
        let value = Arc::new(OnceLock::new());
        cache.truncate(7);
        cache.push_front((seed, center, value.clone()));
        value
    }
}

struct Column {
    pos: IVec2,
    ground: i32,
    floor: i32,
    cells: [u32; 14],
}

#[derive(Default)]
struct Patch {
    columns: Vec<Column>,
    trees: Vec<(IVec2, i32, u16)>,
}

impl Patch {
    fn apply(&self, c: &mut Chunk) {
        for &(pos, y, id) in &self.trees {
            if matches!(c.id(pos.x, y, pos.y), 0 | 19 | 20 | 24 | 25 | 174 | 204) {
                c.set(pos.x, y, pos.y, id);
            }
        }
        for col in &self.columns {
            let (x, z) = (col.pos.x, col.pos.y);
            let top = c.top_y(x, z).unwrap_or(col.ground);
            for y in col.ground..col.floor {
                c.set(x, y, z, 5);
            }
            for y in col.floor..=top {
                c.set(x, y, z, 0);
            }
            for (dy, &v) in col.cells.iter().enumerate() {
                if v != 0 {
                    c.set_value(x, col.floor + dy as i32, z, v);
                }
            }
        }
    }
}

fn survey(geo: &Geography, seed: u32, center: IVec2) -> Village {
    let origin = center - MID;
    let mut surfaces = HashMap::<IVec2, [u32; 256]>::new();
    let mut sample = |p: IVec2| {
        let k = (origin + p) >> 4;
        let col = (p.x & 15) + (p.y & 15) * 16;
        surfaces.entry(k).or_insert_with(|| {
            let c = continent_through_pass(geo, seed, k, 3);
            std::array::from_fn(|i| surface(&c, i as i32 % 16, i as i32 / 16))
        })[col as usize]
    };
    let pieces = plan(seed, center, &mut sample);
    let mut result = Village::default();
    if pieces.is_empty() {
        return result;
    }
    for &piece in &pieces {
        if !matches!(piece.kind, "road" | "plaza" | "farm") {
            let (front, back, half_width) = piece.walls();
            let door = origin + piece.at(0, front);
            result.homes.push(House {
                door: IVec3::new(door.x, height(sample(piece.at(0, 0))), door.y),
                forward: piece.dir.into(),
                half_width,
                depth: back - front,
                eave: if piece.kind == "hall" { 5 } else { 4 },
            });
        }
        piece.build(&mut sample, |pos, ground, floor, cells| {
            if pos == MID {
                result.plaza = Some(IVec3::new(center.x, floor + 1, center.y));
            }
            let k = (origin + pos) >> 4;
            result.patches.entry(k).or_default().columns.push(Column {
                pos: pos & IVec2::splat(15),
                ground,
                floor,
                cells,
            });
        });
    }
    // Low garden trees, with crowns clipped to the same region as their roots.
    let mut rng = random(seed, center);
    for z in (4..HEIGHT - 11).step_by(9) {
        for x in (4..WIDTH - 11).step_by(9) {
            let p = ivec2(x + rng.range(0, 5), z + rng.range(0, 5));
            let distance = pieces
                .iter()
                .map(|piece| {
                    let (lo, hi) = piece.bounds();
                    (p - p.clamp(lo, hi)).abs().max_element()
                })
                .min();
            if !matches!(distance, Some(3..=9)) || (p - MID).abs().max_element() > RADIUS - 2 {
                continue;
            }
            let soil = sample(p);
            if !matches!(soil >> 20, 2 | 8) {
                continue;
            }
            for dy in 1..=6 {
                let radius: i32 = if dy < 3 {
                    0
                } else if dy < 5 {
                    2
                } else {
                    1
                };
                for dz in -radius..=radius {
                    for dx in -radius..=radius {
                        if dx.abs() + dz.abs() > 7 - dy {
                            continue;
                        }
                        let q = p + ivec2(dx, dz);
                        let id = if q == p && dy <= 4 { 9 } else { 12 };
                        result.patches.entry((origin + q) >> 4).or_default().trees.push((
                            q & IVec2::splat(15),
                            height(soil) + dy,
                            id,
                        ));
                    }
                }
            }
        }
    }
    result
}

fn region_at(k: IVec2) -> IVec2 {
    (k - IVec2::splat(ORIGIN / 16)).div_euclid(IVec2::splat(REGION))
}

fn center_for(seed: u32, k: IVec2) -> Option<IVec2> {
    let site = candidate(seed, region_at(k));
    ((k - site).abs().max_element() <= SEPARATION / 2).then_some(site * 16 + IVec2::splat(8))
}

/// Reuse the generated plaza floor, even if the well has since been edited.
pub fn plazas(
    terrain: &crate::terrain::Terrain,
    pos: IVec2,
    radius: i32,
) -> impl Iterator<Item = IVec3> {
    let lo = region_at((pos - IVec2::splat(radius)) >> 4);
    let hi = region_at((pos + IVec2::splat(radius)) >> 4);
    (lo.x..=hi.x).flat_map(move |x| {
        (lo.y..=hi.y).filter_map(move |z| {
            if terrain.flat || terrain.source.is_some() || terrain.replica {
                return None;
            }
            let center = candidate(terrain.seed, ivec2(x, z)) * 16 + IVec2::splat(8);
            if (pos - center).abs().max_element() > radius {
                return None;
            }
            let geo = terrain.geography();
            let entry = geo.settlements.get(terrain.seed, center);
            entry
                .get_or_init(|| survey(geo, terrain.seed, center))
                .plaza
        })
    })
}

pub fn housing(terrain: &crate::terrain::Terrain, k: IVec2) -> Option<(IVec2, Vec<House>)> {
    if terrain.flat || terrain.source.is_some() || terrain.replica {
        return None;
    }
    let center = center_for(terrain.seed, k)?;
    let geo = terrain.geography();
    let entry = geo.settlements.get(terrain.seed, center);
    let village = entry.get_or_init(|| survey(geo, terrain.seed, center));
    (!village.homes.is_empty()).then(|| (center, village.homes.clone()))
}

pub(super) fn decorate(geo: &Geography, seed: u32, k: IVec2, chunk: &mut Chunk) {
    if let Some(center) = center_for(seed, k) {
        let entry = geo.settlements.get(seed, center);
        let village = entry.get_or_init(|| survey(geo, seed, center));
        if let Some(patch) = village.patches.get(&k) {
            super::decorate(geo, seed, k, chunk, true);
            patch.apply(chunk);
            return;
        }
    }
    super::decorate(geo, seed, k, chunk, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_chunks_match_the_atlas_across_seams_and_preserve_edits() {
        use crate::terrain::{Terrain, key};
        use bevy::math::ivec3;
        let seed = 42;
        let geo = Geography::new(seed, Default::default());
        let s = site(&geo, seed, ivec2(1, 2));
        assert!(s.accepted());
        let center = ivec2(s.x, s.z);
        let tiles = terrain(&geo, seed, center);
        let pieces = layout(seed, center, &tiles);
        let mut cells = Vec::new();
        for piece in &pieces {
            piece.build(
                |p| tiles[index(p)],
                |p, _, floor, column| {
                    let q = center - MID + p;
                    cells.push((ivec3(q.x, floor, q.y), column));
                },
            );
        }
        let mut keys: Vec<_> = cells.iter().map(|(p, _)| key(*p)).collect();
        keys.sort_by_key(|k| (k.x, k.y));
        keys.dedup();
        assert!(keys.len() > 4);
        let mut world = Terrain::new(seed, false);
        world.ensure_many(&keys);
        for (p, column) in cells {
            for (dy, value) in column.into_iter().enumerate() {
                assert_eq!(world.value(p + ivec3(0, dy as i32, 0)), value, "{p} + {dy}");
            }
        }
        assert!(world.storage().pending.is_empty());
        let lamp = ivec3(s.x, height(tiles[index(pieces[0].at(0, 0))]) + 4, s.z);
        assert_eq!(world.get(lamp), 17);
        world.edit(lamp, 0);
        world.chunks.remove(&key(lamp));
        world.ensure(key(lamp));
        assert_eq!(world.get(lamp), 0);
        assert_eq!(world.get(lamp - ivec3(0, 4, 0)), 18);
        let mut flat = Terrain::new(seed, true);
        flat.ensure(key(lamp));
        assert_eq!(flat.get(lamp), 0);
    }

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
                p.build(
                    |pos| ground[index(pos)],
                    |pos, _, y, column| {
                        assert!(
                            visited.insert(pos) && pos.cmpge(min).all() && pos.cmple(max).all()
                        );
                        assert_eq!(y, 70);
                        assert_ne!(column[0], 0);
                        for &cell in column.iter().filter(|&&cell| cell != 0) {
                            assert!(
                                crate::block_properties::profile(cell).is_some(),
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
                    },
                );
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
