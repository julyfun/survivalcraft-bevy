//! Shared-Core creature frames and ordered brain/attack integration.
use crate::{
    authority::{Actor, Core, Creature},
    creature_chase::{self, Body},
    creature_motion::Rotation,
    locomotion::BodyId,
};
use bevy::math::Vec3;
impl Core {
    pub(crate) fn actor_chase_frame(&self, a: &Actor) -> Option<Body> {
        let body = a.body.as_ref()?;
        let (min, max) = body.bounds();
        let id = BodyId::Player(a.view.id);
        Some(Body {
            id,
            position: Vec3::from_array(body.position),
            velocity: Vec3::from_array(body.velocity),
            min,
            max,
            eye: body.eye_with_yaw(a.view.yaw),
            rotation: Rotation::yaw(a.view.yaw),
            category: self.simulation.combat_profiles().data().profiles["Player"].category,
            player: true,
            added: self.connected.contains(&a.view.id),
            health: a.view.health,
            immersion: body.immersion_depth,
            parent: None,
            standing: body.standing_body,
            hash: creature_chase::body_hash(id),
        })
    }
    pub(crate) fn creature_chase_frame(&self, a: &Creature) -> Option<Body> {
        let body = a.body.as_ref()?;
        let (min, max) = body.bounds();
        let id = BodyId::Creature(a.view.id);
        let position = Vec3::from_array(body.position);
        let rotation = a
            .navigation
            .as_ref()
            .map_or_else(|| Rotation::yaw(a.view.yaw), |n| n.rotation);
        let axes = rotation.axes();
        let eye = if self
            .simulation
            .model_profiles()
            .fish
            .contains_key(&a.view.model)
        {
            crate::fish_model::eye(position, axes[1], rotation.forward(), body.profile.size)
        } else {
            position
                + axes[1] * 0.95 * body.profile.size[1]
                + rotation.forward() * 0.45 * body.profile.size[2]
        };
        Some(Body {
            id,
            position,
            velocity: Vec3::from_array(body.velocity),
            min,
            max,
            eye,
            rotation,
            category: crate::creature_escape::data()
                .profiles
                .get(&a.view.model)
                .map_or(2, |p| p.category),
            player: false,
            added: true,
            health: a.view.health,
            immersion: body.immersion_depth,
            parent: None,
            standing: body.standing_body,
            hash: creature_chase::body_hash(id),
        })
    }
    pub(crate) fn chase_frame(&self, id: BodyId) -> Option<Body> {
        match id {
            BodyId::Player(id) => self.actor_chase_frame(self.players.get(&id)?),
            BodyId::Creature(id) => {
                self.creature_chase_frame(self.creatures.iter().find(|a| a.view.id == id)?)
            }
        }
    }
}
pub(crate) fn template(name: &str) -> &str {
    // Legacy residents used the baked model's default skin as their identity.
    // Convert those explicit aliases only when simulation resumes.
    match name {
        "Cow" => "Cow_Brown",
        "Bull" => "Bull_Brown",
        "Horse" => "Horse_Bay",
        "Wolf" => "Wolf_Gray",
        _ => name,
    }
}
pub(crate) fn chase_profile(name: &str) -> Option<&'static creature_chase::Profile> {
    creature_chase::profiles().get(name).filter(|p| p.chase)
}

impl Core {
    pub(crate) fn update_creature_brains(&mut self) -> Result<(), String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        let frame = crate::simulation::Frame {
            tick: self.tick,
            age: self.elapsed,
            game_time: self.calendar.game_time,
            dt: self.sim_dt,
        };
        let rules = crate::simulation::Rules {
            seed: self.config.seed,
            survival: self.config.survival,
            mode: self.mode() as u8,
            mechanics: self.mechanics(),
        };
        let sky = self.calendar.view(self.elapsed).sky;
        let output = self.simulation.brains(
            crate::simulation::brains::Context {
                terrain: &mut self.world,
                catalog: &mut self.catalog,
                lighting: &mut self.lighting,
                spatial: &mut self.body_space,
                paths: &mut self.paths,
                frame,
                rules,
                sky,
            },
            crate::simulation::brains::Batch {
                players: std::mem::take(&mut self.players),
                connected: self.connected.clone(),
                creatures: std::mem::take(&mut self.creatures),
                pickables: std::mem::take(&mut self.pickables),
                shared: self.combat.take(),
                audio: self.blast.material_audio.take(),
                friendly_fire: self.world_rules.as_ref().is_none_or(|r| r.friendly_fire),
            },
        )?;
        self.players = output.players;
        self.creatures = output.creatures;
        self.pickables = output.pickables;
        self.combat = output.shared;
        self.blast.material_audio = output.audio;
        self.blast
            .clothing_random
            .extend(output.events.clothing_random);
        self.blast.unsupported.extend(output.events.unsupported);
        self.events.extend(output.events.messages);
        self.save_requested |= output.events.save;
        if let Some(error) = output.events.error {
            return Err(error);
        }
        Ok(())
    }
}
