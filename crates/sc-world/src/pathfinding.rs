//! Original terrain A-star, heap ordering and six-ray path smoothing.
use sc_core::builtin::Json;
use crate::{
    navigation,
    terrain::{Terrain, key},
};
use bevy::math::{IVec3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
#[derive(Deserialize)]
struct Property {
    walk_zero: bool,
    ignore_door: bool,
    wrap: bool,
    boxes: Vec<Vec<[f32; 6]>>,
}
static DATA: Json<Vec<Property>> = Json::new(
    "pathfinding metadata",
    include_bytes!("../../../data/pathfinding24.json"),
)
.checked(|data: &Vec<Property>| {
    if data.len() != 1024 {
        return Err("Invalid packed pathfinding table");
    }
    Ok(())
});
pub fn validate_metadata() -> std::result::Result<(), &'static str> {
    DATA.validate()
}
fn property(value: u32) -> &'static Property {
    static DEFAULT: Property = Property {
        walk_zero: false,
        ignore_door: false,
        wrap: false,
        boxes: Vec::new(),
    };
    DATA.get()
        .ok()
        .and_then(|data| data.get((value & 1023) as usize))
        .unwrap_or(&DEFAULT)
}
pub fn extra_boxes(value: u32) -> Option<&'static [[f32; 6]]> {
    let p = property(value);
    let mut data = (value >> 14) as usize;
    if p.wrap {
        data &= 15;
    }
    p.boxes.get(data).map(Vec::as_slice)
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Search {
    pub start: Vec3,
    pub end: Vec3,
    pub size: Vec3,
    pub range: f32,
    pub budget: usize,
    pub ignore: bool,
    #[serde(default)]
    pub climb: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Result {
    pub completed: bool,
    pub progress: bool,
    pub cost: f32,
    pub checked: usize,
    /// End first, next waypoint at the end of the path buffer.
    pub path: Vec<Vec3>,
}
fn squared(v: Vec3) -> f32 {
    navigation::dot(v, v)
}
fn boxes(value: u32) -> &'static [[f32; 6]] {
    extra_boxes(value).unwrap_or_else(|| crate::shapes::boxes(value))
}
pub fn blocked(world: &Terrain, search: &Search, min: Vec3, max: Vec3) -> bool {
    let low = min.floor().as_ivec3();
    let high = max.floor().as_ivec3();
    for x in low.x..=high.x {
        for z in low.z..=high.z {
            if !world.chunks.contains_key(&key(IVec3::new(x, 0, z))) {
                continue;
            }
            for y in low.y.max(0)..=high.y.min(sc_core::WORLD_HEIGHT - 1) {
                let cell = IVec3::new(x, y, z);
                let value = world.value(cell);
                if value & 1023 == 0 {
                    continue;
                }
                if navigation::avoids(value) {
                    return true;
                }
                if navigation::block(value).collidable
                    && (!search.ignore || !property(value).ignore_door)
                {
                    let origin = cell.as_vec3();
                    for b in boxes(value) {
                        let lo = origin + Vec3::new(b[0], b[1], b[2]);
                        let hi = origin + Vec3::new(b[3], b[4], b[5]);
                        if max.cmpge(lo).all() && min.cmple(hi).all() {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}
pub fn neighbors(world: &Terrain, search: &Search, p: Vec3) -> Vec<Vec3> {
    let mut output = Vec::with_capacity(8);
    for (dx, dz) in [
        (1, 0),
        (-1, 0),
        (0, -1),
        (0, 1),
        (-1, -1),
        (1, -1),
        (1, 1),
        (-1, 1),
    ] {
        let (x, y, z) = (
            p.x.floor() as i32 + dx,
            p.y.floor() as i32,
            p.z.floor() as i32 + dz,
        );
        let value = world.value(IVec3::new(x, y, z));
        if navigation::avoids(value) {
            continue;
        }
        let mut feet = p.y;
        let mut sweep = p.y;
        let block = navigation::block(value);
        if block.collidable {
            let height = if property(value).walk_zero {
                0.
            } else {
                boxes(value).iter().fold(0_f32, |h, b| h.max(b[4]))
            };
            if height > 0.5 && (block.no_jump || block.no_smooth) {
                continue;
            }
            feet = y as f32 + height;
            sweep = y as f32 + height;
        } else {
            let mut found = false;
            let mut danger = false;
            for offset in (-4..=-1).rev() {
                let value = world.value(IVec3::new(x, y + offset, z));
                if navigation::avoids(value) {
                    danger = true;
                    break;
                }
                if navigation::block(value).collidable {
                    feet = (y + offset + 1) as f32;
                    found = true;
                    break;
                }
            }
            if danger || !found {
                if !danger
                    && search.climb
                    && (navigation::trunk_face(world, IVec3::new(x, y, z)).is_some()
                        || (y > 0
                            && navigation::trunk_face(world, IVec3::new(x, y - 1, z)).is_some()))
                {
                    feet = y as f32;
                } else {
                    continue;
                }
            }
        }
        let steps = if dx == 0 || dz == 0 { 2 } else { 3 };
        let start = Vec3::new(p.x, sweep + 0.01, p.z);
        let end = Vec3::new(x as f32 + 0.5, sweep + 0.01, z as f32 + 0.5);
        let delta = (1. / steps as f32) * (end - start);
        let half = Vec3::new(search.size.x / 2. - 0.01, 0., search.size.z / 2. - 0.01);
        let mut obstructed = false;
        for step in 1..=steps {
            let at = start + step as f32 * delta;
            if blocked(
                world,
                search,
                at - half,
                at + Vec3::new(half.x, search.size.y, half.z),
            ) {
                obstructed = true;
                break;
            }
        }
        if !obstructed {
            output.push(Vec3::new(x as f32 + 0.5, feet, z as f32 + 0.5));
        }
    }
    if search.climb {
        let here = IVec3::new(
            p.x.floor() as i32,
            (p.y + 0.01).floor() as i32,
            p.z.floor() as i32,
        );
        let half = Vec3::new(search.size.x / 2. - 0.01, 0., search.size.z / 2. - 0.01);
        let start = Vec3::new(p.x, p.y + 0.01, p.z);
        for (dy, trunk_cell) in [(1, here), (-1, here - IVec3::Y)] {
            let next_y = here.y + dy;
            if !(0..sc_core::WORLD_HEIGHT).contains(&next_y) {
                continue;
            }
            if navigation::trunk_face(world, trunk_cell).is_none()
                || navigation::avoids(world.value(IVec3::new(here.x, next_y, here.z)))
            {
                continue;
            }
            let dest = Vec3::new(here.x as f32 + 0.5, next_y as f32, here.z as f32 + 0.5);
            let end = dest + Vec3::Y * 0.01;
            let delta = 0.5 * (end - start);
            let clear = (1..=2).all(|step| {
                let at = start + step as f32 * delta;
                !blocked(
                    world,
                    search,
                    at - half,
                    at + Vec3::new(half.x, search.size.y, half.z),
                )
            });
            if clear {
                output.push(dest);
            }
        }
    }
    output
}
pub fn cost(search: &Search, a: Vec3, b: Vec3) -> f32 {
    0.999
        - 0.1
            * navigation::dot(
                navigation::normalize(b - a),
                navigation::normalize(search.end - a),
            )
}
pub fn heuristic(a: Vec3, b: Vec3) -> f32 {
    let x = (a.x - b.x).abs();
    let z = (a.z - b.z).abs();
    if x > z {
        1.41 * z + 1. * (x - z)
    } else {
        1.41 * x + 1. * (z - x)
    }
}
#[derive(Clone)]
struct Node {
    position: Vec3,
    // The root points to itself; every other node is linked when it is queued.
    previous: usize,
    heap_index: usize,
    f: f32,
    g: f32,
    h: f32,
}
fn position_key(p: Vec3) -> [u32; 3] {
    p.to_array().map(|v| if v == 0. { 0 } else { v.to_bits() })
}
fn heap_up(heap: &mut [usize], nodes: &mut [Node], mut pos: usize) {
    while pos > 0 {
        let parent = (pos - 1) / 2;
        if nodes[heap[parent]].f > nodes[heap[pos]].f {
            heap.swap(parent, pos);
            nodes[heap[parent]].heap_index = parent;
            nodes[heap[pos]].heap_index = pos;
            pos = parent;
        } else {
            break;
        }
    }
}
fn heap_pop(heap: &mut Vec<usize>, nodes: &mut [Node]) -> Option<usize> {
    let result = *heap.first()?;
    let end = heap.pop()?;
    if !heap.is_empty() {
        heap[0] = end;
        nodes[end].heap_index = 0;
        let mut pos = 0;
        loop {
            let mut next = pos;
            let left = 2 * pos + 1;
            let right = 2 * pos + 2;
            if left < heap.len() && nodes[heap[left]].f < nodes[heap[next]].f {
                next = left;
            }
            if right < heap.len() && nodes[heap[right]].f < nodes[heap[next]].f {
                next = right;
            }
            if next == pos {
                break;
            }
            heap.swap(next, pos);
            nodes[heap[next]].heap_index = next;
            nodes[heap[pos]].heap_index = pos;
            pos = next;
        }
    }
    Some(result)
}
fn build(nodes: &[Node], end: Option<usize>, checked: usize) -> Result {
    let mut result = Result {
        completed: true,
        checked,
        ..Default::default()
    };
    if let Some(mut at) = end {
        result.cost = nodes[at].g;
        while at != 0 {
            result.path.push(nodes[at].position);
            at = nodes[at].previous;
        }
    }
    result
}
pub fn raw_search(world: &Terrain, search: &Search) -> Result {
    let mut nodes = vec![Node {
        position: search.start,
        previous: 0,
        heap_index: 0,
        f: 0.,
        g: 0.,
        h: 0.,
    }];
    let mut open = HashMap::new();
    let mut closed = HashMap::new();
    let mut heap = vec![0];
    open.insert(position_key(search.start), 0);
    let mut best: Option<usize> = None;
    loop {
        let next = heap_pop(&mut heap, &mut nodes);
        let Some(at) = next else {
            return build(&nodes, best, closed.len());
        };
        if closed.len() >= search.budget {
            return build(&nodes, best, closed.len());
        }
        let p = nodes[at].position;
        if squared(p - search.end) <= search.range * search.range {
            return build(&nodes, Some(at), closed.len());
        }
        closed.insert(position_key(p), at);
        open.remove(&position_key(p));
        for position in neighbors(world, search, p) {
            let key = position_key(position);
            if closed.contains_key(&key) {
                continue;
            }
            let value = cost(search, p, position);
            if value == f32::INFINITY {
                continue;
            }
            let g = nodes[at].g + value;
            let mut h = heuristic(position, search.end);
            if search.climb {
                h += 0.85 * (position.y - search.end.y).abs();
            }
            // Preserve the source's current-node fallback selection, including
            // its comparison against the neighbor's heuristic.
            if at != 0 && best.is_none_or(|i| h < nodes[i].h) {
                best = Some(at);
            }
            if let Some(&id) = open.get(&key) {
                if g < nodes[id].g {
                    nodes[id].g = g;
                    nodes[id].f = g + nodes[id].h;
                    nodes[id].previous = at;
                    let pos = nodes[id].heap_index;
                    heap_up(&mut heap, &mut nodes, pos);
                }
            } else {
                let id = nodes.len();
                nodes.push(Node {
                    position,
                    previous: at,
                    heap_index: heap.len(),
                    f: g + h,
                    g,
                    h,
                });
                open.insert(key, id);
                heap.push(id);
                let pos = heap.len() - 1;
                heap_up(&mut heap, &mut nodes, pos);
            }
        }
    }
}
fn ray(world: &Terrain, start: Vec3, end: Vec3, support: bool) -> bool {
    let delta = end - start;
    let length = navigation::sqrt(squared(delta));
    let direction = navigation::normalize(delta);
    let mut cell = start.floor().as_ivec3();
    let last = end.floor().as_ivec3();
    let step = IVec3::new(
        i32::from(start.x < end.x) - i32::from(start.x > end.x),
        i32::from(start.y < end.y) - i32::from(start.y > end.y),
        i32::from(start.z < end.z) - i32::from(start.z > end.z),
    );
    let mut edge = Vec3::ZERO;
    let increment = Vec3::ONE / delta.abs();
    for axis in 0..3 {
        edge[axis] = if start[axis] > end[axis] {
            start[axis] - start[axis].floor()
        } else {
            start[axis].floor() + 1. - start[axis]
        } / delta[axis].abs();
    }
    for _ in 0..6144 {
        let value = world.value(cell);
        if value & 1023 != 0 || support {
            let accepts = navigation::avoids(value)
                || if support {
                    !navigation::block(value).collidable
                } else {
                    navigation::block(value).collidable
                };
            if accepts
                && boxes(value).iter().any(|b| {
                    crate::raycast::box_distance(
                        start - cell.as_vec3(),
                        direction,
                        Vec3::new(b[0], b[1], b[2]),
                        Vec3::new(b[3], b[4], b[5]),
                    )
                    .is_some_and(|d| d <= length)
                })
            {
                return true;
            }
        }
        let axis = if edge.x <= edge.y && edge.x <= edge.z {
            0
        } else if edge.y <= edge.x && edge.y <= edge.z {
            1
        } else {
            2
        };
        if cell[axis] == last[axis] {
            break;
        }
        edge[axis] += increment[axis];
        cell[axis] += step[axis];
    }
    false
}
pub fn passable(world: &Terrain, p1: Vec3, p2: Vec3, size: Vec3) -> bool {
    let start = Vec3::new(p1.x, p1.y + 0.5, p1.z);
    let end = Vec3::new(p2.x, p2.y + 0.5, p2.z);
    let d = end - start;
    let cross = Vec3::new(d.z, 0., -d.x);
    let side = (0.5 * size.x + 0.1) * navigation::normalize(cross);
    for support in [false, true] {
        for offset in [Vec3::ZERO, -side, side] {
            let offset = offset + if support { Vec3::NEG_Y } else { Vec3::ZERO };
            if ray(world, start + offset, end + offset, support) {
                return false;
            }
        }
    }
    true
}
pub fn search(world: &Terrain, request: &Search) -> Result {
    let mut result = raw_search(world, request);
    if result.path.len() >= 3 {
        for i in (1..=result.path.len() - 2).rev() {
            let vertical = request.climb
                && ((result.path[i + 1].y - result.path[i].y).abs() > 0.5
                    || (result.path[i].y - result.path[i - 1].y).abs() > 0.5);
            if !vertical && passable(world, result.path[i + 1], result.path[i - 1], request.size) {
                result.path.remove(i);
            }
        }
    }
    result
}
/// Source FIFO capacity and worker spacing, scheduled by the authority clock.
/// Original completion timing is wall-clock dependent; this is a declared
/// deterministic server adaptation, not an additional client control channel.
#[derive(Default)]
pub struct Scheduler {
    requests: VecDeque<(u64, Search)>,
    next: f64,
    pub completed: u64,
    pub rejected: u64,
    pub positions: u64,
}
impl Scheduler {
    pub fn len(&self) -> usize {
        self.requests.len()
    }
    pub fn is_empty(&self) -> bool {
        self.requests.is_empty()
    }
    pub fn queue(&mut self, id: u64, request: Search, result: &mut Result) {
        if self.requests.len() < 10 {
            result.completed = false;
            result.progress = true;
            self.requests.push_back((id, request));
        } else {
            *result = Result {
                completed: true,
                ..Default::default()
            };
            self.rejected += 1;
        }
    }
    pub fn poll(&mut self, world: &Terrain, time: f64) -> Option<(u64, Result)> {
        if time < self.next {
            return None;
        }
        let (id, request) = self.requests.pop_front()?;
        let result = search(world, &request);
        self.completed += 1;
        self.positions += result.checked as u64;
        self.next = time + 0.25;
        Some((id, result))
    }
}

#[cfg(test)]
mod heap_tests {
    use super::*;

    #[test]
    fn indexed_heap_retains_source_ties_and_decrease_key_positions() {
        let mut nodes = Vec::new();
        let mut heap = Vec::new();
        let check = |heap: &[usize], nodes: &[Node]| {
            for (position, &id) in heap.iter().enumerate() {
                assert_eq!(nodes[id].heap_index, position);
            }
        };
        for priority in [8., 4., 6., 2., 7., 3., 5., 1., 9., 0.] {
            let id = nodes.len();
            nodes.push(Node {
                position: Vec3::ZERO,
                previous: 0,
                heap_index: heap.len(),
                f: priority,
                g: 0.,
                h: 0.,
            });
            heap.push(id);
            let position = heap.len() - 1;
            heap_up(&mut heap, &mut nodes, position);
            check(&heap, &nodes);
        }
        nodes[8].f = -1.;
        let position = nodes[8].heap_index;
        heap_up(&mut heap, &mut nodes, position);
        check(&heap, &nodes);
        let mut order = Vec::new();
        while let Some(id) = heap_pop(&mut heap, &mut nodes) {
            order.push(id);
            check(&heap, &nodes);
        }
        assert_eq!(order, [8, 9, 7, 3, 5, 1, 6, 2, 4, 0]);
        assert!(heap_pop(&mut heap, &mut nodes).is_none());
        for (id, node) in nodes.iter_mut().enumerate().take(4) {
            node.f = 0.;
            node.heap_index = id;
            heap.push(id);
        }
        order.clear();
        while let Some(id) = heap_pop(&mut heap, &mut nodes) {
            order.push(id);
            check(&heap, &nodes);
        }
        assert_eq!(order, [0, 3, 2, 1]);
    }

    #[test]
    fn climbing_astar_ascends_trunk_walks_canopy_and_descends() {
        let mut world = Terrain::new(1, true);
        world.ensure(bevy::math::IVec2::ZERO);
        // Oak trunk (block 9) from y=65..=70 with open climb face at (1, 65..=70, 0).
        for y in 65..=70 {
            world.edit(IVec3::new(0, y, 0), 9);
        }
        // Leaf canopy (block 12) at y=70 around the trunk, extending west to (-2, 70, 0).
        for x in -2..=0 {
            for z in -1..=1 {
                if (x, z) != (0, 0) {
                    world.edit(IVec3::new(x, 70, z), 12);
                }
            }
        }
        let ground = Vec3::new(3.5, 65.01, 0.5);
        let canopy = Vec3::new(-1.5, 71.01, 0.5);
        let size = Vec3::new(0.8, 0.8, 0.8);

        let no_climb = search(
            &world,
            &Search {
                start: ground,
                end: canopy,
                size,
                range: 0.75,
                budget: 400,
                ignore: false,
                climb: false,
            },
        );
        assert!(
            no_climb
                .path
                .first()
                .is_none_or(|p| p.distance(canopy) > 1.0),
            "climb=false must not reach canopy: {no_climb:?}"
        );

        let up = search(
            &world,
            &Search {
                start: ground,
                end: canopy,
                size,
                range: 0.75,
                budget: 400,
                ignore: false,
                climb: true,
            },
        );
        assert!(
            up.path.first().is_some_and(|p| p.distance(canopy) <= 0.75),
            "climb=true should reach canopy: {up:?}"
        );
        assert!(
            up.path.windows(2).any(|w| (w[0].y - w[1].y).abs() > 0.5),
            "expected vertical trunk waypoints preserved after smoothing: {up:?}"
        );

        let down = search(
            &world,
            &Search {
                start: canopy,
                end: ground,
                size,
                range: 0.75,
                budget: 400,
                ignore: false,
                climb: true,
            },
        );
        assert!(
            down.path.first().is_some_and(|p| p.distance(ground) <= 0.75),
            "climb=true should descend from canopy to ground: {down:?}"
        );
    }
}
