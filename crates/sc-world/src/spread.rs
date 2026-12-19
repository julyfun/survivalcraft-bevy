//! Original ordered terrain notifications and two-pass water/magma propagation.
use crate::{
    catalog::Catalog,
    fluids,
    terrain::{Terrain, key},
};
use bevy::math::IVec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
pub const NOTIFY: [IVec3; 7] = [
    IVec3::ZERO,
    IVec3::NEG_X,
    IVec3::X,
    IVec3::NEG_Y,
    IVec3::Y,
    IVec3::NEG_Z,
    IVec3::Z,
];
const SIDES: [IVec3; 4] = [IVec3::NEG_X, IVec3::X, IVec3::NEG_Z, IVec3::Z];
fn unique<T: PartialEq>(list: &mut Vec<T>, v: T) {
    if !list.contains(&v) {
        list.push(v);
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WashDrop {
    pub value: u32,
    pub count: u32,
    pub position: [f32; 3],
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Spread {
    pending: [Vec<[i32; 3]>; 2],
    modified: Vec<[i32; 3]>,
    /// Spawn records drained into the server's independent pickable subsystem.
    pub drops: Vec<WashDrop>,
    #[serde(skip)]
    pub debris: Vec<crate::block_debris::Request>,
    #[serde(default)]
    block_drops: Option<crate::block_drops::Drops>,
    #[serde(skip)]
    writes: Vec<[i32; 3]>,
    #[serde(skip)]
    added_magma: Vec<[i32; 3]>,
    #[serde(skip)]
    pub removed_pistons: Vec<(IVec3, u32)>,
}
pub fn periodic(time: f64, dt: f32, period: f64) -> bool {
    let boundary = (time / period).floor() * period;
    time >= boundary && time - f64::from(dt) < boundary
}
impl Spread {
    pub fn has_work(&self) -> bool {
        !self.modified.is_empty() || self.pending.iter().any(|v| !v.is_empty())
    }
    pub fn has_emissions(&self) -> bool {
        !self.drops.is_empty()
            || !self.debris.is_empty()
            || !self.writes.is_empty()
            || !self.added_magma.is_empty()
    }
    pub fn valid(&self) -> bool {
        self.pending
            .iter()
            .chain(std::iter::once(&self.modified))
            .all(|v| {
                let set: BTreeSet<_> = v.iter().collect();
                set.len() == v.len() && v.iter().all(|p| sc_core::is_valid_y(p[1]))
            })
            && self.drops.iter().all(|d| {
                d.value & 1023 != 0 && d.count > 0 && d.position.iter().all(|v| v.is_finite())
            })
    }
    pub fn pending(&self, k: usize) -> &[[i32; 3]] {
        &self.pending[k]
    }
    pub fn take_writes(&mut self) -> Vec<[i32; 3]> {
        std::mem::take(&mut self.writes)
    }
    pub fn take_added_magma(&mut self) -> Vec<[i32; 3]> {
        std::mem::take(&mut self.added_magma)
    }
    fn raw(&mut self, world: &mut Terrain, p: IVec3, value: u32) {
        if world.chunks.contains_key(&key(p)) && world.value(p) != value {
            if value & 1023 == 92 && world.get(p) != 92 {
                self.added_magma.push(p.to_array());
            }
            world.edit(p, value);
            self.writes.push(p.to_array());
        }
    }
    fn top(&mut self, world: &mut Terrain, p: IVec3) {
        if p.y + 1 < sc_core::WORLD_HEIGHT && world.chunks.contains_key(&key(p)) {
            let value = world.value(p);
            let id = (value & 1023) as u16;
            let top = !fluids::same_family(id, world.get(p + IVec3::Y));
            let next = (value & !(16 << 14)) | if top { 16 << 14 } else { 0 };
            self.raw(world, p, next);
        }
    }
    fn write(&mut self, world: &mut Terrain, p: IVec3, value: u32) {
        self.raw(world, p, value);
        unique(&mut self.modified, p.to_array());
    }
    /// Preserve terrain notifications without treating a transfer as a break.
    pub fn take_moving(&mut self, world: &mut Terrain, p: IVec3) {
        self.write(world, p, 0);
    }
    pub fn change(&mut self, world: &mut Terrain, p: IVec3, value: u32) {
        let value = value & !0x3c00;
        let old = world.value(p);
        if !sc_core::is_valid_y(p.y) || old == value {
            return;
        }
        if matches!(old & 1023, 237 | 238) && old & 1023 != value & 1023 {
            self.removed_pistons.push((p, old));
        }
        let removed_door = crate::block_updates::door((old & 1023) as u16)
            && !crate::block_updates::door((value & 1023) as u16);
        self.write(world, p, value);
        if old == u32::from(crate::treasure::GENERATOR) && value == 0 {
            // After reload the other half of a grave may still be on disk.
            for d in SIDES {
                if key(p + d) != key(p) {
                    world.ensure(key(p + d));
                }
            }
        }
        if removed_door {
            for cell in [p - IVec3::Y, p + IVec3::Y] {
                if crate::block_updates::door(world.get(cell)) {
                    self.write(world, cell, 0);
                }
            }
        }
        if matches!(value & 1023, 18 | 92) {
            self.top(world, p);
        }
    }
    pub fn process_modified(&mut self, world: &mut Terrain) {
        let modified = std::mem::take(&mut self.modified);
        for p in modified {
            let p = IVec3::from_array(p);
            for d in NOTIFY {
                let cell = p + d;
                let k = match world.get(cell) {
                    18 => 0,
                    92 => 1,
                    _ => continue,
                };
                unique(&mut self.pending[k], cell.to_array());
                if p.y == cell.y + 1 {
                    self.top(world, cell);
                }
            }
        }
    }
    pub fn update(&mut self, world: &mut Terrain, catalog: &Catalog, time: f64, dt: f32) {
        self.process_modified(world);
        for (k, period) in [0.25, 2.].into_iter().enumerate() {
            if periodic(time, dt, period) {
                let mut context = Context {
                    state: self,
                    world,
                    catalog,
                    kind: k,
                    sets: Vec::new(),
                    tool_level: 0,
                };
                for _ in 0..2 {
                    context.pass();
                }
            }
        }
    }
    pub fn drop_values(
        &mut self,
        world: &Terrain,
        catalog: &Catalog,
        value: u32,
        next: u32,
        tool: u32,
    ) -> Vec<crate::inventory::Slot> {
        self.drop_outcome(world, catalog, value, next, tool).drops
    }
    pub fn drop_outcome(
        &mut self,
        world: &Terrain,
        catalog: &Catalog,
        value: u32,
        next: u32,
        tool: u32,
    ) -> crate::block_drops::Outcome {
        self.streams(world.seed).get_for(catalog, value, next, tool)
    }
    fn streams(&mut self, seed: u32) -> &mut crate::block_drops::Drops {
        self.block_drops
            .get_or_insert_with(|| crate::block_drops::Drops::new(seed))
    }
    pub fn roll_treasure(&mut self, seed: u32, emit: impl FnMut(u32, bevy::math::Vec3)) {
        crate::treasure::roll(self.streams(seed).random(crate::treasure::GENERATOR), emit);
    }
    pub fn destroy(&mut self, world: &mut Terrain, catalog: &Catalog, p: IVec3, value: u32) {
        self.destroy_with_tool(world, catalog, p, value, 0);
    }
    pub fn destroy_no_drop(&mut self, world: &mut Terrain, p: IVec3) {
        let value = world.value(p);
        if value & 1023 != 0 {
            self.debris.push(crate::block_debris::Request {
                value,
                position: (p.as_vec3() + bevy::math::Vec3::splat(0.5)).to_array(),
                strength: 1.,
            });
            self.change(world, p, 0);
        }
    }
    pub fn destroy_with_tool(
        &mut self,
        world: &mut Terrain,
        catalog: &Catalog,
        p: IVec3,
        value: u32,
        tool_level: u32,
    ) {
        Context {
            state: self,
            world,
            catalog,
            kind: 0,
            sets: Vec::new(),
            tool_level,
        }
        .destroy(p, value);
    }
}
struct Context<'a> {
    tool_level: u32,
    state: &'a mut Spread,
    world: &'a mut Terrain,
    catalog: &'a Catalog,
    kind: usize,
    sets: Vec<(IVec3, u32)>,
}
impl Context<'_> {
    fn id(&self) -> u16 {
        if self.kind == 0 { 18 } else { 92 }
    }
    fn max(&self) -> i32 {
        if self.kind == 0 { 7 } else { 4 }
    }
    fn same(&self, id: u16) -> bool {
        fluids::same_family(self.id(), id)
    }
    fn blocker(&self, id: u16) -> bool {
        self.catalog.blocks.get(&id).is_none_or(|b| b.fluid_blocker)
    }
    fn set(&mut self, p: IVec3, v: u32) {
        if !self.sets.iter().any(|(q, _)| *q == p) {
            self.sets.push((p, v));
        }
    }
    fn change(&mut self, p: IVec3, v: u32) {
        self.state.change(self.world, p, v);
    }
    fn destroy(&mut self, p: IVec3, mut next: u32) {
        let value = self.world.value(p);
        let id = (value & 1023) as u16;
        // Destroying air skips both drop RNG and debris entirely.
        let outcome = if id != 0 {
            self.state
                .drop_outcome(self.world, self.catalog, value, next, self.tool_level)
        } else {
            crate::block_drops::Outcome::default()
        };
        if outcome.debris {
            self.state.debris.push(crate::block_debris::Request {
                value,
                position: (p.as_vec3() + bevy::math::Vec3::splat(0.5)).to_array(),
                strength: 1.,
            });
        }
        for drop in outcome.drops {
            if drop.count == 0 || drop.value & 1023 == 0 {
                continue;
            }
            if matches!(id, 226 | 229 | 232 | 233) {
                next = 18 | ((value >> 14) & 15) << 14;
            }
            self.state.drops.push(WashDrop {
                value: drop.value,
                count: drop.count,
                position: (p.as_vec3() + bevy::math::Vec3::splat(0.5)).to_array(),
            });
        }
        self.change(p, next);
    }
    fn interact(&mut self, p: IVec3, value: u32) -> bool {
        let id = self.world.get(p);
        if (self.kind == 0 && id == 92) || (self.kind == 1 && fluids::is_water(id)) {
            self.destroy(p, 0);
            self.set(p, if self.kind == 0 { 3 } else { 67 });
            true
        } else if !self.blocker(id) {
            self.destroy(p, 0);
            self.set(p, value);
            true
        } else {
            false
        }
    }
    fn flow(&mut self, p: IVec3, level: i32) {
        if level > self.max() {
            return;
        }
        let value = self.world.value(p);
        if self.same((value & 1023) as u16) {
            if level < ((value >> 14) & 15) as i32 {
                self.set(p, replace_level(value, level));
            }
        } else {
            self.interact(p, u32::from(self.id()) | (level as u32) << 14);
        }
    }
    fn nearest(&self, p: IVec3, level: i32, visited: &mut HashMap<IVec3, i32>) -> i32 {
        if level > self.max() || level >= *visited.get(&p).unwrap_or(&i32::MAX) {
            return i32::MAX;
        }
        visited.insert(p, level);
        let v = self.world.value(p);
        let id = (v & 1023) as u16;
        if self.same(id) {
            if ((v >> 14) & 15) < level as u32 {
                return i32::MAX;
            }
        } else if self.blocker(id) {
            return i32::MAX;
        }
        let below = self.world.get(p + IVec3::NEG_Y);
        if self.same(below) || !self.blocker(below) {
            return level;
        }
        SIDES
            .into_iter()
            .map(|d| self.nearest(p + d, level + 1, visited))
            .fold(i32::MAX, i32::min)
    }
    fn pass(&mut self) {
        // This pass buffers writes; pending changes only after the pass ends.
        let count = self.state.pending[self.kind].len();
        let mut cursor = 0;
        while cursor < count {
            let cell = self.state.pending[self.kind][cursor];
            cursor += 1;
            let p = IVec3::from_array(cell);
            let value = self.world.value(p);
            let id = (value & 1023) as u16;
            if !self.same(id) {
                continue;
            }
            let level = ((value >> 14) & 15) as i32;
            let below = self.world.value(p + IVec3::NEG_Y);
            let mut min = self.max() + 1;
            let mut sources = 0;
            for d in SIDES {
                let v = self.world.value(p + d);
                if self.same((v & 1023) as u16) {
                    let l = ((v >> 14) & 15) as i32;
                    min = min.min(l);
                    if l == 0 {
                        sources += 1;
                    }
                }
            }
            if level != 0 && level <= min && !self.same(self.world.get(p + IVec3::Y)) {
                self.set(
                    p,
                    if min + 1 > self.max() {
                        0
                    } else {
                        replace_level(value, min + 1)
                    },
                );
                continue;
            }
            if self.kind == 0 && level != 0 && sources >= 2 {
                self.set(p, replace_level(value, 0));
            } else if self.same((below & 1023) as u16) {
                if (below >> 14) & 15 > 1 {
                    self.set(p + IVec3::NEG_Y, replace_level(below, 1));
                }
            } else if !self.interact(p + IVec3::NEG_Y, u32::from(self.id()) | 1 << 14)
                && level < self.max()
            {
                let mut visited = HashMap::new();
                let directions = [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z];
                let falls = directions.map(|d| self.nearest(p + d, level + 1, &mut visited));
                let best = falls[0].min(falls[1]).min(falls[2]).min(falls[3]);
                for (i, d) in directions.into_iter().enumerate() {
                    if falls[i] == best {
                        self.flow(p + d, level + 1);
                        for side in if i < 2 {
                            [IVec3::NEG_Z, IVec3::Z]
                        } else {
                            [IVec3::NEG_X, IVec3::X]
                        } {
                            self.flow(p + side, self.max());
                        }
                    }
                }
            }
        }
        self.state.pending[self.kind].clear();
        for (p, value) in std::mem::take(&mut self.sets) {
            let old = self.world.get(p);
            if fluids::max_level(old).is_some() && !fluids::same_family(old, (value & 1023) as u16)
            {
                self.destroy(p, value);
            } else {
                self.change(p, value);
            }
        }
        self.state.process_modified(self.world);
    }
}
fn replace_level(value: u32, level: i32) -> u32 {
    (value & !(15 << 14) & !0x3c00) | ((level as u32 & 15) << 14)
}
