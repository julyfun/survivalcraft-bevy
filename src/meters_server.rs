use crate::{
    authority::Core,
    meters,
    terrain::key,
    thermal::{self, Column, World},
};
use bevy::math::{IVec3, Vec3};
use std::collections::BTreeSet;
pub struct LiveWorld<'a> {
    pub world: &'a crate::terrain::Terrain,
    pub time: f64,
}
impl World for LiveWorld<'_> {
    fn value(&self, p: IVec3) -> u32 {
        self.world.value(p)
    }
    fn column(&self, x: i32, z: i32) -> Option<Column> {
        let k = key(IVec3::new(x, 0, z));
        let c = self.world.chunks.get(&k)?;
        let (t, h) = c.climate[((x & 15) + 16 * (z & 15)) as usize];
        let top = self
            .world
            .column(k, x & 15, z & 15)
            .iter()
            .rposition(|v| *v != 0)
            .unwrap_or(0) as i32;
        Some(Column {
            temperature: t as f32,
            humidity: h as f32,
            top,
            ready: true,
        })
    }
    fn season(&self) -> f32 {
        self.world.environment.season_temperature as f32
    }
    fn sky(&self) -> f32 {
        self.world.environment.sky_at(self.time)
    }
    fn rain(&self) -> f32 {
        self.world.weather.precipitation
    }
    fn ray_blocked(&self, a: Vec3, b: Vec3) -> bool {
        crate::raycast::segment_matching(self.world, a, b, |v| {
            let p = thermal::properties(v);
            p.collidable && !p.transparent
        })
        .is_some()
    }
}
struct Environment<'a> {
    core: &'a mut Core,
}
impl World for Environment<'_> {
    fn value(&self, p: IVec3) -> u32 {
        self.core.world.value(p)
    }
    fn column(&self, x: i32, z: i32) -> Option<Column> {
        LiveWorld {
            world: &self.core.world,
            time: self.core.simulation.time().elapsed,
        }
        .column(x, z)
    }
    fn season(&self) -> f32 {
        self.core.world.environment.season_temperature as f32
    }
    fn sky(&self) -> f32 {
        self.core
            .world
            .environment
            .sky_at(self.core.simulation.time().elapsed)
    }
    fn rain(&self) -> f32 {
        self.core.world.weather.precipitation
    }
    fn ray_blocked(&self, a: Vec3, b: Vec3) -> bool {
        LiveWorld {
            world: &self.core.world,
            time: self.core.simulation.time().elapsed,
        }
        .ray_blocked(a, b)
    }
}
impl meters::World for Environment<'_> {
    fn destroy(&mut self, p: IVec3) {
        self.core.simulation.spread_state_mut().destroy(
            &mut self.core.world,
            &self.core.catalog,
            p,
            0,
        );
        self.core.flush_spread_writes();
    }
    fn invalidate(&mut self, _p: IVec3) {
        self.core.save_requested = true;
    }
}
impl Core {
    pub(crate) fn discard_meters(&mut self, retained: &BTreeSet<[i32; 2]>) {
        if let Some(state) = self.meters.as_mut() {
            let stale: BTreeSet<_> = state
                .cells()
                .map(|m| [m.point[0].div_euclid(16), m.point[2].div_euclid(16)])
                .filter(|k| !retained.contains(k))
                .collect();
            for k in stale {
                state.discard(k);
            }
        }
        self.meter_chunks.retain(|k| retained.contains(k));
    }
    fn take_meters(&mut self) -> meters::State {
        self.meters.take().unwrap_or_default()
    }
    pub(crate) fn meters_changed(&mut self, p: IVec3) {
        if let Some(mut state) = self.meters.take() {
            state.changed(&mut Environment { core: self }, p);
            self.meters = Some(state);
        }
    }
    pub(crate) fn update_meters(&mut self) {
        let dt = self.sim_dt;
        let loaded: BTreeSet<_> = self
            .world
            .chunks
            .keys()
            .map(bevy::math::IVec2::to_array)
            .collect();
        let mut state = self.take_meters();
        let stale: BTreeSet<_> = state
            .cells()
            .map(|m| [m.point[0].div_euclid(16), m.point[2].div_euclid(16)])
            .filter(|k| !loaded.contains(k))
            .collect();
        for k in stale {
            state.discard(k);
        }
        let added: Vec<_> = loaded.difference(&self.meter_chunks).copied().collect();
        for k in &added {
            let origin = IVec3::new(k[0] * 16, 0, k[1] * 16);
            let points = self.world.chunks[&bevy::math::IVec2::from_array(*k)].positions_of(120);
            for p in points {
                let p = origin + p;
                if !state.cells().any(|m| m.point == p.to_array()) {
                    state.register(&mut Environment { core: self }, p);
                }
            }
        }
        self.meter_chunks = loaded;
        let time = self.simulation.time().elapsed;
        state.update(&mut Environment { core: self }, time, dt);
        state.process_modified(&mut Environment { core: self });
        self.meters = Some(state);
    }
    pub(crate) fn meters_modified(&mut self) {
        let mut state = self.take_meters();
        state.process_modified(&mut Environment { core: self });
        self.meters = Some(state);
    }
    pub(crate) fn meter_views(&self, position: [f32; 3]) -> Vec<meters::View> {
        self.meters
            .as_ref()
            .into_iter()
            .flat_map(super::meters::State::cells)
            .filter(|m| {
                IVec3::from_array(m.point)
                    .as_vec3()
                    .distance_squared(Vec3::from_array(position))
                    <= 128. * 128.
            })
            .map(|m| meters::View {
                cell: m.point,
                reading: m.reading,
            })
            .collect()
    }
}
