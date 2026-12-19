//! Blast persistence, snapshots, and external entry points.
use crate::{
    authority::Core,
    simulation::{AuthorityWorld, blast_runtime::Runtime as BlastRuntime},
};
use sc_world::{
    explosions,
    locomotion::BodyId,
    projectiles,
};
use sc_core::noise::Random;
use bevy::math::{IVec3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
pub use sc_world::blast::{Effect, campfire_sound};
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fuse {
    pub cell: [i32; 3],
    pub remaining: f32,
}
/// Persisted blast state. Loading installs the runtime fields into ECS.
#[derive(Serialize, Deserialize)]
pub struct State {
    #[serde(skip)]
    pub imported_bomb_registered: BTreeSet<u64>,
    #[serde(default, rename = "material_audio")]
    imported_material_audio: Option<sc_world::material_audio::State>,
    #[serde(default = "first_debris", rename = "next_debris")]
    imported_visual_sequence: u64,
    #[serde(rename = "explosions")]
    pub imported_explosions: explosions::State,
    #[serde(rename = "projectiles")]
    pub imported_projectiles: projectiles::State,
    #[serde(rename = "next_projectile")]
    pub imported_next_projectile: u64,
    /// Save/import projection; live fuses reside in AuthorityWorld.
    #[serde(rename = "fuses")]
    pub imported_fuses: Vec<Fuse>,
    #[serde(default)]
    #[serde(rename = "on_fire")]
    pub imported_on_fire: BTreeMap<u64, sc_world::on_fire::State>,
    #[serde(default)]
    #[serde(rename = "fire")]
    pub imported_fire: Option<sc_world::fire::State>,
    #[serde(default)]
    #[serde(rename = "campfire")]
    pub imported_campfire: Option<sc_world::campfire::State>,
    #[serde(default)]
    #[serde(rename = "fire_audio_random")]
    pub imported_fire_audio_random: BTreeMap<u64, Random>,
    pub fuse_random: Random,
    pub grass_random: Random,
    pub arrow_random: Random,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub egg_random: Option<Random>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "throw_random")]
    pub imported_throw_random: Option<Random>,
    pub bullet_random: Random,
    #[serde(rename = "match_random")]
    imported_match_random: Random,
    pub attack_random: Random,
    pub unsupported: BTreeSet<String>,
}
#[derive(Serialize, Deserialize)]
pub struct Saved {
    state: State,
    entities: Vec<projectiles::SavedProjectile>,
    // Version 10 authority receipt: preserve original live integration and original
    // save projection, but never reapply a completed hit after an immediate save.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    retired: Vec<u64>,
}
fn first_debris() -> u64 {
    1
}
impl State {
    pub fn new(seed: u32) -> Self {
        let impact = BlastRuntime::new(seed);
        Self {
            imported_bomb_registered: BTreeSet::new(),
            imported_material_audio: None,
            imported_visual_sequence: 1,
            imported_explosions: explosions::State::new(seed ^ 0x455850),
            imported_projectiles: projectiles::State::new(seed ^ 0x50524a),
            imported_next_projectile: 1,
            imported_fuses: Vec::new(),
            imported_on_fire: BTreeMap::new(),
            imported_fire: Some(sc_world::fire::State::new(seed ^ 0x464952)),
            imported_campfire: Some(sc_world::campfire::State::new(seed ^ 0x43414d)),
            imported_fire_audio_random: BTreeMap::new(),
            fuse_random: Random::new(seed ^ 0x465553),
            grass_random: impact.grass_random,
            arrow_random: impact.arrow_random,
            egg_random: impact.egg_random,
            imported_throw_random: None,
            bullet_random: impact.bullet_random,
            imported_match_random: Random::new(seed ^ 0x4d4154),
            attack_random: impact.attack_random,
            unsupported: impact.unsupported,
        }
    }
    pub fn save(mut self) -> Saved {
        let entities = self.imported_projectiles.save_entities();
        let retired = if self.egg_random.is_some() || self.imported_throw_random.is_some() {
            self.imported_projectiles
                .items
                .iter()
                .filter(|p| p.removed)
                .map(|p| p.id)
                .collect()
        } else {
            Vec::new()
        };
        self.imported_projectiles.items.clear();
        Saved {
            state: self,
            entities,
            retired,
        }
    }
    pub fn load(saved: Saved) -> Result<Self, String> {
        let mut state = saved.state;
        let random = state.imported_projectiles.random.clone();
        let mut ids = BTreeSet::new();
        if state
            .imported_material_audio
            .as_ref()
            .is_some_and(|s| s.next == 0)
            || state.imported_visual_sequence == 0
            || state.imported_on_fire.values().any(|f| !f.valid())
            || state.imported_campfire.as_ref().is_some_and(|f| !f.valid())
            || state.imported_fire.as_ref().is_some_and(|f| !f.valid())
            || saved.entities.iter().any(|p| {
                p.id == 0
                    || p.id >= state.imported_next_projectile
                    || !ids.insert(p.id)
                    || p.value & 1023 == 0
                    || !Vec3::from_array(p.position).is_finite()
                    || !Vec3::from_array(p.velocity).is_finite()
                    || !p.creation_time.is_finite()
            })
            || state
                .imported_fuses
                .iter()
                .any(|f| !f.remaining.is_finite() || !sc_core::is_valid_y(f.cell[1]))
            || state.imported_explosions.queued.iter().any(|r| {
                !r.pressure.is_finite() || r.pressure <= 0. || !sc_core::is_valid_y(r.cell[1])
            })
        {
            return Err("Invalid saved explosion/projectile state".into());
        }
        let retired: BTreeSet<_> = saved.retired.iter().copied().collect();
        if retired.len() != saved.retired.len() || retired.iter().any(|id| !ids.contains(id)) {
            return Err("Invalid retired projectile receipt".into());
        }
        let entities = saved
            .entities
            .into_iter()
            .filter(|p| !retired.contains(&p.id))
            .collect();
        state.imported_projectiles = projectiles::State::load_entities(0, entities);
        state.imported_projectiles.random = random;
        crate::simulation::munitions::register_loaded_bombs(
            &mut state.imported_projectiles.items,
            &mut state.imported_bomb_registered,
        )?;
        Ok(state)
    }
}
impl AuthorityWorld {
    pub fn reset_weather_blast_effects(&mut self, seed: u32) -> Result<(), String> {
        let mut state = State::new(seed);
        state.restore_body_fire_and_effects(self)?;
        *self.fuse_random_mut() = state.fuse_random;
        *self.blast_runtime_mut() = BlastRuntime::new(seed);
        Ok(())
    }
    pub fn restore_blast_state(&mut self, mut state: State) -> Result<(), String> {
        state.restore_body_fire_and_effects(self)?;
        self.restore_throw_random(state.imported_throw_random);
        *self.terrain_fire_mut() = crate::simulation::fires::Store {
            state: state.imported_fire,
            audio_random: state.imported_fire_audio_random,
            ..Default::default()
        };
        self.restore_campfires(state.imported_campfire);
        self.restore_projectiles(
            state.imported_projectiles,
            state.imported_next_projectile,
            state.imported_bomb_registered,
        )?;
        self.restore_explosions(state.imported_explosions)?;
        self.restore_fuses(state.imported_fuses)?;
        *self.fuse_random_mut() = state.fuse_random;
        *self.blast_runtime_mut() = BlastRuntime {
            grass_random: state.grass_random,
            arrow_random: state.arrow_random,
            egg_random: state.egg_random,
            bullet_random: state.bullet_random,
            attack_random: state.attack_random,
            unsupported: state.unsupported,
        };
        Ok(())
    }
    pub fn saved_blast(&self) -> Saved {
        let runtime = self.blast_runtime();
        let body = self.saved_body_fire();
        let fire = self.terrain_fire();
        let throwing = self.weapon_randoms().throwing.clone();
        let receipts = runtime.egg_random.is_some() || throwing.is_some();
        Saved {
            state: State {
                imported_bomb_registered: BTreeSet::new(),
                imported_material_audio: self.material_audio().cloned(),
                imported_visual_sequence: self.visual_sequence(),
                imported_explosions: self.explosion_state().clone(),
                imported_projectiles: projectiles::State {
                    random: self.projectile_random().clone(),
                    items: Vec::new(),
                },
                imported_next_projectile: self.projectile_next(),
                imported_fuses: self.fuses(),
                imported_on_fire: body.states,
                imported_fire: fire.state.clone(),
                imported_campfire: self.campfire_state().clone(),
                imported_fire_audio_random: fire.audio_random.clone(),
                fuse_random: self.fuse_random().clone(),
                grass_random: runtime.grass_random.clone(),
                arrow_random: runtime.arrow_random.clone(),
                egg_random: runtime.egg_random.clone(),
                imported_throw_random: throwing,
                bullet_random: runtime.bullet_random.clone(),
                imported_match_random: body.matches,
                attack_random: runtime.attack_random.clone(),
                unsupported: runtime.unsupported.clone(),
            },
            entities: self.saved_projectiles(),
            retired: if receipts {
                self.projectiles()
                    .filter(|p| p.removed)
                    .map(|p| p.id)
                    .collect()
            } else {
                Vec::new()
            },
        }
    }
}
impl State {
    fn restore_body_fire_and_effects(
        &mut self,
        simulation: &mut AuthorityWorld,
    ) -> Result<(), String> {
        let matches = self.imported_match_random.clone();
        simulation.restore_body_fire(crate::simulation::ignition::Saved {
            states: std::mem::take(&mut self.imported_on_fire),
            matches,
        });
        simulation.restore_material_audio(self.imported_material_audio.take());
        simulation.restore_visual_sequence(self.imported_visual_sequence);
        Ok(())
    }
}
fn ids(core: &Core) -> Vec<BodyId> {
    core.simulation
        .connected()
        .iter()
        .map(|&id| BodyId::Player(id))
        .chain(core.creatures().map(|c| BodyId::Creature(c.view.id)))
        .collect()
}
pub fn terrain_on_fire(terrain: &sc_world::terrain::Terrain, p: IVec3) -> bool {
    for (face, d) in [IVec3::Z, IVec3::X, IVec3::NEG_Z, IVec3::NEG_X]
        .into_iter()
        .enumerate()
    {
        let v = terrain.value(p + d);
        if v & 1023 == 104 && (v >> 14) & (1 << ((face + 2) % 4)) != 0 {
            return true;
        }
    }
    let above = terrain.value(p + IVec3::Y);
    above & 1023 == 104 && above >> 14 == 0
}
impl Core {
    pub fn burning_views(&self, center: Vec3) -> Vec<sc_world::on_fire::View> {
        ids(self)
            .into_iter()
            .filter_map(|id| {
                let s = self.simulation.body_fire(id)?;
                if s.duration <= 0. && !s.touches && !s.particles {
                    return None;
                }
                let body = self.body(id)?;
                let (min, max) = body.bounds();
                let position = if s.particles {
                    Vec3::from_array(s.particle_position)
                } else {
                    0.5 * (min + max)
                };
                if sc_world::explosions::length(position - center) > 128. {
                    return None;
                }
                Some(sc_world::on_fire::View {
                    id,
                    position: position.to_array(),
                    feet: body.position,
                    radius: if s.particles {
                        s.radius
                    } else {
                        0.5 * (max.x - min.x).min(max.z - min.z)
                    },
                    duration: s.duration,
                    touches: s.touches,
                    emitting: s.particles,
                })
            })
            .collect()
    }
    pub fn initialize_blast_bodies(&mut self) {
        if let Err(error) = self.simulation.prepare_blast_bodies() {
            self.simulation_error.get_or_insert(error);
        }
    }
    pub fn queue_explosion(&mut self, request: explosions::Request) {
        let survival = self
            .simulation_error
            .is_none()
            .then_some(self.simulation.survival());
        if let Err(error) = self.simulation.admit_blast(request, survival) {
            self.simulation_error.get_or_insert(error);
        }
        self.simulation.request_save(true);
    }
    pub fn ignite_fuse(&mut self, p: IVec3) -> bool {
        match self
            .simulation
            .ignite_fuse(p.to_array(), self.simulation.terrain().value(p))
        {
            Ok(ignited) => ignited,
            Err(error) => {
                self.simulation_error = Some(error);
                false
            }
        }
    }
    pub fn queue_pending_blasts(&mut self) {
        let survival = self
            .simulation_error
            .is_none()
            .then_some(self.simulation.survival());
        match self.simulation.admit_deferred_blasts(survival) {
            Ok(_) => {}
            Err(error) => {
                self.simulation_error.get_or_insert(error);
            }
        }
    }
    pub fn update_blasts(&mut self) {
        if let Err(error) = self.simulation.run_blast_step(
            self.tick_rules(),
            self.loose_enabled(),
            self.simulation.friendly_fire(),
        ) {
            self.simulation_error = Some(error);
        }
    }
}
