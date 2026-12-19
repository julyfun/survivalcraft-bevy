//! Ordered, budgeted delta wire codec for pickables and projectiles.
//! Only accepted frames advance the per-connection baseline.
use crate::{
    explosions::{length, normalized},
    pickables::Pickable,
    projectiles::{Profiles, Projectile},
    wire_codec::{
        decode_base64, encode_base64, read_varint, read_zigzag, write_varint, write_zigzag,
    },
};
use bevy::math::{Quat, Vec3};
use std::{
    collections::{BTreeMap, HashSet},
    f32::consts::TAU,
};

pub const PICKABLE_RADIUS: f32 = 56.;
pub const PROJECTILE_RADIUS: f32 = 80.;
/// Raw binary payload cap (~16 KiB after Base64 + JSON envelope).
pub const MAX_PACKET_BYTES: usize = 12 * 1024;

const HEADER_RESERVE: usize = 1 + 6 * 3;
const PICK_SCALE: f64 = 64.;
const PROJ_SCALE: f64 = 32.;
const PICK_DEADZONE: f64 = 0.75 / PICK_SCALE;
const PROJ_DEADZONE: f64 = 0.75 / PROJ_SCALE;
const ORIENT_SCALE: f32 = 1024.;
const ALIGN_DEADZONE: i16 = 16;
const ROT_DOT_THRESHOLD: f32 = 0.9995;

const SEC_PICK_REM: u8 = 1 << 0;
const SEC_PICK_ADD: u8 = 1 << 1;
const SEC_PICK_UPD: u8 = 1 << 2;
const SEC_PROJ_REM: u8 = 1 << 3;
const SEC_PROJ_ADD: u8 = 1 << 4;
const SEC_PROJ_UPD: u8 = 1 << 5;
const SEC_PICK_MASK: u8 = SEC_PICK_REM | SEC_PICK_ADD | SEC_PICK_UPD;
const SEC_PROJ_MASK: u8 = SEC_PROJ_REM | SEC_PROJ_ADD | SEC_PROJ_UPD;

const PICK_ADD_STUCK: u8 = 1 << 0;
const PICK_ADD_COUNT: u8 = 1 << 1;
const PICK_ADD_NO_SPAWN_SCALE: u8 = 1 << 2;

const UPD_X: u8 = 1 << 0;
const UPD_Y: u8 = 1 << 1;
const UPD_Z: u8 = 1 << 2;
const PICK_UPD_COUNT: u8 = 1 << 3;
const PICK_UPD_STUCK: u8 = 1 << 4;
const PICK_UPD_STUCK_SOME: u8 = 1 << 5;

const PROJ_ADD_ORIENT: u8 = 1 << 0;
const PROJ_UPD_ORIENT: u8 = 1 << 3;

fn quantize_axis(v: f32, scale: f64) -> i64 {
    if v.is_finite() {
        (f64::from(v) * scale).round().clamp(-1e15, 1e15) as i64
    } else {
        0
    }
}

fn quantize_pos(pos: [f32; 3], scale: f64) -> [i64; 3] {
    pos.map(|v| quantize_axis(v, scale))
}

fn dequantize_pos(q: [i64; 3], scale: f64) -> [f32; 3] {
    q.map(|v| (v as f64 / scale) as f32)
}

fn next_pos_with_deadzone(pos: [f32; 3], prev: [i64; 3], scale: f64, deadzone: f64) -> [i64; 3] {
    let mut out = prev;
    for i in 0..3 {
        let cur = if pos[i].is_finite() {
            f64::from(pos[i])
        } else {
            0.
        };
        if (cur - prev[i] as f64 / scale).abs() > deadzone {
            out[i] = quantize_axis(pos[i], scale);
        }
    }
    out
}

fn pos_delta_mask(next: [i64; 3], prev: [i64; 3]) -> u8 {
    let mut mask = 0u8;
    for (i, bit) in [UPD_X, UPD_Y, UPD_Z].into_iter().enumerate() {
        if next[i] != prev[i] {
            mask |= bit;
        }
    }
    mask
}

fn write_pos_deltas(out: &mut Vec<u8>, mask: u8, next: [i64; 3], prev: [i64; 3]) {
    for (i, bit) in [UPD_X, UPD_Y, UPD_Z].into_iter().enumerate() {
        if mask & bit != 0 {
            write_zigzag(out, next[i] - prev[i]);
        }
    }
}

