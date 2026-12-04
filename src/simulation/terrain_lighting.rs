//! Derived lighting runs against the resident authoritative terrain and clock.
use super::{AuthorityWorld, Terrain, population::LogicalLight, timeflow::WorldTime};
use crate::lighting::sky;
use bevy::prelude::*;

impl AuthorityWorld {
    #[cfg(test)]
    pub(crate) fn update_logical_lighting(&mut self) -> Result<(), String> {
        update_logical_lighting(&mut self.world)
    }

    pub fn lighting(&self) -> &crate::lighting::State {
        &self.world.resource::<LogicalLight>().0
    }
    #[cfg(test)]
    pub fn lighting_mut(&mut self) -> &mut crate::lighting::State {
        &mut self.world.resource_mut::<LogicalLight>().into_inner().0
    }
}
pub(super) fn update_logical_lighting(world: &mut World) -> Result<(), String> {
    let time = world.resource::<WorldTime>();
    let view = time.calendar.view(time.elapsed);
    world
        .run_system_cached_with(advance, sky(view.sky, view.moon))
        .map_err(|e| format!("Lighting system failed: {e}"))?
}
fn advance(
    In(sky): In<u8>,
    mut terrain: ResMut<Terrain>,
    mut light: ResMut<LogicalLight>,
) -> Result<(), String> {
    let state = &mut light.0;
    if let Some(error) = state.error() {
        return Err(error.into());
    }
    if state.last_sky == Some(sky)
        && terrain.light_dirty.is_empty()
        && state.chunks.len() == terrain.chunks.len()
        && state.settled()
    {
        return Ok(());
    }
    if !terrain.light_dirty.is_empty() || state.chunks.len() != terrain.chunks.len() {
        let removed: Vec<_> = state
            .chunks
            .keys()
            .copied()
            .filter(|k| {
                !terrain
                    .chunks
                    .contains_key(&bevy::math::IVec2::from_array(*k))
            })
            .collect();
        for k in removed {
            state.remove(k);
            state.invalidate(k);
        }
        for (&k, terrain) in &terrain.chunks {
            if !state.chunks.contains_key(&k.to_array()) {
                let c = state.ensure(k.to_array());
                for (s, &(t, h)) in c.shafts.iter_mut().zip(&terrain.climate) {
                    *s = (u32::from(t) << 8) | (u32::from(h) << 12);
                }
            }
        }
        for k in terrain.light_dirty.drain() {
            state.invalidate(k.to_array());
        }
    }
    if state.last_sky != Some(sky) {
        state.invalidate_all();
        state.last_sky = Some(sky);
    }
    state.step(&*terrain, sky, 2);
    state.error().map_or(Ok(()), |error| Err(error.into()))
}
