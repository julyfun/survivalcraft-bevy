//! Authority Core extensions for debug tools, starter supplies, block updates, and world rules.
use crate::authority::{Config, Core, validate_save_version};
use bevy::math::{IVec3, Vec3};
use sc_world::{
    debug_tools::Action,
    locomotion::EYE,
    protocol::PlayerId,
    starter_supplies::Manifest,
    terrain,
    world_rules::{Mode, Rules},
};
use serde::Deserialize;

impl Core {
    pub fn debug_command(&mut self, id: PlayerId, action: Action) -> Result<(), String> {
        const AUTH_REQUIRED: &str = "Debug commands require the enabled local host";
        let debug = self
            .simulation
            .debug()
            .filter(|_| self.local_owner == Some(id))
            .ok_or(AUTH_REQUIRED)?;
        match action {
            Action::Supplies => {
                if debug
                    .last_supplies
                    .is_some_and(|tick| self.tick().saturating_sub(tick) < 30)
                {
                    return Err(
                        "Resume play for a second before spawning more debug supplies".into(),
                    );
                }
                let manifest = debug.manifest.clone();
                let body = self
                    .player(id)
                    .ok_or("Unknown player")?
                    .body
                    .as_ref()
                    .ok_or("Missing player body")?;
                let position = Vec3::from_array(body.position).floor().as_ivec3();
                place_starter_supplies_near(&manifest, self, position)?;
                let tick = self.tick();
                self.simulation
                    .debug_mut()
                    .ok_or(AUTH_REQUIRED)?
                    .last_supplies = Some(tick);
            }
            Action::LevelUp | Action::LevelDown => {
                let delta = if matches!(action, Action::LevelUp) {
                    1.
                } else {
                    -1.
                };
                self.simulation.adjust_player_level(id, delta)?;
            }
        }
        self.simulation.request_save(true);
        Ok(())
    }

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
            .unwrap_or_else(|| Rules::legacy(self.simulation.survival()))
    }

    pub fn mode(&self) -> Mode {
        self.simulation.play_mode()
    }

    pub fn mechanics(&self) -> bool {
        self.simulation.survival_mechanics()
    }

    pub fn apply_initial_rules(&mut self, rules: Rules) -> Result<(), String> {
        if (rules.mode != Mode::Creative) != self.simulation.survival() {
            return Err("Mode and inventory family mismatch".into());
        }
        if !rules.valid() {
            return Err("World name must contain 1..14 ASCII letters/digits/spaces, beginning and ending with a letter/digit".into());
        }
        if self.storage.save.exists() && self.rules() != rules {
            return Err("Saved world rules differ from the requested rules".into());
        }
        self.simulation.set_world_rules(Some(rules));
        Ok(())
    }
}

pub fn place_starter_supplies(manifest: &Manifest, core: &mut Core) -> Result<Vec<[i32; 3]>, String> {
    if core.simulation.player_count() != 0
        || !core.simulation.chests_snapshot().is_empty()
        || core.storage.source.is_some()
    {
        return Err("Starter supplies require an unoccupied new world".into());
    }
    let spawn = IVec3::new(
        core.simulation.spawn_point()[0].floor() as i32,
        (core.simulation.spawn_point()[1] - EYE).floor() as i32,
        core.simulation.spawn_point()[2].floor() as i32,
    );
    place_starter_supplies_near(manifest, core, spawn)
}

/// Called only after the authority verifies the debug operator. Position is
/// taken from the server's body, never supplied by the client.
pub fn place_starter_supplies_near(
    manifest: &Manifest,
    core: &mut Core,
    spawn: IVec3,
) -> Result<Vec<[i32; 3]>, String> {
    let loadouts = manifest.resolve()?;
    let mut cells = Vec::new();
    'search: for radius in 3i32..=10 {
        for z in -radius..=radius {
            for x in -radius..=radius {
                if x.abs() != radius && z.abs() != radius {
                    continue;
                }
                let p = spawn + IVec3::new(x, 0, z);
                core.simulation.terrain_mut().ensure(terrain::key(p));
                for dy in (-4..=4).rev() {
                    let p = p + IVec3::Y * dy;
                    if !(1..254).contains(&p.y)
                        || core.simulation.terrain().get(p) != 0
                        || core.simulation.terrain().get(p + IVec3::Y) != 0
                    {
                        continue;
                    }
                    let ground = core.simulation.terrain().get(p - IVec3::Y);
                    if !core.simulation.terrain().collidable[ground as usize]
                        || matches!(ground, 12..=15 | 225 | 256 | 263)
                    {
                        continue;
                    }
                    if cells
                        .iter()
                        .any(|old: &IVec3| (old.x - p.x).abs() < 2 && (old.z - p.z).abs() < 2)
                    {
                        continue;
                    }
                    cells.push(p);
                    break;
                }
                if cells.len() == loadouts.len() {
                    break 'search;
                }
            }
        }
    }
    if cells.len() != loadouts.len() {
        return Err("No clear ground near spawn for starter chests".into());
    }
    for (cell, items) in cells.iter().copied().zip(loadouts) {
        core.edit(cell, 45);
        let mut chest = core.add_chest(cell)?;
        for (slot, (value, count)) in items.into_iter().enumerate() {
            if !chest.add(slot, value, count) {
                return Err("Starter chest slot capacity mismatch".into());
            }
        }
    }
    Ok(cells.into_iter().map(|p| p.to_array()).collect())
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
            category: self.simulation.combat_profiles().data().profiles["Player"].category,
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
            .model_profiles()
            .fish
            .contains_key(&a.view.model)
        {
            sc_core::fish_model::eye(position, axes[1], rotation.forward(), body.profile.size)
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
            category: sc_world::creature_escape::data()
                .profiles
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
