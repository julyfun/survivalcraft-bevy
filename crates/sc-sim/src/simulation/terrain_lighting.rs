//! Derived lighting runs against the resident authoritative terrain and clock.
use super::{
    AuthorityWorld, ConnectedPlayers, Terrain,
    entities::{Identities, PlayerProjection},
    population::LogicalLight,
    timeflow::WorldTime,
};
use sc_world::lighting::sky;
use bevy::prelude::*;

impl AuthorityWorld {
    pub fn update_logical_lighting(&mut self) -> Result<(), String> {
        self.world
            .run_system_cached(update_logical_lighting)
            .map_err(|e| format!("Lighting system failed: {e}"))?
    }

    pub fn lighting(&self) -> &sc_world::lighting::State {
        &self.world.resource::<LogicalLight>().0
    }
    pub fn lighting_mut(&mut self) -> &mut sc_world::lighting::State {
        &mut self.world.resource_mut::<LogicalLight>().into_inner().0
    }
}
pub(super) fn update_logical_lighting(
    time: Res<WorldTime>,
    mut terrain: ResMut<Terrain>,
    mut light: ResMut<LogicalLight>,
    connected: Res<ConnectedPlayers>,
    identities: Res<Identities>,
    players: Query<&PlayerProjection>,
) -> Result<(), String> {
    let view = time.calendar.view(time.elapsed);
    let sky = sky(view.sky, view.moon);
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
    let mut added = std::collections::HashSet::new();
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
                added.insert(k);
            }
        }
        for k in terrain.light_dirty.drain() {
            if added.contains(&k) {
                state.invalidate_added(k.to_array());
            } else {
                state.invalidate(k.to_array());
            }
        }
    }
    if state.last_sky != Some(sky) {
        state.invalidate_all();
        state.last_sky = Some(sky);
    }
    let centers: Vec<_> = connected
        .0
        .iter()
        .filter_map(|id| identities.players.get(id))
        .filter_map(|&entity| players.get(entity).ok())
        .map(|player| {
            sc_world::terrain::key(Vec3::from_array(player.0.position).floor().as_ivec3()).to_array()
        })
        .collect();
    let budget = if centers.is_empty() { 2 } else { 8 };
    state.step_with(&*terrain, sky, budget, &centers, !added.is_empty());
    state.error().map_or(Ok(()), |error| Err(error.into()))
}