fn read_pos_deltas(bytes: &mut &[u8], mask: u8, qpos: &mut [i64; 3]) -> Result<(), String> {
    for (i, bit) in [UPD_X, UPD_Y, UPD_Z].into_iter().enumerate() {
        if mask & bit != 0 {
            let d = read_zigzag(bytes)?;
            qpos[i] = qpos[i].checked_add(d).ok_or("Entity position overflow")?;
        }
    }
    Ok(())
}

fn orient_to_quat(o: [i16; 3]) -> Quat {
    let r = Vec3::from_array(unpack_orient(o));
    let angle = length(r);
    if angle > 1e-4 {
        Quat::from_axis_angle(normalized(r), angle)
    } else {
        Quat::IDENTITY
    }
}

fn pack_orient(p: &Projectile, align: bool) -> [i16; 3] {
    let v = if align {
        let vel = Vec3::from_array(p.velocity);
        if length(vel) > 1e-4 {
            normalized(vel)
        } else {
            Vec3::ZERO
        }
    } else {
        let r = Vec3::from_array(p.rotation);
        let angle = length(r);
        if angle > 1e-4 {
            let wrapped = angle.rem_euclid(TAU);
            if wrapped > std::f32::consts::PI {
                -normalized(r) * (TAU - wrapped)
            } else if wrapped > 1e-4 {
                normalized(r) * wrapped
            } else {
                Vec3::ZERO
            }
        } else {
            Vec3::ZERO
        }
    };
    v.to_array()
        .map(|c| (c * ORIENT_SCALE).round().clamp(-32000., 32000.) as i16)
}

fn unpack_orient(o: [i16; 3]) -> [f32; 3] {
    o.map(|c| f32::from(c) / ORIENT_SCALE)
}

fn orient_changed(a: [i16; 3], b: [i16; 3], align: bool) -> bool {
    if align {
        (0..3).any(|i| (i32::from(a[i]) - i32::from(b[i])).abs() > i32::from(ALIGN_DEADZONE))
    } else {
        orient_to_quat(a).dot(orient_to_quat(b)).abs() < ROT_DOT_THRESHOLD
    }
}

