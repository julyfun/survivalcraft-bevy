//! Ordered, per-connection creature deltas. Only accepted frames move the baseline.
use crate::{
    creature_model::{Rig, View},
    protocol::CreatureView,
    wire_codec::{decode_base64, encode_base64, read_varint, write_varint},
};
use sc_core::{bird_model, fish_model};
use std::{
    collections::{HashMap, HashSet},
    f32::consts::TAU,
};

const YAW: u16 = 8;
const ANIMATION: u16 = 16;
const SPEED: u16 = 32;
const LIFE: u16 = 64;
const HEALTH: u16 = 128;
const LAYOUT: u16 = 256;
const RESET: u16 = 512;
const SIDE: u8 = 8;
const POSITIVE: u8 = 16;
// Ordered deltas share an acknowledged baseline, so one bit covers both edges.
const TOGGLE_TRANSFORM: u8 = 32;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Layout {
    NoPose,
    Generic,
    Fish,
    Bird,
}

impl Layout {
    fn len(self) -> usize {
        match self {
            Self::NoPose => 0,
            Self::Generic => 10,
            Self::Fish => 7,
            Self::Bird => 12,
        }
    }
    fn scale(self, i: usize) -> f32 {
        if i == 0 || (self == Self::Bird && i < 3) {
            1024.
        } else {
            512.
        }
    }
}

