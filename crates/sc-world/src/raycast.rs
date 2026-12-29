//! Original terrain ray modes, interaction boxes and face tie ordering.
use crate::{
    fluids,
    terrain::{RayHit, Terrain},
};
use bevy::math::{IVec3, Vec3};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Digging,
    DiggingWithWater,
    Interaction,
    Gathering,
}
impl Mode {
    fn bit(self) -> u8 {
        match self {
            Self::Digging | Self::DiggingWithWater => 1,
            Self::Interaction => 2,
            Self::Gathering => 4,
        }
    }
}
pub fn reach(survival: bool) -> f32 {
    if survival { 5. } else { 7.5 }
}
pub fn cross(id: u16) -> bool {
    matches!(id, 19 | 20 | 24 | 25 | 28 | 99 | 119 | 174 | 204)
}
pub fn ray_box(start: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let mut near = 0f32;
    let mut far = 15f32;
    for axis in 0..3 {
        if dir[axis] == 0. {
            if start[axis] < min[axis] || start[axis] > max[axis] {
                return None;
            }
        } else {
            let a = (min[axis] - start[axis]) / dir[axis];
            let b = (max[axis] - start[axis]) / dir[axis];
            near = near.max(a.min(b));
            far = far.min(a.max(b));
            if near > far {
                return None;
            }
        }
    }
    Some(near)
}
fn face(point: Vec3, min: Vec3, max: Vec3) -> usize {
    let candidates = [
        (3, (point.x - min.x).abs()),
        (1, (point.x - max.x).abs()),
        (5, (point.y - min.y).abs()),
        (4, (point.y - max.y).abs()),
        (2, (point.z - min.z).abs()),
        (0, (point.z - max.z).abs()),
    ];
    let mut best = candidates[0];
    for c in candidates.into_iter().skip(1) {
        if c.1 < best.1 {
            best = c;
        }
    }
    best.0
}
/// Original terrain segment query used by pickables, including zero-length point tests.
pub fn segment(world: &Terrain, start: Vec3, end: Vec3) -> Option<RayHit> {
    segment_matching(world, start, end, |value| {
        world.collidable[(value & 1023) as usize]
    })
}
pub fn segment_matching(
    world: &Terrain,
    start: Vec3,
    end: Vec3,
    accepts: impl Fn(u32) -> bool,
) -> Option<RayHit> {
    segment_filtered(world, start, end, true, accepts)
}
/// Raycast including air cells, used by fish to detect the water/air boundary.
pub fn segment_matching_with_air(
    world: &Terrain,
    start: Vec3,
    end: Vec3,
    accepts: impl Fn(u32) -> bool,
) -> Option<RayHit> {
    segment_filtered(world, start, end, false, accepts)
}
fn segment_filtered(
    world: &Terrain,
    start: Vec3,
    end: Vec3,
    skip_air: bool,
    accepts: impl Fn(u32) -> bool,
) -> Option<RayHit> {
    let length = (end - start).length();
    let delta = if length > 1000. {
        (end - start) / length * 1000.
    } else {
        end - start
    };
    let end = start + delta;
    let dir = if delta.length() > 0. {
        delta / delta.length()
    } else {
        Vec3::X
    };
    let mut cell = start.floor().as_ivec3();
    let last = end.floor().as_ivec3();
    let step = IVec3::new(
        i32::from(start.x < end.x) - i32::from(start.x > end.x),
        i32::from(start.y < end.y) - i32::from(start.y > end.y),
        i32::from(start.z < end.z) - i32::from(start.z > end.z),
    );
    let mut edge = Vec3::ZERO;
    let increment = Vec3::ONE / delta.abs();
    for i in 0..3 {
        edge[i] = if start[i] > end[i] {
            start[i] - start[i].floor()
        } else {
            start[i].floor() + 1. - start[i]
        } / delta[i].abs();
    }
    for _ in 0..6144 {
        let value = if world.replica && sc_core::is_valid_y(cell.y) {
            world.loaded_value(cell)?
        } else {
            world.value(cell)
        };
        if (value & 1023 != 0 || !skip_air) && accepts(value) {
            let p = start - cell.as_vec3();
            let mut best = None;
            for (box_index, b) in crate::shapes::boxes(value).iter().enumerate() {
                let min = Vec3::new(b[0], b[1], b[2]);
                let max = Vec3::new(b[3], b[4], b[5]);
                if let Some(d) = box_distance(p, dir, min, max)
                    && best
                        .as_ref()
                        .is_none_or(|(previous, _, _, _)| d < *previous)
                {
                    best = Some((d, min, max, box_index));
                }
            }
            if let Some((d, min, max, box_index)) = best
                && d <= length
            {
                let face = face(p + d * dir, min, max);
                let normal = [
                    IVec3::Z,
                    IVec3::X,
                    IVec3::NEG_Z,
                    IVec3::NEG_X,
                    IVec3::Y,
                    IVec3::NEG_Y,
                ][face];
                return Some(RayHit {
                    box_index,
                    cell,
                    adjacent: cell + normal,
                    face,
                    point: start + d * dir,
                    distance: d,
                });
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
    None
}
pub fn box_distance(p: Vec3, d: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    if p.cmpge(min).all() && p.cmple(max).all() {
        return Some(0.);
    }
    let mut distances = Vec3::splat(-1.);
    for i in 0..3 {
        if d[i] != 0. {
            if p[i] < min[i] {
                distances[i] = (min[i] - p[i]) / d[i];
            } else if p[i] > max[i] {
                distances[i] = (max[i] - p[i]) / d[i];
            }
        }
    }
    let axis = if distances.x > distances.y && distances.x > distances.z {
        0
    } else if distances.y > distances.x && distances.y > distances.z {
        1
    } else {
        2
    };
    let distance = distances[axis];
    if distance < 0. {
        return None;
    }
    for i in 0..3 {
        if i != axis {
            let n = p[i] + distance * d[i];
            if n < min[i] || n > max[i] {
                return None;
            }
        }
    }
    Some(distance)
}
pub fn cast(
    world: &Terrain,
    start: Vec3,
    direction: Vec3,
    mode: Mode,
    reach: f32,
) -> Option<RayHit> {
    cast_from_eye(world, start, direction, start, mode, reach)
}
pub fn cast_from_eye(
    world: &Terrain,
    start: Vec3,
    direction: Vec3,
    eye: Vec3,
    mode: Mode,
    reach: f32,
) -> Option<RayHit> {
    const NORMALS: [IVec3; 6] = [
        IVec3::Z,
        IVec3::X,
        IVec3::NEG_Z,
        IVec3::NEG_X,
        IVec3::Y,
        IVec3::NEG_Y,
    ];
    if !start.is_finite() || !direction.is_finite() || direction.length_squared() == 0. {
        return None;
    }
    let direction = direction.normalize();
    // Mining ray constructs a 15 m endpoint; terrain raycast normalizes its displacement again.
    let delta = direction * 15.;
    let dir = ((start + delta) - start).normalize();
    let mut cell = start.floor().as_ivec3();
    let step = dir.signum().as_ivec3();
    let increment = Vec3::ONE / dir.abs();
    let mut edge = Vec3::splat(f32::INFINITY);
    for axis in 0..3 {
        if dir[axis] != 0. {
            let boundary = cell[axis] as f32 + if step[axis] > 0 { 1. } else { 0. };
            edge[axis] = (boundary - start[axis]) / dir[axis];
        }
    }
    for _ in 0..64 {
        let value = if world.replica && sc_core::is_valid_y(cell.y) {
            world.loaded_value(cell)?
        } else {
            world.value(cell)
        };
        let id = (value & 1023) as u16;
        if id != 0
            && (world.ray_flags[id as usize] & mode.bit() != 0
                || mode == Mode::DiggingWithWater && fluids::is_water(id))
        {
            let origin = cell.as_vec3();
            let hit = crate::shapes::boxes(value)
                .iter()
                .enumerate()
                .filter_map(|(box_index, b)| {
                    let min = Vec3::new(b[0], b[1], b[2]);
                    let max = Vec3::new(b[3], b[4], b[5]);
                    ray_box(start - origin, dir, min, max)
                        .map(|distance| (distance, min, max, box_index))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((distance, min, max, box_index)) = hit {
                let reach_point = start + distance * direction;
                let local = start - origin + distance * dir;
                if (reach_point - eye).length_squared() <= reach * reach
                    && !(distance == 0.
                        && cross(id)
                        && direction.dot(cell.as_vec3() + Vec3::splat(0.5) - start) < 0.)
                {
                    let face = face(local, min, max);
                    return Some(RayHit {
                        box_index,
                        cell,
                        adjacent: cell + NORMALS[face],
                        face,
                        point: start + distance * dir,
                        distance,
                    });
                }
            }
        }
        let axis = if edge.x <= edge.y && edge.x <= edge.z {
            0
        } else if edge.y <= edge.z {
            1
        } else {
            2
        };
        if edge[axis] > 15. {
            return None;
        }
        cell[axis] += step[axis];
        edge[axis] += increment[axis];
    }
    None
}
pub fn is_match(item: Option<u32>) -> bool {
    item.is_some_and(|v| v & 1023 == 108)
}
pub fn block_mode(item: Option<u32>, dig: bool) -> Mode {
    if dig || is_match(item) {
        Mode::Digging
    } else if item.is_some_and(|v| v & 1023 == 178) {
        Mode::DiggingWithWater
    } else {
        Mode::Interaction
    }
}
pub fn action(
    world: &Terrain,
    start: Vec3,
    dir: Vec3,
    item: Option<u32>,
    dig: bool,
    survival: bool,
) -> Option<RayHit> {
    action_with_reach(world, start, dir, item, dig, reach(survival))
}

pub fn action_with_reach(
    world: &Terrain,
    start: Vec3,
    dir: Vec3,
    item: Option<u32>,
    dig: bool,
    reach: f32,
) -> Option<RayHit> {
    if !dig
        && item.is_some_and(|v| v & 1023 == 90)
        && let Some(hit) = cast(world, start, dir, Mode::Gathering, reach)
        && source(world.value(hit.cell)).is_some()
    {
        return Some(hit);
    }
    cast(world, start, dir, block_mode(item, dig), reach)
}
pub fn source(value: u32) -> Option<u16> {
    let id = (value & 1023) as u16;
    if fluids::max_level(id).is_some() && (value >> 14) & 15 == 0 {
        Some(if id == 92 { 93 } else { 91 })
    } else {
        None
    }
}
pub fn body_distance(
    start: Vec3,
    direction: Vec3,
    min: Vec3,
    max: Vec3,
    reach: f32,
) -> Option<f32> {
    let direction = crate::navigation::normalize(direction);
    let displacement = (start + direction * 15.) - start;
    let dir = crate::navigation::normalize(displacement);
    let distance = ray_box(start, dir, min - Vec3::splat(0.35), max + Vec3::splat(0.35))?;
    if (start + distance * direction - start).length_squared() <= reach * reach
        && crate::navigation::normalize((min + max) * 0.5 - start).dot(direction) > 0.7
    {
        Some(distance)
    } else {
        None
    }
}
pub fn select(terrain: Option<RayHit>, body: Option<f32>) -> (Option<RayHit>, bool) {
    let td = terrain.as_ref().map_or(f32::INFINITY, |h| h.distance);
    let bd = body.unwrap_or(f32::INFINITY);
    if bd < td {
        (None, true)
    } else if td < bd {
        (terrain, false)
    } else {
        (None, false)
    }
}
