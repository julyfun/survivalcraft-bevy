//! Authority Core extensions for block updates, saved headers, and world rules.
use crate::authority::{Config, Core, validate_save_version};
use bevy::math::Vec3;
use sc_world::world_rules::{Mode, Rules};
use serde::Deserialize;

impl Core {
    pub fn process_block_updates(&mut self) {
        let rules = self.tick_rules();
        let loose_enabled = self.loose_enabled();
        self.simulation
            .process_block_updates(rules, loose_enabled, &mut self.simulation_error);
    }

    pub fn rules(&self) -> Rules {
        self.simulation
            .world_rules()
            .cloned()
            .unwrap_or_else(|| Rules {
                continent: self.simulation.terrain().continent(),
                ..Rules::legacy(self.simulation.survival())
            })
    }

    pub fn mode(&self) -> Mode {
        self.simulation.play_mode()
    }

    pub fn mechanics(&self) -> bool {
        self.simulation.survival_mechanics()
    }

    pub fn check_client(
        &self,
        version: u32,
        capabilities: &sc_world::extensions::Capabilities,
    ) -> Result<(), &'static str> {
        if version != sc_world::protocol::VERSION {
            return Err("Protocol version mismatch");
        }
        if let Some(rules) = self.simulation.world_rules() {
            sc_world::extensions::require(&rules.extensions, capabilities)?;
            sc_world::extensions::require_installed(&rules.extensions)?;
        }
        Ok(())
    }

    pub fn apply_initial_rules(&mut self, mut rules: Rules) -> Result<(), String> {
        if (rules.mode != Mode::Creative) != self.simulation.survival() {
            return Err("Mode and inventory family mismatch".into());
        }
        sc_world::extensions::require_installed(&rules.extensions)?;
        rules.continent =
            crate::authority::terrain_settings(rules.continent, self.simulation.flat())?;
        if !rules.valid_saved() {
            return Err(sc_world::world_rules::INVALID_NAME.into());
        }
        rules.check_continent(self.simulation.terrain().continent())?;
        if !self.storage.save.exists() {
            self.simulation.time_mut().calendar.apply_seasons(&rules);
        } else if self.rules() != rules {
            return Err("Saved world rules differ from the requested rules".into());
        }
        self.simulation.set_world_rules(Some(rules))?;
        Ok(())
    }
}

/// Read only the launch header here; Core::open validates the complete simulation before use.
pub fn saved_config(path: &std::path::Path) -> Result<Config, String> {
    #[derive(Deserialize)]
    struct Header {
        version: u32,
        seed: u32,
        flat: bool,
        survival: bool,
        #[serde(default)]
        source: Option<std::path::PathBuf>,
    }
    let path = path.canonicalize().map_err(|e| e.to_string())?;
    let h: Header = serde_json::from_slice(&std::fs::read(&path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    validate_save_version(h.version)?;
    Ok(Config {
        natural_spawning: true,
        seed: h.seed,
        flat: h.flat,
        survival: h.survival,
        save: path,
        source: h.source,
    })
}

impl Core {
    pub fn actor_chase_frame(&self, a: &crate::authority::Actor) -> Option<sc_world::creature_chase::Body> {
        let body = a.body.as_ref()?;
        let (min, max) = body.bounds();
        let id = sc_world::locomotion::BodyId::Player(a.view.id);
        Some(sc_world::creature_chase::Body {
            id,
            position: Vec3::from_array(body.position),
            velocity: Vec3::from_array(body.velocity),
            min,
            max,
            eye: body.eye_with_yaw(a.view.yaw),
            rotation: sc_world::creature_motion::Rotation::yaw(a.view.yaw),
            category: self.simulation.catalog().creatures.combat["Player"].category,
            player: true,
            added: self.simulation.connected().contains(&a.view.id),
            health: a.view.health,
            immersion: body.immersion_depth,
            parent: None,
            standing: body.standing_body,
            hash: sc_world::creature_chase::body_hash(id),
        })
    }

    pub fn creature_chase_frame(
        &self,
        a: &crate::authority::Creature,
    ) -> Option<sc_world::creature_chase::Body> {
        let body = a.body.as_ref()?;
        let (min, max) = body.bounds();
        let id = sc_world::locomotion::BodyId::Creature(a.view.id);
        let position = Vec3::from_array(body.position);
        let rotation = a
            .navigation
            .as_ref()
            .map_or_else(|| sc_world::creature_motion::Rotation::yaw(a.view.yaw), |n| n.rotation);
        let axes = rotation.axes();
        let eye = if self
            .simulation
            .catalog()
            .creatures
            .fish
            .contains_key(&a.view.model)
        {
            sc_world::fish_model::eye(position, axes[1], rotation.forward(), body.profile.size)
        } else {
            position
                + axes[1] * 0.95 * body.profile.size[1]
                + rotation.forward() * 0.45 * body.profile.size[2]
        };
        Some(sc_world::creature_chase::Body {
            id,
            position,
            velocity: Vec3::from_array(body.velocity),
            min,
            max,
            eye,
            rotation,
            category: self
                .simulation
                .catalog()
                .creatures
                .escape
                .get(&a.view.model)
                .map_or(2, |p| p.category),
            player: false,
            added: true,
            health: a.view.health,
            immersion: body.immersion_depth,
            parent: None,
            standing: body.standing_body,
            hash: sc_world::creature_chase::body_hash(id),
        })
    }
}
