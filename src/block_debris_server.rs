//! Authoritative fragment requests; visual seed/counter never consumes gameplay RNG.
use crate::{authority::Core, block_debris::Emission, protocol::ServerMessage};
use bevy::math::Vec3;
impl Core {
    pub(crate) fn emit_debris(
        &mut self,
        value: u32,
        position: Vec3,
        strength: f32,
        distance_origin: Vec3,
        radius: f32,
    ) {
        if value & 1023 == 0 {
            return;
        }
        let Some(spec) =
            crate::block_properties::world_debris(&self.world, value, position, strength)
        else {
            return;
        };
        let id = self.blast.next_debris;
        self.blast.next_debris += 1;
        let event = Emission {
            id,
            value,
            position: position.to_array(),
            at: self.simulation.time().calendar.game_time,
            seed: crate::noise::hash(self.config.seed ^ id as u32 ^ (id >> 32) as u32 ^ 0x44454252),
            spec,
        };
        for &peer in &self.connected {
            // interact() temporarily owns the acting player outside the map.
            // That player is already within the authoritative mining reach.
            if self.players.get(&peer).is_none_or(|p| {
                Vec3::from_array(p.view.position).distance_squared(distance_origin)
                    < radius * radius
            }) {
                self.events.push((
                    peer,
                    ServerMessage::BlastEffect(crate::blast::Effect::Debris(event.clone())),
                ));
            }
        }
        self.save_requested = true;
    }
}