fn unorm(x: f32) -> u8 {
    if x <= 0. {
        0
    } else if x >= 1. {
        255
    } else {
        (x * 255.).round().clamp(1., 254.) as u8
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Pose {
    layout: Layout,
    channels: [i16; 12],
    life: [u8; 3],
    positive: bool,
    transforming: bool,
}

impl Pose {
    const EMPTY: Self = Self {
        layout: Layout::NoPose,
        channels: [0; 12],
        life: [0; 3],
        positive: false,
        transforming: false,
    };

    fn pack(view: Option<&View>) -> Self {
        let Some(v) = view else { return Self::EMPTY };
        let (layout, values) = match &v.rig {
            None => {
                let [a, b, c, d] = v.legs;
                let [e, f] = v.head;
                let [g, h] = v.neck;
                (
                    Layout::Generic,
                    [v.bob, a, b, c, d, e, f, g, h, v.pitch, 0., 0.],
                )
            }
            Some(Rig::Fish(p)) => {
                let [[a, b], [c, d]] = p.tails;
                (
                    Layout::Fish,
                    [p.offset, p.roll, a, b, c, d, p.jaw, 0., 0., 0., 0., 0.],
                )
            }
            Some(Rig::Bird(p)) => {
                let [x, y, z] = p.offset;
                let [a, b, c] = p.head;
                let [d, e] = p.neck;
                let [f, g] = p.legs;
                (
                    Layout::Bird,
                    [x, y, z, p.pitch, a, b, c, d, e, p.wing, f, g],
                )
            }
        };
        Self {
            layout,
            channels: std::array::from_fn(|i| (values[i] * layout.scale(i)).round() as i16),
            life: [v.death, v.injury, v.opacity].map(unorm),
            positive: v.death_side > 0.,
            transforming: v.transforming,
        }
    }

    fn view(self) -> Option<View> {
        let [death, injury, opacity] = self.life.map(|x| f32::from(x) / 255.);
        let mut v = View {
            death,
            injury,
            opacity,
            death_side: if self.positive { 1. } else { -1. },
            transforming: self.transforming,
            ..View::default()
        };
        let values: [f32; 12] =
            std::array::from_fn(|i| f32::from(self.channels[i]) / self.layout.scale(i));
        match self.layout {
            Layout::NoPose => return None,
            Layout::Generic => {
                let [bob, a, b, c, d, e, f, g, h, pitch, ..] = values;
                v.bob = bob;
                v.legs = [a, b, c, d];
                v.head = [e, f];
                v.neck = [g, h];
                v.pitch = pitch;
            }
            Layout::Fish => {
                let [offset, roll, a, b, c, d, jaw, ..] = values;
                v.rig = Some(Rig::Fish(fish_model::Pose {
                    offset,
                    roll,
                    tails: [[a, b], [c, d]],
                    jaw,
                }));
            }
            Layout::Bird => {
                let [x, y, z, pitch, a, b, c, d, e, wing, f, g] = values;
                v.rig = Some(Rig::Bird(bird_model::Pose {
                    offset: [x, y, z],
                    pitch,
                    head: [a, b, c],
                    neck: [d, e],
                    wing,
                    legs: [f, g],
                }));
            }
        }
        Some(v)
    }

    fn write(self, out: &mut Vec<u8>) {
        for x in &self.channels[..self.layout.len()] {
            out.extend(x.to_le_bytes());
        }
        if self.layout != Layout::NoPose {
            out.extend(self.life);
            out.push(u8::from(self.positive) | (u8::from(self.transforming) << 1));
        }
    }

    fn read(input: &mut &[u8], layout: Layout) -> Result<Self, String> {
        let mut pose = Self {
            layout,
            ..Self::EMPTY
        };
        for x in &mut pose.channels[..layout.len()] {
            *x = i16::from_le_bytes(take(input)?);
        }
        if layout != Layout::NoPose {
            pose.life = take(input)?;
            let [flags] = take(input)?;
            if flags & !3 != 0 {
                return Err("Invalid lifecycle flags".into());
            }
            pose.positive = flags & 1 != 0;
            pose.transforming = flags & 2 != 0;
        }
        Ok(pose)
    }
}

fn take<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], String> {
    let (bytes, rest) = input.split_first_chunk().ok_or("Truncated creature")?;
    *input = rest;
    Ok(*bytes)
}
fn float(input: &mut &[u8]) -> Result<f32, String> {
    let x = f32::from_le_bytes(take(input)?);
    if x.is_finite() {
        Ok(x)
    } else {
        Err("Invalid creature float".into())
    }
}
fn position(input: &mut &[u8]) -> Result<[f32; 3], String> {
    Ok([float(input)?, float(input)?, float(input)?])
}
fn layout(input: &mut &[u8]) -> Result<Layout, String> {
    match take(input)? {
        [0] => Ok(Layout::NoPose),
        [1] => Ok(Layout::Generic),
        [2] => Ok(Layout::Fish),
        [3] => Ok(Layout::Bird),
        _ => Err("Invalid creature layout".into()),
    }
}
fn bits(mask: u16) -> impl Iterator<Item = usize> {
    (0..16).filter(move |i| mask & (1 << i) != 0)
}
fn write_changes<T: Copy + Into<i32>>(out: &mut Vec<u8>, mask: u16, a: &[T], b: &[T]) {
    for i in bits(mask) {
        let x = a[i].into() - b[i].into();
        write_varint(out, ((x << 1) ^ (x >> 31)) as u32);
    }
}
fn read_changes<T: Copy + Into<i32> + TryFrom<i32>>(
    input: &mut &[u8],
    mask: u16,
    values: &mut [T],
) -> Result<(), String> {
    if mask == 0 || mask >> values.len() != 0 {
        return Err("Invalid creature channel mask".into());
    }
    for i in bits(mask) {
        let n: u32 = read_varint(input)?;
        let delta = (n >> 1) as i32 ^ -((n & 1) as i32);
        values[i] = values[i]
            .into()
            .checked_add(delta)
            .and_then(|n| n.try_into().ok())
            .ok_or("Creature channel overflow")?;
    }
    Ok(())
}
fn changes<T: PartialEq>(a: &[T], b: &[T]) -> u16 {
    a.iter()
        .zip(b)
        .enumerate()
        .fold(0, |bits, (i, (a, b))| bits | (u16::from(a != b) << i))
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct PackedCreature {
    anchor: [f32; 3],
    offset: [i32; 3],
    yaw: u16,
    speed: u16,
    health: f32,
    pose: Pose,
}

impl PackedCreature {
    fn pack(v: &CreatureView) -> Self {
        Self {
            anchor: v.position,
            offset: [0; 3],
            yaw: (v.yaw.rem_euclid(TAU) * (65536. / TAU)).round() as u32 as u16,
            speed: (v.speed * 256.).round() as u16,
            health: v.health,
            pose: Pose::pack(v.pose.as_ref()),
        }
    }

    fn view(self, id: u64, model: String) -> CreatureView {
        CreatureView {
            id,
            model,
            position: std::array::from_fn(|i| {
                (f64::from(self.anchor[i]) + f64::from(self.offset[i]) / 256.) as f32
            }),
            yaw: f32::from(self.yaw) * (TAU / 65536.),
            speed: f32::from(self.speed) / 256.,
            health: self.health,
            pose: self.pose.view(),
            phase: 0.,
        }
    }

    fn spawn(self, out: &mut Vec<u8>, v: &CreatureView) {
        write_varint(out, v.id);
        write_varint(out, v.model.len() as u64);
        out.extend(v.model.as_bytes());
        out.push(self.pose.layout as u8);
        out.extend(self.anchor.into_iter().flat_map(f32::to_le_bytes));
        out.extend(self.yaw.to_le_bytes());
        out.extend(self.speed.to_le_bytes());
        out.extend(self.health.to_le_bytes());
        self.pose.write(out);
    }

    fn read_spawn(input: &mut &[u8]) -> Result<(Self, CreatureView), String> {
        let id = read_varint(input)?;
        let len: usize = read_varint(input)?;
        let model = std::str::from_utf8(input.split_off(..len).ok_or("Truncated creature model")?)
            .map_err(|_| "Invalid creature model")?;
        let kind = layout(input)?;
        let state = Self {
            anchor: position(input)?,
            offset: [0; 3],
            yaw: u16::from_le_bytes(take(input)?),
            speed: u16::from_le_bytes(take(input)?),
            health: float(input)?,
            pose: Pose::read(input, kind)?,
        };
        Ok((state, state.view(id, model.into())))
    }

    fn delta(mut self, old: Self, index: usize, out: &mut Vec<u8>) -> Self {
        // Rebase teleports (>32 blocks on any axis) and unrepresentable coordinates.
        let units: [f64; 3] = std::array::from_fn(|i| {
            ((f64::from(self.anchor[i]) - f64::from(old.anchor[i])) * 256.).round()
        });
        let mut mask = RESET;
        if units.iter().enumerate().all(|(i, &x)| {
            x == f64::from(x as i32) && (x - f64::from(old.offset[i])).abs() <= 8192.
        }) {
            self.anchor = old.anchor;
            self.offset = units.map(|x| x as i32);
            mask = changes(&self.offset, &old.offset);
        }
        if self.yaw != old.yaw {
            mask |= YAW;
        }
        if self.speed != old.speed {
            mask |= SPEED;
        }
        if self.health.to_bits() != old.health.to_bits() {
            mask |= HEALTH;
        }
        let (p, q) = (self.pose, old.pose);
        let anim = changes(&p.channels, &q.channels);
        let mut life = changes(&p.life, &q.life) as u8;
        if p.transforming != q.transforming {
            life |= TOGGLE_TRANSFORM;
        }
        if p.positive != q.positive {
            life |= SIDE;
            if p.positive {
                life |= POSITIVE;
            }
        }
        if p.layout != q.layout {
            mask |= LAYOUT;
        } else {
            if anim != 0 {
                mask |= ANIMATION;
            }
            if life != 0 {
                mask |= LIFE;
            }
        }
        if mask == 0 {
            return old;
        }
        write_varint(out, index as u64);
        write_varint(out, mask);
        write_changes(out, mask & 7, &self.offset, &old.offset);
        if mask & YAW != 0 {
            out.extend(self.yaw.to_le_bytes());
        }
        if mask & ANIMATION != 0 {
            write_varint(out, anim);
            write_changes(out, anim, &p.channels, &q.channels);
        }
        if mask & SPEED != 0 {
            out.extend(self.speed.to_le_bytes());
        }
        if mask & LIFE != 0 {
            out.push(life);
            out.extend(bits(u16::from(life & 7)).map(|i| p.life[i]));
        }
        if mask & HEALTH != 0 {
            out.extend(self.health.to_le_bytes());
        }
        if mask & LAYOUT != 0 {
            out.push(p.layout as u8);
            p.write(out);
        }
        if mask & RESET != 0 {
            out.extend(self.anchor.into_iter().flat_map(f32::to_le_bytes));
        }
        self
    }

    fn apply(&mut self, input: &mut &[u8]) -> Result<(), String> {
        let mask: u16 = read_varint(input)?;
        if mask == 0
            || mask >= RESET * 2
            || (mask & RESET != 0 && mask & 7 != 0)
            || (mask & (ANIMATION | LIFE) != 0
                && (mask & LAYOUT != 0 || self.pose.layout == Layout::NoPose))
        {
            return Err("Invalid creature mask".into());
        }
        if mask & 7 != 0 {
            read_changes(input, mask & 7, &mut self.offset)?;
        }
        if mask & YAW != 0 {
            self.yaw = u16::from_le_bytes(take(input)?);
        }
        if mask & ANIMATION != 0 {
            let anim: u16 = read_varint(input)?;
            read_changes(
                input,
                anim,
                &mut self.pose.channels[..self.pose.layout.len()],
            )?;
        }
        if mask & SPEED != 0 {
            self.speed = u16::from_le_bytes(take(input)?);
        }
        if mask & LIFE != 0 {
            let [life] = take(input)?;
            if life == 0 || life >= 64 || (life & POSITIVE != 0 && life & SIDE == 0) {
                return Err("Invalid lifecycle mask".into());
            }
            self.pose.transforming ^= life & TOGGLE_TRANSFORM != 0;
            if life & SIDE != 0 {
                self.pose.positive = life & POSITIVE != 0;
            }
            for i in bits(u16::from(life & 7)) {
                self.pose.life[i] = take::<1>(input)?[0];
            }
        }
        if mask & HEALTH != 0 {
            self.health = float(input)?;
        }
        if mask & LAYOUT != 0 {
            let kind = layout(input)?;
            self.pose = Pose::read(input, kind)?;
        }
        if mask & RESET != 0 {
            self.anchor = position(input)?;
            self.offset = [0; 3];
        }
        Ok(())
    }
}

struct Entry {
    id: u64,
    model: String,
    state: PackedCreature,
    tick: u64,
}

#[derive(Default)]
pub struct Sender(Vec<Entry>);

impl Sender {
    pub fn send(
        &mut self,
        mut nearby: Vec<(f32, CreatureView)>,
        tick: u64,
        due: impl Fn(f32, u64) -> bool,
        send: impl FnOnce(String) -> Result<usize, String>,
    ) -> Result<usize, String> {
        let mut indices: HashMap<_, _> = nearby
            .iter()
            .enumerate()
            .map(|(i, (_, v))| (v.id, i))
            .collect();
        if indices.len() != nearby.len() {
            return Err("Duplicate creature".into());
        }
        let mut removed = Vec::new();
        let mut next = Vec::with_capacity(nearby.len());
        let mut updates = Vec::new();
        for (i, last) in self.0.iter().enumerate() {
            let Some(&j) = indices
                .get(&last.id)
                .filter(|&&j| nearby[j].1.model == last.model)
            else {
                removed.push(i);
                continue;
            };
            indices.remove(&last.id);
            let (distance, v) = &mut nearby[j];
            let mut state = last.state;
            let before = updates.len();
            if last.state.health.to_bits() != v.health.to_bits()
                || last.state.pose.transforming != v.pose.as_ref().is_some_and(|p| p.transforming)
                || due(*distance, tick.saturating_sub(last.tick))
            {
                state = PackedCreature::pack(v).delta(last.state, next.len(), &mut updates);
            }
            next.push(Entry {
                id: v.id,
                model: std::mem::take(&mut v.model),
                state,
                tick: if updates.len() == before {
                    last.tick
                } else {
                    tick
                },
            });
        }
        if removed.is_empty() && indices.is_empty() && updates.is_empty() {
            return Ok(0);
        }
        let mut out = Vec::new();
        write_varint(&mut out, removed.len() as u64);
        for i in removed.into_iter().rev() {
            write_varint(&mut out, i as u64);
        }
        write_varint(&mut out, indices.len() as u64);
        for (_, v) in nearby {
            if indices.contains_key(&v.id) {
                let state = PackedCreature::pack(&v);
                state.spawn(&mut out, &v);
                next.push(Entry {
                    id: v.id,
                    model: v.model,
                    state,
                    tick,
                });
            }
        }
        out.extend(updates);
        let bytes = send(encode_base64(&out))?;
        self.0 = next;
        Ok(bytes)
    }
}

#[derive(Default)]
pub struct Receiver(Vec<PackedCreature>);

impl Receiver {
    /// Stage changes so a malformed suffix cannot corrupt the next baseline.
    pub fn apply(&mut self, views: &mut Vec<CreatureView>, data: &str) -> Result<(), String> {
        let bytes = decode_base64(data)?;
        let input = &mut bytes.as_slice();
        let mut states = self.0.clone();
        if states.len() != views.len() {
            return Err("Creature baseline mismatch".into());
        }
        let mut removed = Vec::new();
        let mut limit = states.len();
        for _ in 0..read_varint::<usize>(input)? {
            let i: usize = read_varint(input)?;
            if i >= limit {
                return Err("Invalid creature removal".into());
            }
            limit = i;
            states.remove(i);
            removed.push(i);
        }
        let mut spawned = Vec::new();
        let count: usize = read_varint(input)?;
        if count != 0 {
            let mut ids: HashSet<_> = views.iter().map(|v| v.id).collect();
            for &i in &removed {
                ids.remove(&views[i].id);
            }
            for _ in 0..count {
                let (state, v) = PackedCreature::read_spawn(input)?;
                if !ids.insert(v.id) {
                    return Err("Duplicate creature".into());
                }
                states.push(state);
                spawned.push(v);
            }
        }
        let mut updated = Vec::new();
        while !input.is_empty() {
            let i: usize = read_varint(input)?;
            if i >= states.len() || updated.last().is_some_and(|&prev| prev >= i) {
                return Err("Invalid creature update".into());
            }
            states[i].apply(input)?;
            updated.push(i);
        }
        for i in removed {
            views.remove(i);
        }
        views.extend(spawned);
        for i in updated {
            let v = &mut views[i];
            *v = states[i].view(v.id, std::mem::take(&mut v.model));
        }
        self.0 = states;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn animal(id: u64) -> CreatureView {
        CreatureView {
            id,
            model: "Elk".into(),
            pose: None,
            position: [-0.123, 70.13, 33.],
            yaw: -0.45,
            speed: 1.25,
            phase: 2.,
            health: 0.789123,
        }
    }

    #[derive(Default)]
    struct Link {
        tx: Sender,
        rx: Receiver,
        views: Vec<CreatureView>,
    }
    impl Link {
        fn sync(&mut self, tick: u64, views: &[CreatureView]) -> Result<usize, String> {
            self.tx.send(
                views.iter().map(|v| (0., v.clone())).collect(),
                tick,
                |_, _| true,
                |data| {
                    self.rx.apply(&mut self.views, &data)?;
                    Ok(decode_base64(&data)?.len())
                },
            )
        }
    }

    #[test]
    fn all_layouts_full_and_sparse() -> Result<(), String> {
        let mut link = Link::default();
        let mut v = animal(u64::MAX);
        let mut pose = View {
            bob: 0.123,
            legs: [1., 2., 3., 4.],
            head: [5., 6.],
            neck: [7., 8.],
            injury: 0.0001,
            opacity: 0.9999,
            transforming: true,
            pitch: 0.75,
            ..View::default()
        };
        for rig in [
            None,
            Some(Rig::Fish(fish_model::Pose {
                offset: 0.1,
                roll: 1.,
                tails: [[2., 3.], [4., 5.]],
                jaw: 6.,
            })),
            Some(Rig::Bird(bird_model::Pose {
                offset: [0.1, 0.2, 0.3],
                pitch: 1.,
                head: [2., 3., 4.],
                neck: [5., 6.],
                wing: 7.,
                legs: [8., 9.],
            })),
        ] {
            pose.rig = rig;
            v.pose = Some(pose.clone());
            link.sync(1, std::slice::from_ref(&v))?;
            let mut fresh = Link::default();
            fresh.sync(1, std::slice::from_ref(&v))?;
            assert_eq!(fresh.views, link.views);
            let received = &link.views[0];
            assert_eq!(received.id, u64::MAX);
            assert_eq!(received.position, v.position);
            assert!((received.yaw - TAU - v.yaw).abs() <= TAU / 131072.);
            assert_eq!(received.health, v.health);
            assert!(received.pose.as_ref().is_some_and(|p| p.transforming));
            let packed = Pose::pack(v.pose.as_ref());
            assert_eq!(Pose::pack(received.pose.as_ref()), packed);
            assert_eq!(packed.life, [0, 1, 254]);
            assert_eq!(
                packed.channels[0],
                (pose.rig.as_ref().map_or(0.123, |_| 0.1) * 1024_f32).round() as i16
            );
            v.phase += 1.;
            let p = v.pose.as_mut().ok_or("missing pose")?;
            p.phase += 1.;
            p.gait += 1;
            match &mut p.rig {
                None => p.head[0] += 0.01,
                Some(Rig::Fish(f)) => f.jaw -= 0.01,
                Some(Rig::Bird(b)) => b.legs[1] -= 0.01,
            }
            assert_eq!(
                link.sync(2, std::slice::from_ref(&v))?,
                if packed.layout == Layout::Bird { 7 } else { 6 }
            );
            assert_eq!(
                Pose::pack(link.views[0].pose.as_ref()),
                Pose::pack(v.pose.as_ref())
            );
            for transforming in [false, true] {
                v.pose.as_mut().ok_or("missing pose")?.transforming = transforming;
                assert_eq!(link.sync(3, std::slice::from_ref(&v))?, 5);
                let received = link.views[0].pose.as_ref().ok_or("missing pose")?;
                assert_eq!(received.transforming, transforming);
            }
            for side in [1., -1.] {
                let p = v.pose.as_mut().ok_or("missing pose")?;
                p.death_side = side;
                p.death = 1.;
                p.opacity = 1.;
                p.injury = 0.;
                link.sync(3, std::slice::from_ref(&v))?;
                let p = link.views[0].pose.as_ref().ok_or("missing pose")?;
                assert!(p.transforming);
                assert_eq!(
                    [p.death, p.opacity, p.injury, p.death_side],
                    [1., 1., 0., side]
                );
            }
        }
        v.pose = None;
        link.sync(4, &[v])?;
        assert!(link.views[0].pose.is_none());
        Ok(())
    }

    #[test]
    fn ordered_membership_deferred_and_failed_sends() -> Result<(), String> {
        let mut link = Link::default();
        link.sync(0, &[animal(1), animal(2), animal(3), animal(4)])?;
        let mut v = animal(2);
        v.position[0] += 0.001;
        assert_eq!(
            link.sync(1, &[animal(4), animal(3), v.clone(), animal(1)])?,
            0
        );
        v.position[0] += 1.;
        let mut replacement = animal(4);
        replacement.model = "Cow".into();
        let batch = vec![animal(9), replacement, v.clone()];
        assert!(
            link.tx
                .send(
                    batch.iter().cloned().map(|v| (0., v)).collect(),
                    2,
                    |_, _| true,
                    |_| Err("full".into())
                )
                .is_err()
        );
        link.sync(3, &batch)?;
        assert_eq!(
            link.views.iter().map(|v| v.id).collect::<Vec<_>>(),
            [2, 9, 4]
        );
        assert_eq!(link.views[2].model, "Cow");
        assert!((link.views[0].position[0] - v.position[0]).abs() < 0.002);
        v.speed = 2.;
        v.yaw = TAU;
        let send = |v: CreatureView| vec![(0., v)];
        link.sync(4, &[animal(2)])?;
        assert_eq!(
            link.tx
                .send(send(v.clone()), 5, |_, _| false, |_| panic!())?,
            0
        );
        v.health = 0.1234567;
        link.tx.send(
            send(v.clone()),
            6,
            |_, _| false,
            |s| link.rx.apply(&mut link.views, &s).map(|_| 1),
        )?;
        assert_eq!(link.views[0].health, v.health);
        assert_eq!(link.views[0].speed, 2.);
        assert_eq!(link.views[0].yaw, 0.);
        link.sync(7, &[])?;
        link.sync(8, std::slice::from_ref(&v))?;
        assert_eq!(link.views[0].position, v.position);
        Ok(())
    }

    #[test]
    fn position_no_drift_and_absolute_resets() -> Result<(), String> {
        let mut v = animal(1);
        let mut link = Link::default();
        for i in 0..10000 {
            v.position[0] = 0.123 - i as f32 * 0.0137;
            link.sync(i, std::slice::from_ref(&v))?;
            assert!((link.views[0].position[0] - v.position[0]).abs() <= 1. / 512. + 0.00001);
        }
        for x in [100., 1e10, -1e10] {
            v.position[0] = x;
            link.sync(10001, std::slice::from_ref(&v))?;
            assert_eq!(link.rx.0[0].anchor, v.position);
            assert_eq!(link.views[0].position, v.position);
        }
        Ok(())
    }

    #[test]
    fn malformed_batches_are_atomic() -> Result<(), String> {
        let mut v = animal(1);
        v.pose = Some(View::default());
        let mut link = Link::default();
        link.sync(1, std::slice::from_ref(&v))?;
        let before = link.views.clone();
        let mut spawn = vec![0, 1];
        PackedCreature::pack(&v).spawn(&mut spawn, &v);
        for n in 0..=spawn.len() {
            assert!(
                link.rx
                    .apply(&mut link.views, &encode_base64(&spawn[..n]))
                    .is_err()
            );
        }
        for bad in [
            &[128, 0, 0][..],
            &[255; 11],
            &[1, 1, 0],
            &[2, 0, 0, 0],
            &[0, 0, 1, 1, 2],
            &[0, 0, 0, 0],
            &[0, 0, 0, 128, 8],
            &[0, 0, 0, 129, 4],
            &[0, 0, 0, 128, 2, 4],
            &[0, 0, 0, 16, 128, 8],
            &[0, 0, 0, 16, 1, 128, 128, 4],
            &[0, 0, 0, 64, 16],
            &[0, 0, 0, 64, 64],
            &[0, 0, 0, 128, 1, 0, 0, 128, 127],
            &[0, 0, 0, 1, 2, 0, 1, 2],
            &[0, 0, 0, 1, 2, 1],
            &[1, 0, 1, 1, 1, 255],
        ] {
            assert!(
                link.rx.apply(&mut link.views, &encode_base64(bad)).is_err(),
                "{bad:?}"
            );
        }
        assert_eq!(link.views, before);
        assert_eq!(link.rx.0, [PackedCreature::pack(&v)]);
        Ok(())
    }
}