fn write_f32_array<const N: usize>(out: &mut Vec<u8>, values: &[f32; N]) {
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

fn read_f32_array<const N: usize>(bytes: &mut &[u8]) -> Result<[f32; N], String> {
    if bytes.len() < N * 4 {
        return Err("Truncated float array".into());
    }
    let mut out = [0.; N];
    for slot in &mut out {
        let chunk: [u8; 4] = bytes[..4].try_into().map_err(|_| "Truncated float")?;
        let v = f32::from_le_bytes(chunk);
        if !v.is_finite() {
            return Err("Non-finite float".into());
        }
        *slot = v;
        *bytes = &bytes[4..];
    }
    Ok(out)
}

fn read_u8(bytes: &mut &[u8]) -> Result<u8, String> {
    bytes
        .split_off_first()
        .copied()
        .ok_or_else(|| "Truncated byte".into())
}

fn write_orient(out: &mut Vec<u8>, o: [i16; 3]) {
    for c in o {
        write_zigzag(out, i64::from(c));
    }
}

fn read_orient(bytes: &mut &[u8]) -> Result<[i16; 3], String> {
    let mut o = [0i16; 3];
    for slot in &mut o {
        *slot = i16::try_from(read_zigzag(bytes)?).map_err(|_| "Orient overflow")?;
    }
    Ok(o)
}

fn encode_removes<V>(
    baseline: &BTreeMap<u64, V>,
    present: &HashSet<u64>,
    remaining: &mut usize,
) -> (Vec<u64>, Vec<u8>) {
    let mut ids = Vec::new();
    let mut buf = Vec::new();
    let mut prev_id = 0u64;
    for &id in baseline.keys() {
        if !present.contains(&id) {
            let mut tmp = Vec::with_capacity(10);
            write_varint(&mut tmp, id - prev_id);
            if tmp.len() > *remaining {
                break;
            }
            *remaining -= tmp.len();
            buf.extend_from_slice(&tmp);
            ids.push(id);
            prev_id = id;
        }
    }
    (ids, buf)
}

fn decode_removes<V>(bytes: &mut &[u8], map: &mut BTreeMap<u64, V>) -> Result<(), String> {
    let count: usize = read_varint(bytes)?;
    let mut prev_id = 0u64;
    for _ in 0..count {
        let delta: u64 = read_varint(bytes)?;
        let id = prev_id.checked_add(delta).ok_or("Entity id overflow")?;
        map.remove(&id);
        prev_id = id;
    }
    Ok(())
}

fn rotated_indices(len: usize, cursor: usize) -> impl Iterator<Item = usize> {
    let start = if len == 0 { 0 } else { cursor % len };
    (start..len).chain(0..start)
}

#[derive(Clone, PartialEq)]
struct PackedPickable {
    value: u32,
    count: u32,
    qpos: [i64; 3],
    creation_time: f64,
    stuck: Option<[f32; 16]>,
    animate_spawn: bool,
    last_tick: u64,
}

#[derive(Clone, PartialEq)]
struct PackedProjectile {
    value: u32,
    qpos: [i64; 3],
    orient: [i16; 3],
    last_tick: u64,
}

#[derive(Default)]
pub struct Sender {
    pickables: BTreeMap<u64, PackedPickable>,
    projectiles: BTreeMap<u64, PackedProjectile>,
    pick_cursor: usize,
    proj_cursor: usize,
}

impl Sender {
    pub fn send(
        &mut self,
        pickables: &[(f32, &Pickable)],
        projectiles: &[&Projectile],
        tick: u64,
        budget_bytes: usize,
        mut emit: impl FnMut(String) -> Result<usize, String>,
    ) -> Result<usize, String> {
        let budget = budget_bytes.min(MAX_PACKET_BYTES);
        if budget <= HEADER_RESERVE {
            return Ok(0);
        }
        let profiles = Profiles::load()?;

        let mut pick_sorted: Vec<(u64, f32, &Pickable)> =
            pickables.iter().map(|&(d, p)| (p.id, d, p)).collect();
        pick_sorted.sort_unstable_by_key(|(id, _, _)| *id);
        let pick_ids: HashSet<u64> = pick_sorted.iter().map(|(id, _, _)| *id).collect();

        let mut proj_sorted: Vec<(u64, &Projectile)> =
            projectiles.iter().map(|&p| (p.id, p)).collect();
        proj_sorted.sort_unstable_by_key(|(id, _)| *id);
        let proj_ids: HashSet<u64> = proj_sorted.iter().map(|(id, _)| *id).collect();

        let mut remaining = budget - HEADER_RESERVE;

        // 1. Removes first (both types)
        let (pick_rem_ids, pick_rem_buf) =
            encode_removes(&self.pickables, &pick_ids, &mut remaining);
        let (proj_rem_ids, proj_rem_buf) =
            encode_removes(&self.projectiles, &proj_ids, &mut remaining);

        // 2. Spawns next (fairly split budget when both types spawn heavily)
        let mut pick_adds: Vec<(u64, PackedPickable)> = Vec::new();
        let mut pick_add_buf = Vec::new();
        let mut prev_id = 0u64;
        for &(id, _, p) in &pick_sorted {
            if self.pickables.get(&id).is_some_and(|old| old.value == p.value) {
                continue;
            }
            let qpos = quantize_pos(p.position, PICK_SCALE);
            let creation_ticks = if p.creation_time.is_finite() {
                (p.creation_time * 30.).round().clamp(-1e15, 1e15) as i64
            } else {
                0
            };
            let mut flags = 0u8;
            if p.stuck.is_some() {
                flags |= PICK_ADD_STUCK;
            }
            if p.count != 1 {
                flags |= PICK_ADD_COUNT;
            }
            if !p.animate_spawn {
                flags |= PICK_ADD_NO_SPAWN_SCALE;
            }
            let mut tmp = Vec::with_capacity(32);
            write_varint(&mut tmp, id - prev_id);
            tmp.push(flags);
            write_varint(&mut tmp, u64::from(p.value));
            if p.count != 1 {
                write_varint(&mut tmp, u64::from(p.count));
            }
            write_zigzag(&mut tmp, creation_ticks);
            for c in qpos {
                write_zigzag(&mut tmp, c);
            }
            if let Some(stuck) = &p.stuck {
                write_f32_array(&mut tmp, stuck);
            }
            if tmp.len() > remaining {
                break;
            }
            remaining -= tmp.len();
            pick_add_buf.extend_from_slice(&tmp);
            pick_adds.push((
                id,
                PackedPickable {
                    value: p.value,
                    count: p.count,
                    qpos,
                    creation_time: creation_ticks as f64 / 30.,
                    stuck: p.stuck,
                    animate_spawn: p.animate_spawn,
                    last_tick: tick.saturating_sub(id % 6),
                },
            ));
            prev_id = id;
        }

        let mut proj_adds: Vec<(u64, PackedProjectile)> = Vec::new();
        let mut proj_add_buf = Vec::new();
        let mut prev_id = 0u64;
        for &(id, p) in &proj_sorted {
            if self
                .projectiles
                .get(&id)
                .is_some_and(|old| old.value == p.value)
            {
                continue;
            }
            let qpos = quantize_pos(p.position, PROJ_SCALE);
            let orient = pack_orient(p, profiles.get(p.value).align);
            let flags = if orient != [0; 3] { PROJ_ADD_ORIENT } else { 0 };
            let mut tmp = Vec::with_capacity(24);
            write_varint(&mut tmp, id - prev_id);
            tmp.push(flags);
            write_varint(&mut tmp, u64::from(p.value));
            for c in qpos {
                write_zigzag(&mut tmp, c);
            }
            if flags & PROJ_ADD_ORIENT != 0 {
                write_orient(&mut tmp, orient);
            }
            if tmp.len() > remaining {
                break;
            }
            remaining -= tmp.len();
            proj_add_buf.extend_from_slice(&tmp);
            proj_adds.push((
                id,
                PackedProjectile {
                    value: p.value,
                    qpos,
                    orient,
                    last_tick: tick.saturating_sub(id % 6),
                },
            ));
            prev_id = id;
        }

        // 3. Updates last (staggered cadence + deadzone + round-robin cursor)
        let mut pick_selected: Vec<(u64, u8, [i64; 3], PackedPickable)> = Vec::new();
        let mut next_pick_cursor = self.pick_cursor;
        let mut pick_est = 0usize;
        for idx in rotated_indices(pick_sorted.len(), self.pick_cursor) {
            let (id, dist_sq, p) = pick_sorted[idx];
            let Some(old) = self.pickables.get(&id) else {
                continue;
            };
            if old.value != p.value {
                continue;
            }
            let urgent = p.fly_to.is_some() || p.count != old.count || p.stuck != old.stuck;
            let interval = if urgent || dist_sq <= 16. {
                1
            } else if dist_sq <= 576. {
                2
            } else {
                6
            };
            if tick.saturating_sub(old.last_tick) < interval {
                continue;
            }
            let qpos = next_pos_with_deadzone(p.position, old.qpos, PICK_SCALE, PICK_DEADZONE);
            let mut mask = pos_delta_mask(qpos, old.qpos);
            if p.count != old.count {
                mask |= PICK_UPD_COUNT;
            }
            if p.stuck != old.stuck {
                mask |= PICK_UPD_STUCK;
                if p.stuck.is_some() {
                    mask |= PICK_UPD_STUCK_SOME;
                }
            }
            if mask == 0 {
                continue;
            }
            let worst = 10 + 1 + 15 + 5 + if mask & PICK_UPD_STUCK_SOME != 0 { 64 } else { 0 };
            if pick_est + worst > remaining {
                next_pick_cursor = idx;
                break;
            }
            pick_est += worst;
            pick_selected.push((
                id,
                mask,
                old.qpos,
                PackedPickable {
                    value: p.value,
                    count: p.count,
                    qpos,
                    creation_time: old.creation_time,
                    stuck: p.stuck,
                    animate_spawn: old.animate_spawn,
                    last_tick: tick,
                },
            ));
            next_pick_cursor = idx + 1;
        }
        pick_selected.sort_unstable_by_key(|(id, _, _, _)| *id);
        let mut pick_upds: Vec<(u64, PackedPickable)> = Vec::with_capacity(pick_selected.len());
        let mut pick_upd_buf = Vec::new();
        let mut prev_id = 0u64;
        for (id, mask, old_qpos, state) in pick_selected {
            let mut tmp = Vec::with_capacity(24);
            write_varint(&mut tmp, id - prev_id);
            tmp.push(mask);
            write_pos_deltas(&mut tmp, mask, state.qpos, old_qpos);
            if mask & PICK_UPD_COUNT != 0 {
                write_varint(&mut tmp, u64::from(state.count));
            }
            if mask & PICK_UPD_STUCK_SOME != 0
                && let Some(stuck) = &state.stuck
            {
                write_f32_array(&mut tmp, stuck);
            }
            if tmp.len() > remaining {
                break;
            }
            remaining -= tmp.len();
            pick_upd_buf.extend_from_slice(&tmp);
            pick_upds.push((id, state));
            prev_id = id;
        }

        let proj_interval = match proj_sorted.len() {
            0..=32 => 1,
            33..=128 => 2,
            129..=400 => 4,
            _ => 6,
        };
        let mut proj_selected: Vec<(u64, u8, [i64; 3], PackedProjectile)> = Vec::new();
        let mut next_proj_cursor = self.proj_cursor;
        let mut proj_est = 0usize;
        for idx in rotated_indices(proj_sorted.len(), self.proj_cursor) {
            let (id, p) = proj_sorted[idx];
            let Some(old) = self.projectiles.get(&id) else {
                continue;
            };
            if old.value != p.value {
                continue;
            }
            if tick.saturating_sub(old.last_tick) < proj_interval {
                continue;
            }
            let align = profiles.get(p.value).align;
            let qpos = next_pos_with_deadzone(p.position, old.qpos, PROJ_SCALE, PROJ_DEADZONE);
            let orient = pack_orient(p, align);
            let mut mask = pos_delta_mask(qpos, old.qpos);
            let next_orient = if orient_changed(orient, old.orient, align) {
                mask |= PROJ_UPD_ORIENT;
                orient
            } else {
                old.orient
            };
            if mask == 0 {
                continue;
            }
            let worst = 10 + 1 + 15 + if mask & PROJ_UPD_ORIENT != 0 { 9 } else { 0 };
            if proj_est + worst > remaining {
                next_proj_cursor = idx;
                break;
            }
            proj_est += worst;
            proj_selected.push((
                id,
                mask,
                old.qpos,
                PackedProjectile {
                    value: p.value,
                    qpos,
                    orient: next_orient,
                    last_tick: tick,
                },
            ));
            next_proj_cursor = idx + 1;
        }
        proj_selected.sort_unstable_by_key(|(id, _, _, _)| *id);
        let mut proj_upds: Vec<(u64, PackedProjectile)> = Vec::with_capacity(proj_selected.len());
        let mut proj_upd_buf = Vec::new();
        let mut prev_id = 0u64;
        for (id, mask, old_qpos, state) in proj_selected {
            let mut tmp = Vec::with_capacity(20);
            write_varint(&mut tmp, id - prev_id);
            tmp.push(mask);
            write_pos_deltas(&mut tmp, mask, state.qpos, old_qpos);
            if mask & PROJ_UPD_ORIENT != 0 {
                write_orient(&mut tmp, state.orient);
            }
            if tmp.len() > remaining {
                break;
            }
            remaining -= tmp.len();
            proj_upd_buf.extend_from_slice(&tmp);
            proj_upds.push((id, state));
            prev_id = id;
        }

        let mut sections = 0u8;
        if !pick_rem_ids.is_empty() {
            sections |= SEC_PICK_REM;
        }
        if !pick_adds.is_empty() {
            sections |= SEC_PICK_ADD;
        }
        if !pick_upds.is_empty() {
            sections |= SEC_PICK_UPD;
        }
        if !proj_rem_ids.is_empty() {
            sections |= SEC_PROJ_REM;
        }
        if !proj_adds.is_empty() {
            sections |= SEC_PROJ_ADD;
        }
        if !proj_upds.is_empty() {
            sections |= SEC_PROJ_UPD;
        }
        if sections == 0 {
            return Ok(0);
        }

        let mut packet = Vec::with_capacity(budget - remaining);
        packet.push(sections);
        for (bit, count, buf) in [
            (SEC_PICK_REM, pick_rem_ids.len(), &pick_rem_buf),
            (SEC_PICK_ADD, pick_adds.len(), &pick_add_buf),
            (SEC_PICK_UPD, pick_upds.len(), &pick_upd_buf),
            (SEC_PROJ_REM, proj_rem_ids.len(), &proj_rem_buf),
            (SEC_PROJ_ADD, proj_adds.len(), &proj_add_buf),
            (SEC_PROJ_UPD, proj_upds.len(), &proj_upd_buf),
        ] {
            if sections & bit != 0 {
                write_varint(&mut packet, count as u64);
                packet.extend_from_slice(buf);
            }
        }
        debug_assert!(packet.len() <= budget);

        let sent_bytes = emit(encode_base64(&packet))?;
        for id in pick_rem_ids {
            self.pickables.remove(&id);
        }
        for (id, state) in pick_adds {
            self.pickables.insert(id, state);
        }
        for (id, state) in pick_upds {
            self.pickables.insert(id, state);
        }
        for id in proj_rem_ids {
            self.projectiles.remove(&id);
        }
        for (id, state) in proj_adds {
            self.projectiles.insert(id, state);
        }
        for (id, state) in proj_upds {
            self.projectiles.insert(id, state);
        }
        self.pick_cursor = next_pick_cursor;
        self.proj_cursor = next_proj_cursor;
        Ok(sent_bytes)
    }
}

#[derive(Default)]
pub struct Receiver {
    pickables: BTreeMap<u64, PackedPickable>,
    projectiles: BTreeMap<u64, PackedProjectile>,
}

impl Receiver {
    pub fn apply(
        &mut self,
        pickables: &mut Vec<Pickable>,
        projectiles: &mut Vec<Projectile>,
        data: &str,
    ) -> Result<(), String> {
        let profiles = Profiles::load()?;
        let raw = decode_base64(data)?;
        let mut bytes = raw.as_slice();
        let sections = read_u8(&mut bytes)?;
        if sections & !(SEC_PICK_MASK | SEC_PROJ_MASK) != 0 {
            return Err("Invalid entity delta sections".into());
        }

        let touch_pick = sections & SEC_PICK_MASK != 0;
        let touch_proj = sections & SEC_PROJ_MASK != 0;
        let mut next_pick = touch_pick.then(|| self.pickables.clone());
        let mut next_proj = touch_proj.then(|| self.projectiles.clone());

        if let Some(map) = &mut next_pick {
            if sections & SEC_PICK_REM != 0 {
                decode_removes(&mut bytes, map)?;
            }
            if sections & SEC_PICK_ADD != 0 {
                let count: usize = read_varint(&mut bytes)?;
                let mut prev_id = 0u64;
                for _ in 0..count {
                    let delta: u64 = read_varint(&mut bytes)?;
                    let id = prev_id.checked_add(delta).ok_or("Pickable id overflow")?;
                    let flags = read_u8(&mut bytes)?;
                    if flags & !(PICK_ADD_STUCK | PICK_ADD_COUNT | PICK_ADD_NO_SPAWN_SCALE) != 0 {
                        return Err("Invalid pickable spawn flags".into());
                    }
                    let value: u32 = read_varint(&mut bytes)?;
                    let item_count = if flags & PICK_ADD_COUNT != 0 {
                        read_varint(&mut bytes)?
                    } else {
                        1
                    };
                    let creation_ticks = read_zigzag(&mut bytes)?;
                    let qpos = [
                        read_zigzag(&mut bytes)?,
                        read_zigzag(&mut bytes)?,
                        read_zigzag(&mut bytes)?,
                    ];
                    let stuck = if flags & PICK_ADD_STUCK != 0 {
                        Some(read_f32_array(&mut bytes)?)
                    } else {
                        None
                    };
                    map.insert(
                        id,
                        PackedPickable {
                            value,
                            count: item_count,
                            qpos,
                            creation_time: creation_ticks as f64 / 30.,
                            stuck,
                            animate_spawn: flags & PICK_ADD_NO_SPAWN_SCALE == 0,
                            last_tick: 0,
                        },
                    );
                    prev_id = id;
                }
            }
            if sections & SEC_PICK_UPD != 0 {
                let count: usize = read_varint(&mut bytes)?;
                let mut prev_id = 0u64;
                for _ in 0..count {
                    let delta: u64 = read_varint(&mut bytes)?;
                    let id = prev_id.checked_add(delta).ok_or("Pickable id overflow")?;
                    let mask = read_u8(&mut bytes)?;
                    if mask & !0x3F != 0
                        || (mask & PICK_UPD_STUCK_SOME != 0 && mask & PICK_UPD_STUCK == 0)
                    {
                        return Err("Invalid pickable update mask".into());
                    }
                    let entry = map.get_mut(&id).ok_or("Unknown pickable update")?;
                    read_pos_deltas(&mut bytes, mask, &mut entry.qpos)?;
                    if mask & PICK_UPD_COUNT != 0 {
                        entry.count = read_varint(&mut bytes)?;
                    }
                    if mask & PICK_UPD_STUCK != 0 {
                        entry.stuck = if mask & PICK_UPD_STUCK_SOME != 0 {
                            Some(read_f32_array(&mut bytes)?)
                        } else {
                            None
                        };
                    }
                    prev_id = id;
                }
            }
        }

        if let Some(map) = &mut next_proj {
            if sections & SEC_PROJ_REM != 0 {
                decode_removes(&mut bytes, map)?;
            }
            if sections & SEC_PROJ_ADD != 0 {
                let count: usize = read_varint(&mut bytes)?;
                let mut prev_id = 0u64;
                for _ in 0..count {
                    let delta: u64 = read_varint(&mut bytes)?;
                    let id = prev_id.checked_add(delta).ok_or("Projectile id overflow")?;
                    let flags = read_u8(&mut bytes)?;
                    if flags & !PROJ_ADD_ORIENT != 0 {
                        return Err("Invalid projectile spawn flags".into());
                    }
                    let value: u32 = read_varint(&mut bytes)?;
                    let qpos = [
                        read_zigzag(&mut bytes)?,
                        read_zigzag(&mut bytes)?,
                        read_zigzag(&mut bytes)?,
                    ];
                    let orient = if flags & PROJ_ADD_ORIENT != 0 {
                        read_orient(&mut bytes)?
                    } else {
                        [0; 3]
                    };
                    map.insert(
                        id,
                        PackedProjectile {
                            value,
                            qpos,
                            orient,
                            last_tick: 0,
                        },
                    );
                    prev_id = id;
                }
            }
            if sections & SEC_PROJ_UPD != 0 {
                let count: usize = read_varint(&mut bytes)?;
                let mut prev_id = 0u64;
                for _ in 0..count {
                    let delta: u64 = read_varint(&mut bytes)?;
                    let id = prev_id.checked_add(delta).ok_or("Projectile id overflow")?;
                    let mask = read_u8(&mut bytes)?;
                    if mask & !0x0F != 0 {
                        return Err("Invalid projectile update mask".into());
                    }
                    let entry = map.get_mut(&id).ok_or("Unknown projectile update")?;
                    read_pos_deltas(&mut bytes, mask, &mut entry.qpos)?;
                    if mask & PROJ_UPD_ORIENT != 0 {
                        entry.orient = read_orient(&mut bytes)?;
                    }
                    prev_id = id;
                }
            }
        }

        if !bytes.is_empty() {
            return Err("Trailing bytes in entity delta".into());
        }

        if let Some(map) = next_pick {
            self.pickables = map;
            pickables.clear();
            pickables.extend(self.pickables.iter().map(|(&id, p)| Pickable {
                id,
                value: p.value,
                count: p.count,
                position: dequantize_pos(p.qpos, PICK_SCALE),
                velocity: [0.; 3],
                creation_time: p.creation_time,
                fly_to: None,
                stuck: p.stuck,
                splash: false,
                animate_spawn: p.animate_spawn,
                removed: false,
            }));
        }

        if let Some(map) = next_proj {
            self.projectiles = map;
            projectiles.clear();
            projectiles.extend(self.projectiles.iter().map(|(&id, p)| {
                let align = profiles.get(p.value).align;
                let orient = unpack_orient(p.orient);
                Projectile {
                    id,
                    value: p.value,
                    position: dequantize_pos(p.qpos, PROJ_SCALE),
                    velocity: if align { orient } else { [0.; 3] },
                    rotation: if align { [0.; 3] } else { orient },
                    angular: [0.; 3],
                    water: false,
                    last_noise: 0.,
                    creation_time: 0.,
                    removed: false,
                    no_chunk: false,
                    incendiary: false,
                    stop: 0,
                    trail: None,
                    owner: None,
                }
            }));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pickable(id: u64, value: u32, position: [f32; 3]) -> Pickable {
        Pickable {
            id,
            value,
            count: 1,
            position,
            velocity: [0.; 3],
            creation_time: 10.,
            fly_to: None,
            stuck: None,
            splash: false,
            animate_spawn: true,
            removed: false,
        }
    }

    fn projectile(id: u64, value: u32, position: [f32; 3], rotation: [f32; 3]) -> Projectile {
        Projectile {
            id,
            value,
            position,
            velocity: [1., 2., 3.],
            rotation,
            angular: [0.; 3],
            water: false,
            last_noise: 0.,
            creation_time: 10.,
            removed: false,
            no_chunk: false,
            incendiary: false,
            stop: 0,
            trail: None,
            owner: None,
        }
    }

    #[test]
    fn water_micro_bobbing_emits_zero_bytes() {
        let mut sender = Sender::default();
        let mut receiver = Receiver::default();
        let mut out_pick = Vec::new();
        let mut out_proj = Vec::new();

        let p0 = pickable(1, 2, [10.0, 63.99218, -5.0]);
        let mut frames = Vec::new();
        sender
            .send(&[(4.0, &p0)], &[], 1, MAX_PACKET_BYTES, |s| {
                let len = s.len();
                frames.push(s);
                Ok(len)
            })
            .unwrap();
        assert_eq!(frames.len(), 1);
        receiver
            .apply(&mut out_pick, &mut out_proj, &frames[0])
            .unwrap();
        assert_eq!(out_pick.len(), 1);

        // Oscillate across 1/64 rounding boundary by 0.002m (< deadzone 0.0117m): must emit nothing!
        for tick in 2..=60 {
            let dy = if tick % 2 == 0 { 0.002 } else { -0.002 };
            let p = pickable(1, 2, [10.0, 63.99218 + dy, -5.0]);
            let bytes = sender
                .send(&[(4.0, &p)], &[], tick, MAX_PACKET_BYTES, |_| {
                    panic!("micro-bobbing should not emit")
                })
                .unwrap();
            assert_eq!(bytes, 0);
        }
    }

    #[test]
    fn split_frames_converge_across_ticks_and_deferred_baseline_handles_send_failure() {
        let mut sender = Sender::default();
        let mut receiver = Receiver::default();
        let mut out_pick = Vec::new();
        let mut out_proj = Vec::new();

        let items: Vec<Pickable> = (1..=40)
            .map(|i| pickable(i, 2, [10_000_000.0 + i as f32, 65.0, -5_000_000.0]))
            .collect();
        let refs: Vec<(f32, &Pickable)> = items.iter().map(|p| (10.0, p)).collect();

        // Fail first emit: baseline must not advance.
        assert!(sender
            .send(&refs, &[], 1, 120, |_| Err("full".into()))
            .is_err());

        // Tiny budget forces multiple frames; converge across ticks.
        for tick in 2..=25 {
            let mut packet = None;
            sender
                .send(&refs, &[], tick, 120, |s| {
                    let len = s.len();
                    packet = Some(s);
                    Ok(len)
                })
                .unwrap();
            if let Some(p) = packet {
                assert!(decode_base64(&p).unwrap().len() <= 120);
                receiver.apply(&mut out_pick, &mut out_proj, &p).unwrap();
            }
        }
        assert_eq!(out_pick.len(), 40);

        // Remove half and verify convergence.
        let half: Vec<(f32, &Pickable)> = items[20..].iter().map(|p| (10.0, p)).collect();
        for tick in 26..=35 {
            let mut packet = None;
            sender
                .send(&half, &[], tick, 120, |s| {
                    let len = s.len();
                    packet = Some(s);
                    Ok(len)
                })
                .unwrap();
            if let Some(p) = packet {
                receiver.apply(&mut out_pick, &mut out_proj, &p).unwrap();
            }
        }
        assert_eq!(out_pick.len(), 20);
        assert_eq!(out_pick[0].id, 21);
    }

    #[test]
    fn pickable_animate_spawn_false_persists_across_spawn_and_update() {
        let mut sender = Sender::default();
        let mut receiver = Receiver::default();
        let mut out_pick = Vec::new();
        let mut out_proj = Vec::new();
        let mut p = pickable(1, 2, [0., 65., 0.]);
        p.animate_spawn = false;
        let mut send = |item: &Pickable, tick, out: &mut Vec<Pickable>| {
            let mut packet = None;
            sender
                .send(&[(1.0, item)], &[], tick, MAX_PACKET_BYTES, |s| {
                    let len = s.len();
                    packet = Some(s);
                    Ok(len)
                })
                .unwrap();
            if let Some(pkt) = packet {
                receiver.apply(out, &mut out_proj, &pkt).unwrap();
            }
        };
        send(&p, 1, &mut out_pick);
        assert!(!out_pick[0].animate_spawn);
        p.position[1] += 2.0;
        send(&p, 2, &mut out_pick);
        assert!(!out_pick[0].animate_spawn);
        assert!((out_pick[0].position[1] - 67.0).abs() < 0.02);
    }

    #[test]
    fn large_accumulated_projectile_rotation_does_not_overflow_or_jitter_across_tau() {
        let mut sender = Sender::default();
        let mut receiver = Receiver::default();
        let mut out_pick = Vec::new();
        let mut out_proj = Vec::new();
        let p = projectile(7, 2, [0., 70., 0.], [10000., -20000., 5000.]);
        let mut packet = None;
        sender
            .send(&[], &[&p], 1, MAX_PACKET_BYTES, |s| {
                let len = s.len();
                packet = Some(s);
                Ok(len)
            })
            .unwrap();
        receiver
            .apply(&mut out_pick, &mut out_proj, packet.as_deref().unwrap())
            .unwrap();
        assert_eq!(out_proj.len(), 1);
        assert!(out_proj[0].rotation.iter().all(|v| v.is_finite()));

        // Tiny delta across TAU boundary must not trigger orient update.
        let p_tau = projectile(8, 2, [0., 70., 0.], [0., TAU - 0.001, 0.]);
        sender
            .send(&[], &[&p_tau], 2, MAX_PACKET_BYTES, |_| Ok(1))
            .unwrap();
        let p_tau2 = projectile(8, 2, [0., 70., 0.], [0., TAU + 0.001, 0.]);
        let emitted = sender
            .send(&[], &[&p_tau2], 3, MAX_PACKET_BYTES, |_| Ok(1))
            .unwrap();
        assert_eq!(emitted, 0);
    }
}
