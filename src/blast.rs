//! Server integration of the original explosion and projectile kernels.
use crate::{
    authority::Core,
    explosions::{self, BlastBody, BlastPickable, Debris, Dynamics, World as _},
    inventory::Slot,
    locomotion::{Body, BodyId},
    noise::Random,
    projectiles::{self, BodyHit, Projectile},
    protocol::ServerMessage,
    terrain::{RayHit, key},
};
use bevy::math::{IVec3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Effect {
    GunSmoke {
        position: [f32; 3],
        direction: [f32; 3],
        seed: u32,
        serial: u64,
    },
    Explosion {
        center: [i32; 3],
        particles: Vec<([i32; 3], f32)>,
        sound: u8,
        pitch: Option<f32>,
        sound_position: [i32; 3],
    },
    Sound {
        directory: String,
        pitch: f32,
        position: [f32; 3],
        minimum: f32,
    },
    CreatureSound {
        directory: String,
        pitch: f32,
        position: [f32; 3],
        minimum: f32,
    },
    DeathParticles {
        position: [f32; 3],
        size: f32,
        seed: u32,
        serial: u64,
    },
    Debris(crate::block_debris::Emission),
    Splash {
        magma: bool,
        position: [f32; 3],
    },
    BurntDebris {
        cell: [i32; 3],
        batch: u64,
    },
}
impl Effect {
    fn position(&self) -> Vec3 {
        match self {
            Self::Explosion { center, .. } => IVec3::from_array(*center).as_vec3(),
            Self::GunSmoke { position, .. } | Self::DeathParticles { position, .. } => {
                Vec3::from_array(*position)
            }
            Self::Debris(e) => Vec3::from_array(e.position),
            Self::BurntDebris { cell, .. } => IVec3::from_array(*cell).as_vec3(),
            Self::Sound { position, .. }
            | Self::CreatureSound { position, .. }
            | Self::Splash { position, .. } => Vec3::from_array(*position),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fuse {
    pub cell: [i32; 3],
    pub remaining: f32,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct State {
    #[serde(skip)]
    pub(crate) imported_bomb_registered: BTreeSet<u64>,
    #[serde(default)]
    pub material_audio: Option<crate::material_audio::State>,
    #[serde(default = "first_debris")]
    pub next_debris: u64,
    #[serde(rename = "explosions")]
    pub(crate) imported_explosions: explosions::State,
    #[serde(rename = "projectiles")]
    pub(crate) imported_projectiles: projectiles::State,
    #[serde(rename = "next_projectile")]
    pub(crate) imported_next_projectile: u64,
    /// Save/import projection; live fuses reside in AuthorityWorld.
    #[serde(rename = "fuses")]
    pub(crate) imported_fuses: Vec<Fuse>,
    pub player_fire: BTreeMap<u64, f32>,
    pub creature_fire: BTreeMap<u64, f32>,
    #[serde(default)]
    pub on_fire: BTreeMap<u64, crate::on_fire::State>,
    #[serde(rename = "fires")]
    pub(crate) imported_fires: Vec<([i32; 3], f32)>,
    #[serde(default)]
    #[serde(rename = "fire")]
    pub(crate) imported_fire: Option<crate::fire::State>,
    #[serde(default)]
    #[serde(rename = "campfire")]
    pub(crate) imported_campfire: Option<crate::campfire::State>,
    #[serde(default)]
    #[serde(rename = "fire_audio_random")]
    pub(crate) imported_fire_audio_random: BTreeMap<u64, Random>,
    pub fuse_random: Random,
    pub grass_random: Random,
    pub arrow_random: Random,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub egg_random: Option<Random>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub throw_random: Option<Random>,
    pub bullet_random: Random,
    pub match_random: Random,
    pub attack_random: Random,
    pub clothing_random: BTreeMap<u64, Random>,
    pub unsupported: BTreeSet<String>,
    #[serde(skip)]
    pub modified: Vec<[i32; 3]>,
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
impl Saved {
    pub(crate) fn with_fuses(mut self, fuses: Vec<Fuse>) -> Self {
        self.state.imported_fuses = fuses;
        self
    }
    pub(crate) fn with_projectiles(
        mut self,
        simulation: &crate::simulation::AuthorityWorld,
    ) -> Self {
        self.entities = simulation.saved_projectiles();
        self.retired.clear();
        let receipts = self.state.egg_random.is_some() || self.state.throw_random.is_some();
        for p in simulation.projectiles() {
            if receipts && p.removed {
                self.retired.push(p.id);
            }
        }
        self.state.imported_projectiles.items.clear();
        self.state.imported_projectiles.random = simulation.projectile_random().clone();
        self.state.imported_next_projectile = simulation.projectile_next();
        self
    }
    fn with_terrain_fire(mut self, simulation: &crate::simulation::AuthorityWorld) -> Self {
        let fire = simulation.terrain_fire();
        self.state.imported_fire = fire.state.clone();
        self.state.imported_fires = fire.legacy.clone();
        self.state.imported_fire_audio_random = fire.audio_random.clone();
        self.state.imported_campfire = simulation.campfire_state().clone();
        self
    }
    fn with_explosions(mut self, simulation: &crate::simulation::AuthorityWorld) -> Self {
        self.state.imported_explosions = simulation.explosion_state().clone();
        self
    }
    pub(crate) fn dynamic_entities(&self) -> bool {
        self.state.egg_random.is_some()
            || self.state.throw_random.is_some()
            || !self.retired.is_empty()
    }
}
fn first_debris() -> u64 {
    1
}
impl State {
    pub fn new(seed: u32) -> Self {
        Self {
            imported_bomb_registered: BTreeSet::new(),
            material_audio: None,
            next_debris: 1,
            imported_explosions: explosions::State::new(seed ^ 0x455850),
            imported_projectiles: projectiles::State::new(seed ^ 0x50524a),
            imported_next_projectile: 1,
            imported_fuses: Vec::new(),
            player_fire: BTreeMap::new(),
            creature_fire: BTreeMap::new(),
            on_fire: BTreeMap::new(),
            imported_fires: Vec::new(),
            imported_fire: Some(crate::fire::State::new(seed ^ 0x464952)),
            imported_campfire: Some(crate::campfire::State::new(seed ^ 0x43414d)),
            imported_fire_audio_random: BTreeMap::new(),
            fuse_random: Random::new(seed ^ 0x465553),
            grass_random: Random::new(seed ^ 0x475241),
            arrow_random: Random::new(seed ^ 0x415252),
            egg_random: None,
            throw_random: None,
            bullet_random: Random::new(seed ^ 0x42554c),
            match_random: Random::new(seed ^ 0x4d4154),
            attack_random: Random::new(seed ^ 0x415454),
            clothing_random: BTreeMap::new(),
            unsupported: BTreeSet::new(),
            modified: Vec::new(),
        }
    }
    pub fn save(&self) -> Saved {
        let mut state = self.clone();
        let entities = state.imported_projectiles.save_entities();
        state.imported_projectiles.items.clear();
        let retired = if state.egg_random.is_some() || state.throw_random.is_some() {
            self.imported_projectiles
                .items
                .iter()
                .filter(|p| p.removed)
                .map(|p| p.id)
                .collect()
        } else {
            Vec::new()
        };
        Saved {
            state,
            entities,
            retired,
        }
    }
    pub fn load(saved: Saved) -> Result<Self, String> {
        let mut state = saved.state;
        let random = state.imported_projectiles.random.clone();
        let mut ids = BTreeSet::new();
        if state.material_audio.as_ref().is_some_and(|s| s.next == 0)
            || state.next_debris == 0
            || state.on_fire.values().any(|f| !f.valid())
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
                .any(|f| !f.remaining.is_finite() || !(0..256).contains(&f.cell[1]))
            || state.imported_explosions.queued.iter().any(|r| {
                !r.pressure.is_finite() || r.pressure <= 0. || !(0..256).contains(&r.cell[1])
            })
            || state
                .player_fire
                .values()
                .chain(state.creature_fire.values())
                .any(|v| !v.is_finite() || *v < 0.)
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
    pub fn has_work(&self) -> bool {
        self.on_fire
            .values()
            .any(|s| s.duration > 0. || s.touches || s.particles)
            || !self.imported_explosions.queued.is_empty()
            || !self.imported_projectiles.items.is_empty()
            || !self.imported_fuses.is_empty()
            || !self.imported_fires.is_empty()
            || self
                .imported_fire
                .as_ref()
                .is_some_and(super::fire::State::has_work)
    }
}
fn encoded(id: BodyId) -> u64 {
    match id {
        BodyId::Player(i) => i << 1,
        BodyId::Creature(i) => (i << 1) | 1,
    }
}
fn decoded(id: u64) -> BodyId {
    if id & 1 == 0 {
        BodyId::Player(id >> 1)
    } else {
        BodyId::Creature(id >> 1)
    }
}
fn ids(core: &Core) -> Vec<BodyId> {
    core.connected
        .iter()
        .map(|&id| BodyId::Player(id))
        .chain(core.creatures().map(|c| BodyId::Creature(c.view.id)))
        .collect()
}
enum BodyMut<'w> {
    Native(&'w mut Body),
    Resident(bevy::ecs::change_detection::Mut<'w, Body>),
}
impl std::ops::Deref for BodyMut<'_> {
    type Target = Body;
    fn deref(&self) -> &Body {
        match self {
            Self::Native(body) => body,
            Self::Resident(body) => body,
        }
    }
}
impl std::ops::DerefMut for BodyMut<'_> {
    fn deref_mut(&mut self) -> &mut Body {
        match self {
            Self::Native(body) => body,
            Self::Resident(body) => body,
        }
    }
}
fn body_mut(core: &mut Core, id: BodyId) -> Result<BodyMut<'_>, String> {
    match id {
        BodyId::Player(id) => {
            let actor = core.players.get_mut(&id).ok_or("Blast player is missing")?;
            let body = actor
                .body
                .get_or_insert_with(|| Body::from_eye(Vec3::from_array(actor.view.position)));
            Ok(BodyMut::Native(body))
        }
        BodyId::Creature(id) => core
            .simulation
            .creature_body_mut(id)
            .map(BodyMut::Resident)
            .ok_or_else(|| "Blast creature body is missing".into()),
    }
}
fn fire(core: &Core, id: BodyId) -> f32 {
    if let Some(s) = core.blast.on_fire.get(&encoded(id)) {
        return s.duration;
    }
    match id {
        BodyId::Player(id) => core.blast.player_fire.get(&id),
        BodyId::Creature(id) => core.blast.creature_fire.get(&id),
    }
    .copied()
    .unwrap_or(0.)
}
fn set_fire(core: &mut Core, id: BodyId, duration: f32) {
    core.ignite_body(id, None, duration);
}
fn template(core: &Core, id: BodyId) -> Option<&str> {
    match id {
        BodyId::Player(_) => Some("Player"),
        BodyId::Creature(id) => Some(core.simulation.creature(id)?.view.model.as_str()),
    }
}
fn dynamic_bodies(core: &Core) -> Vec<BlastBody> {
    ids(core)
        .into_iter()
        .filter_map(|id| {
            let b = core.body(id)?;
            let (min, max) = b.bounds();
            Some(BlastBody {
                position: b.position,
                bounds_min: min.to_array(),
                bounds_max: max.to_array(),
                mass: b.profile.mass,
                impulse: b.total_impulse,
                shaking: b.shaking,
                health: Some(match id {
                    BodyId::Player(id) => core.players.get(&id)?.view.health,
                    BodyId::Creature(id) => core.simulation.creature(id)?.view.health,
                }),
                invulnerable: matches!(id, BodyId::Player(_)) && !core.config.survival,
                hitpoints: None,
                fire: core.body_fire_supported(id).then(|| fire(core, id)),
            })
        })
        .collect()
}
fn dynamic_pickables(core: &Core) -> Vec<BlastPickable> {
    core.simulation
        .pickables()
        .map(|p| BlastPickable {
            value: p.value,
            count: p.count as i32,
            position: p.position,
            velocity: p.velocity,
            to_remove: p.removed,
        })
        .collect()
}
fn dynamic_projectiles(core: &Core) -> Vec<Debris> {
    core.simulation
        .projectiles()
        .map(|p| Debris {
            value: p.value,
            position: p.position,
            velocity: p.velocity,
            angular: p.angular,
            stop: p.stop,
            incendiary: p.incendiary,
            trail: p.trail.as_ref().map(|t| explosions::Trail {
                size: t.size,
                duration: t.duration,
            }),
        })
        .collect()
}
fn apply_bodies(core: &mut Core, bodies: &[BlastBody]) {
    for (id, state) in ids(core).into_iter().zip(bodies) {
        {
            let mut body = match body_mut(core, id) {
                Ok(body) => body,
                Err(error) => {
                    core.simulation_error = Some(error);
                    return;
                }
            };
            body.total_impulse = state.impulse;
            body.shaking = state.shaking;
        }
        if let Some(h) = state.health {
            let current = match id {
                BodyId::Player(id) => core.players.get(&id).map(|player| player.view.health),
                BodyId::Creature(id) => core
                    .simulation
                    .creature(id)
                    .map(|creature| creature.view.health),
            };
            let Some(current) = current else {
                core.simulation_error = Some("Blast health target is missing".into());
                return;
            };
            core.injure_body(id, (current - h).max(0.), false, "Blasted by explosion");
        }
        if let Some(duration) = state.fire
            && duration > fire(core, id)
        {
            set_fire(core, id, duration);
        }
    }
}
pub fn on_fire(core: &Core, p: IVec3) -> bool {
    terrain_on_fire(&core.world, p)
}
pub fn terrain_on_fire(terrain: &crate::terrain::Terrain, p: IVec3) -> bool {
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
    pub(crate) fn burning_views(&self, center: Vec3) -> Vec<crate::on_fire::View> {
        ids(self)
            .into_iter()
            .filter_map(|id| {
                let s = self.blast.on_fire.get(&encoded(id))?;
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
                if crate::explosions::length(position - center) > 128. {
                    return None;
                }
                Some(crate::on_fire::View {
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
    pub(crate) fn campfire_changed(&mut self, p: IVec3) {
        if !self.simulation.campfire_publishing()
            && let Some(mut state) = self.simulation.campfire_mut()
        {
            state.changed(p, self.world.value(p));
        }
    }
    pub(crate) fn import_blast_runtime(&mut self) -> Result<(), String> {
        *self.simulation.terrain_fire_mut() = crate::simulation::fires::Store {
            state: self.blast.imported_fire.take(),
            legacy: std::mem::take(&mut self.blast.imported_fires),
            audio_random: std::mem::take(&mut self.blast.imported_fire_audio_random),
            ..Default::default()
        };
        self.simulation
            .restore_campfires(self.blast.imported_campfire.take());
        let state = std::mem::replace(
            &mut self.blast.imported_projectiles,
            projectiles::State::new(0),
        );
        let next = std::mem::replace(&mut self.blast.imported_next_projectile, 1);
        let bombs = std::mem::take(&mut self.blast.imported_bomb_registered);
        self.simulation.restore_projectiles(state, next, bombs)?;
        let explosions = std::mem::replace(
            &mut self.blast.imported_explosions,
            explosions::State::new(0),
        );
        self.simulation.restore_explosions(explosions)
    }
    pub(crate) fn saved_blast(&self) -> Saved {
        self.blast
            .save()
            .with_fuses(self.simulation.fuses())
            .with_projectiles(&self.simulation)
            .with_explosions(&self.simulation)
            .with_terrain_fire(&self.simulation)
    }
    pub(crate) fn initialize_blast_bodies(&mut self) {
        for id in ids(self) {
            let Some(name) = template(self, id) else {
                self.simulation_error = Some("Blast creature template is missing".into());
                return;
            };
            let profile = self.catalog.bodies.get(name).copied().unwrap_or_default();
            let position = match body_mut(self, id) {
                Ok(mut body) => {
                    body.profile = profile;
                    Vec3::from_array(body.position)
                }
                Err(error) => {
                    self.simulation_error = Some(error);
                    return;
                }
            };
            self.simulation.body_space_mut().update(id, position);
        }
    }
    pub fn queue_explosion(&mut self, request: explosions::Request) {
        self.initialize_blast_bodies();
        let mut d = Dynamics {
            bodies: dynamic_bodies(self),
            ..Default::default()
        };
        self.simulation.queue_explosion(request, &mut d);
        apply_bodies(self, &d.bodies);
        self.save_requested = true;
    }
    pub(crate) fn emit_blast(&mut self, effect: Effect) {
        let p = effect.position();
        for &id in &self.connected {
            if self.players.get(&id).is_some_and(|a| {
                Vec3::from_array(a.view.position).distance_squared(p) <= 160f32.powi(2)
            }) {
                self.events
                    .push((id, ServerMessage::BlastEffect(effect.clone())));
            }
        }
    }
    /// Actor updates temporarily detach their actor from the map. Include its
    /// owner in normal distance-filtered event delivery without a client bypass.
    pub(crate) fn emit_actor_blast(&mut self, actor: &crate::authority::Actor, effect: Effect) {
        let own = self.connected.contains(&actor.view.id)
            && !self.players.contains_key(&actor.view.id)
            && Vec3::from_array(actor.view.position).distance_squared(effect.position())
                <= 160f32.powi(2);
        self.emit_blast(effect.clone());
        if own {
            self.events
                .push((actor.view.id, ServerMessage::BlastEffect(effect)));
        }
    }
    pub fn ignite_fuse(&mut self, p: IVec3) -> bool {
        match self.simulation.ignite_fuse(
            p.to_array(),
            self.world.value(p),
            &mut self.blast.fuse_random,
        ) {
            Ok(ignited) => ignited,
            Err(error) => {
                self.simulation_error = Some(error);
                false
            }
        }
    }
    pub fn light_match(&mut self, p: IVec3) -> bool {
        if self.ignite_fuse(p) {
            return true;
        }
        let can_ignite = explosions::properties(self.world.value(p)).fire_duration > 0.
            && [IVec3::Z, IVec3::X, IVec3::NEG_Z, IVec3::NEG_X, IVec3::Y]
                .iter()
                .any(|d| matches!(self.world.get(p + *d), 0 | 104 | 61));
        if can_ignite {
            Environment { core: self }.ignite(p, 1.);
        }
        can_ignite
    }
    pub(crate) fn magma_effect(&mut self, p: IVec3) {
        if !(0..256).contains(&p.y) || !self.world.chunks.contains_key(&key(p)) {
            return;
        }
        Environment { core: self }.ignite(p, 1.);
        match self.world.get(p) {
            61 | 62 => {
                self.simulation
                    .spread_state_mut()
                    .destroy(&mut self.world, &self.catalog, p, 0)
            }
            8 => self
                .simulation
                .spread_state_mut()
                .change(&mut self.world, p, 2),
            _ => return,
        }
        self.flush_spread_writes();
        self.emit_blast(Effect::BurntDebris {
            cell: p.to_array(),
            batch: (self.simulation.time().elapsed / 5.).floor() as u64,
        });
    }
    pub(crate) fn blast_modified(&mut self) {
        let modified = std::mem::take(&mut self.blast.modified);
        for p in modified {
            self.update_shapes(IVec3::from_array(p));
            for d in [
                IVec3::NEG_X,
                IVec3::X,
                IVec3::NEG_Y,
                IVec3::Y,
                IVec3::NEG_Z,
                IVec3::Z,
            ] {
                let p = IVec3::from_array(p) + d;
                let block = explosions::properties(self.world.value(p));
                if (block.keg || block.detonator) && on_fire(self, p) {
                    self.ignite_fuse(p);
                }
            }
        }
    }
    pub(crate) fn queue_pending_blasts(&mut self) {
        for r in std::mem::take(&mut self.pending_explosions) {
            self.queue_explosion(explosions::Request {
                cell: r.cell,
                pressure: r.pressure,
                incendiary: r.incendiary,
                silent: false,
            });
        }
    }
    pub(crate) fn update_blasts(&mut self) {
        let dt = self.sim_dt;
        if self.pending_explosions.is_empty()
            && !self.blast.has_work()
            && !self.simulation.has_terrain_fire()
            && !self.simulation.has_fuses()
            && !self.simulation.has_projectiles()
            && !self.simulation.has_explosions()
            && !self
                .blast
                .player_fire
                .values()
                .chain(self.blast.creature_fire.values())
                .any(|v| *v > 0.)
        {
            return;
        }
        self.initialize_blast_bodies();
        let expired =
            match self
                .simulation
                .poll_projectile_bombs(Some(crate::simulation::munitions::Clock {
                    elapsed: self.simulation.time().elapsed,
                    time: self.simulation.time().calendar.game_time,
                    dt,
                })) {
                Ok(expired) => expired,
                Err(error) => {
                    self.simulation_error = Some(error);
                    return;
                }
            };
        for bomb in expired {
            self.try_explode_block(
                Vec3::from_array(bomb.position).floor().as_ivec3(),
                bomb.value,
            );
        }
        self.queue_pending_blasts();
        let expired = match self.simulation.tick_fuses(dt) {
            Ok(expired) => expired,
            Err(error) => {
                self.simulation_error = Some(error);
                return;
            }
        };
        for cell in expired {
            self.try_explode_block(
                IVec3::from_array(cell),
                self.world.value(IVec3::from_array(cell)),
            );
        }
        let mut dynamics = Dynamics {
            bodies: dynamic_bodies(self),
            pickables: dynamic_pickables(self),
            projectiles: dynamic_projectiles(self),
        };
        let listener = self.connected.first().map_or(Vec3::ZERO, |id| {
            Vec3::from_array(self.players[id].view.position)
        });
        let old = self.simulation.projectile_count();
        let result = (|| -> Result<Option<crate::simulation::exploding::Output>, String> {
            self.simulation.explosion_begin(&mut dynamics, listener)?;
            let mut resume = None;
            while let Some(call) = self
                .simulation
                .explosion_step(&mut self.world, resume.take())?
            {
                resume = Some(crate::simulation::exploding::dispatch(
                    call,
                    &mut Environment { core: self },
                )?);
            }
            self.simulation.explosion_finish()
        })();
        let batch = match result {
            Ok(batch) => batch,
            Err(error) => {
                self.simulation_error = Some(error);
                return;
            }
        };
        if let Some(batch) = batch {
            let dynamics = batch.dynamics;
            apply_bodies(self, &dynamics.bodies);
            self.simulation.apply_pickable_dynamics(&dynamics.pickables);
            if let Err(error) = self
                .simulation
                .apply_projectile_dynamics(&dynamics.projectiles)
            {
                self.simulation_error = Some(error);
                return;
            }
            for debris in dynamics.projectiles.into_iter().skip(old) {
                self.add_blast_projectile(debris);
            }
            let post = batch.post;
            if post.noise_range > 0. {
                self.make_noise(
                    None,
                    IVec3::from_array(post.sound_position).as_vec3(),
                    1.,
                    post.noise_range,
                );
            }
            self.emit_blast(Effect::Explosion {
                center: batch.processed[0].cell,
                particles: post.particles,
                sound: post.sound,
                pitch: post.pitch,
                sound_position: post.sound_position,
            });
            self.save_requested = true;
        }
        let elapsed = self.simulation.time().elapsed;
        let result = (|| -> Result<(), String> {
            self.simulation.flight_begin(elapsed, dt)?;
            let mut resume = None;
            while let Some(call) = self
                .simulation
                .flight_step(&mut self.world, resume.take())?
            {
                resume = Some(crate::simulation::flight::dispatch(
                    call,
                    &mut Environment { core: self },
                )?);
            }
            self.simulation.flight_finish()
        })();
        if let Err(error) = result {
            self.simulation_error = Some(error);
        }
    }
    fn add_blast_projectile(&mut self, debris: Debris) {
        if let Err(error) = self.simulation.add_projectile(
            &self.world,
            debris,
            self.simulation.time().elapsed,
            None,
        ) {
            self.simulation_error = Some(error);
        }
    }
    fn try_explode_block(&mut self, p: IVec3, value: u32) -> bool {
        let props = explosions::properties(value);
        let pressure = props.pressure[((value >> 14) & 15) as usize];
        if pressure > 0. {
            self.queue_explosion(explosions::Request {
                cell: p.to_array(),
                pressure,
                incendiary: props.incendiary,
                silent: false,
            });
            true
        } else {
            false
        }
    }
}
struct Environment<'a> {
    core: &'a mut Core,
}
pub fn prepare_course(core: &mut Core) -> Result<(), String> {
    crate::furnace_parity::prepare_course(core)?;
    core.blast = State::new(core.config.seed);
    core.import_blast_runtime()?;
    core.simulation.clear_fuses();
    core.pending_explosions.clear();
    for x in -8..=8 {
        for z in -8..=8 {
            core.edit(IVec3::new(x, 64, z), 1);
        }
    }
    for x in -2..=2 {
        for y in 65..=67 {
            core.edit(IVec3::new(x, y, -1), if x == 0 && y == 66 { 15 } else { 2 });
        }
    }
    let table = IVec3::new(1, 65, 1);
    core.edit(table, 27);
    let mut slots = crate::crafting_table::Table::new(3, core.revision, 42);
    crate::crafting_table::Container::add(&mut slots, 0, 105, 1, &core.catalog, 1.);
    core.simulation
        .set_table(table.to_array(), slots)
        .unwrap_or_else(|error| core.simulation_error = Some(error));
    core.edit(IVec3::new(4, 65, 1), 105);
    core.simulation.clear_creatures();
    core.import_creature(crate::authority::Creature {
        constant_spawn: false,
        udder: None,
        navigation: None,
        model_state: None,
        loot: None,
        life: None,
        view: crate::protocol::CreatureView {
            pose: None,
            id: 900,
            model: "Cow".into(),
            position: [2.5, 65., 0.5],
            yaw: 0.,
            phase: 0.,
            speed: 0.,
            health: 1.,
        },
        body: None,
        home: [2.5, 0.5],
    });
    for a in core.players.values_mut() {
        a.view.inventory = crate::inventory::Inventory::default();
        a.view.inventory.add_slot(0, 249, 3);
        a.view.inventory.add_slot(1, 105, 1);
        a.view.inventory.add_slot(2, 108, 8);
        a.view.inventory.add_slot(3, 64, 1);
    }
    core.save()
}
impl explosions::World for Environment<'_> {
    fn value(&self, p: IVec3) -> u32 {
        self.core.world.value(p)
    }
    fn change(&mut self, p: IVec3, value: u32) {
        if !(0..256).contains(&p.y)
            || !self.core.world.chunks.contains_key(&key(p))
            || self.value(p) == value
        {
            return;
        }
        let old = self.value(p);
        if old & 1023 != value & 1023 {
            self.core.simulation.remove_fuse(p.to_array());
            if old & 1023 == 104 {
                self.core
                    .simulation
                    .terrain_fire_mut()
                    .legacy
                    .retain(|(q, _)| *q != p.to_array());
            }
        }
        self.core
            .simulation
            .spread_state_mut()
            .change(&mut self.core.world, p, value);
        self.core.flush_spread_writes();
    }
    fn drops(&mut self, value: u32, next: u32, tool: u32) -> Vec<Slot> {
        self.core.simulation.spread_state_mut().drop_values(
            &self.core.world,
            &self.core.catalog,
            value,
            next,
            tool,
        )
    }
    fn on_explosion(&mut self, p: IVec3, pressure: f32) {
        let value = self.value(p);
        if value & 1023 == 8
            && pressure > explosions::properties(8).resilience * self.core.blast.grass_random.unit()
        {
            self.change(p, 2);
        }
        let props = explosions::properties(value);
        if props.behaviors.contains("ExplosivesBlockBehavior")
            && props.pressure[((value >> 14) & 15) as usize] > 0.
            && (pressure / props.resilience).clamp(0., 1.) > 0.01
            && self.core.blast.fuse_random.unit() < 0.5
        {
            self.core.ignite_fuse(p);
        }
    }
    fn ignite(&mut self, p: IVec3, expand: f32) {
        self.core.ignite_terrain(p, expand);
    }
    fn refresh_dynamics(&mut self, d: &mut Dynamics) {
        d.pickables = dynamic_pickables(self.core);
    }
}
pub(crate) fn campfire_sound(p: IVec3, increase: bool) -> Effect {
    Effect::Sound {
        directory: if increase {
            "Audio/BlockPlaced"
        } else {
            "Audio/Sizzles"
        }
        .into(),
        pitch: 0.,
        position: p.as_vec3().to_array(),
        minimum: 3.,
    }
}
impl projectiles::World for Environment<'_> {
    fn ready(&self, p: IVec3) -> bool {
        self.core.world.chunks.contains_key(&key(p))
    }
    #[cfg(test)]
    fn ray(&self, start: Vec3, end: Vec3, collidable: bool) -> Option<RayHit> {
        crate::raycast::segment_matching(&self.core.world, start, end, |v| {
            !collidable || self.core.world.collidable[(v & 1023) as usize]
        })
    }
    fn body_ray(&self, start: Vec3, end: Vec3) -> Option<BodyHit> {
        let distance = explosions::length(end - start);
        let dir = if distance > 0. {
            (end - start) * (1. / distance)
        } else {
            Vec3::X
        };
        let mut best = None;
        for id in ids(self.core) {
            if let Some(b) = self.core.body(id) {
                let (min, max) = b.bounds();
                if let Some(d) = crate::raycast::box_distance(
                    start,
                    dir,
                    min - Vec3::splat(0.2),
                    max + Vec3::splat(0.2),
                ) && d <= distance
                    && best.as_ref().is_none_or(|h: &BodyHit| d < h.distance)
                {
                    best = Some(BodyHit {
                        id: encoded(id),
                        distance: d,
                        point: start + dir * d,
                    });
                }
            }
        }
        best
    }
    fn on_hit_as(
        &mut self,
        terrain: Option<&RayHit>,
        _body: Option<&BodyHit>,
        p: &mut Projectile,
    ) -> bool {
        let mut stop = false;
        for behavior in explosions::properties(p.value)
            .behaviors
            .split(',')
            .map(str::trim)
        {
            match behavior {
                "ArrowBlockBehavior" => {
                    if explosions::length(Vec3::from_array(p.velocity)) > 10. {
                        let chance = match (p.value >> 14) & 15 {
                            0 => 0.2,
                            3 | 6 => 0.,
                            4 => 0.5,
                            5 => 0.05,
                            _ => 0.1,
                        };
                        stop |= self.core.blast.arrow_random.unit() < chance;
                    }
                }
                "ImpactExplosivesBlockBehavior" => {
                    stop |= self.core.try_explode_block(
                        Vec3::from_array(p.position).floor().as_ivec3(),
                        p.value,
                    );
                }
                "BulletBlockBehavior" => {
                    let mut disintegrate = true;
                    if let Some(hit) = terrain {
                        let value = self.value(hit.cell);
                        let speed = explosions::length(Vec3::from_array(p.velocity));
                        if speed > 30. {
                            self.core.try_explode_block(hit.cell, value);
                        }
                        if crate::pickables::properties(value).density >= 1.5 && speed > 30. {
                            let buckshot = ((p.value >> 14) & 15) == 2;
                            if self.core.blast.bullet_random.unit()
                                < if buckshot { 0.25 } else { 1. }
                            {
                                let pitch = -0.2 + 0.4 * self.core.blast.bullet_random.unit();
                                self.core.emit_blast(Effect::Sound {
                                    directory: "Audio/Ricochets".into(),
                                    pitch,
                                    position: hit.cell.as_vec3().to_array(),
                                    minimum: if buckshot { 4. } else { 8. },
                                });
                                disintegrate = false;
                            }
                        }
                    }
                    stop |= disintegrate;
                }
                "EggBlockBehavior" => {
                    self.core
                        .egg_projectile_hit(p.value, Vec3::from_array(p.position), p.owner);
                    stop = true;
                }
                "FireworksBlockBehavior" => {
                    self.core.blast.unsupported.insert(behavior.into());
                    stop = true;
                }
                _ => {}
            }
        }
        stop
    }
    fn on_hit_by(&mut self, hit: &RayHit, p: &mut Projectile) {
        if self.value(hit.cell) & 1023 == 142 {
            self.core.electric_projectile_hit(hit.cell);
        }
        // Chest registers through SubsystemBlockBehavior.HandledBlocks, not Block.Behaviors.
        let collected = if self.value(hit.cell) & 1023 == 45 && !p.removed {
            match self
                .core
                .add_chest(hit.cell)
                .map(|mut chest| chest.acquire(p.value, 1))
            {
                Ok(left) => left == 0,
                Err(error) => {
                    self.core.simulation_error = Some(error);
                    false
                }
            }
        } else {
            false
        };
        if collected {
            p.removed = true;
            self.core.save_requested = true;
            self.core.emit_blast(Effect::Sound {
                directory: "Audio/PickableCollected".into(),
                pitch: 0.,
                position: p.position,
                minimum: 3.,
            });
        }
        let props = explosions::properties(self.value(hit.cell));
        for name in props.behaviors.split(',').map(str::trim) {
            if name == "CampfireBlockBehavior" && !p.removed {
                p.removed = self.core.campfire_fuel(hit.cell, p.value, 1);
            }
            if name == "DispenserBlockBehavior"
                || (name == "ElectricBlockBehavior"
                    && !crate::electricity::supported(self.value(hit.cell)))
            {
                self.core.blast.unsupported.insert(name.into());
            }
        }
    }
    fn attack(
        &mut self,
        id: u64,
        point: Vec3,
        direction: Vec3,
        mut power: f32,
        owner: Option<u64>,
    ) {
        if let Some(owner) = owner {
            let owner = decoded(owner);
            if self.core.body(owner).is_some() {
                self.core
                    .ranged_attack(decoded(id), owner, point, direction, power);
                return;
            }
        }
        let id = decoded(id);
        let Some(template) = template(self.core, id) else {
            self.core.simulation_error = Some("Attacked creature template is missing".into());
            return;
        };
        let attack = self.core.simulation.on_fire_profiles().attack(template);
        if power > 0. {
            if let BodyId::Player(player) = id {
                power = self.core.armor_power(player, power);
                power /= self.core.players[&player]
                    .level_factors(self.core.mode() as u8)
                    .resilience;
            }
            self.core.blast.attack_random.range(0, 5);
            let damage = power / attack;
            self.core.injure_body(id, damage, false, "Attacked");
            if damage > 0. {
                self.core.blast.attack_random.unit();
            }
            if power > 0. {
                let random = explosions::random_direction(&mut self.core.blast.attack_random) * 0.1;
                let impulse = explosions::normalized(direction + random + Vec3::Y * 0.2) * 2.;
                let mut b = match body_mut(self.core, id) {
                    Ok(body) => body,
                    Err(error) => {
                        self.core.simulation_error = Some(error);
                        return;
                    }
                };
                b.total_impulse = (Vec3::from_array(b.total_impulse) + impulse).to_array();
                b.stun_time = b.stun_time.max(0.2);
            }
        }
    }
    fn can_burn_body(&self, id: u64) -> bool {
        self.core.body_fire_supported(decoded(id))
    }
    fn burn_body(&mut self, id: u64, duration: f32, owner: Option<u64>) {
        self.core.ignite_body(decoded(id), owner, duration);
    }
    fn destroy(&mut self, p: IVec3) {
        self.change(p, 0);
    }
    #[cfg(test)]
    fn water_surface(&self, p: IVec3) -> Option<f32> {
        crate::fluids::surface(&self.core.world, p).map(|v| v.0)
    }
    #[cfg(test)]
    fn on_fire(&self, p: IVec3) -> bool {
        on_fire(self.core, p)
    }
    fn pickable(&mut self, value: u32, position: [f32; 3], stuck: Option<[f32; 16]>) {
        self.core.simulation.add_pickable(
            value,
            1,
            position,
            Some([0.; 3]),
            stuck,
            self.core.simulation.time().elapsed,
        );
    }
    fn effect(&mut self, effect: projectiles::Effect) {
        match effect {
            projectiles::Effect::Explosion(r) => self.core.queue_explosion(r),
            projectiles::Effect::Splash { magma, position } => {
                self.core.emit_blast(Effect::Splash {
                    magma,
                    position: position.to_array(),
                })
            }
            projectiles::Effect::Sound {
                kind,
                pitch,
                position,
            } => self.core.emit_blast(Effect::Sound {
                directory: if kind == "splash" {
                    "Audio/Splashes"
                } else {
                    "Audio/Sizzles"
                }
                .into(),
                pitch,
                position: position.to_array(),
                minimum: if kind == "splash" { 6. } else { 3. },
            }),
            projectiles::Effect::Debris { value, position } => {
                self.core.emit_debris(value, position, 1., position, 160.);
            }
            projectiles::Effect::Noise { position } => {
                self.core.make_noise(None, position, 0.25, 6.)
            }
            projectiles::Effect::Removed { id } => {
                // ProjectileStep owns the registration receipt at this source boundary.
                let _ = id;
            }
            projectiles::Effect::Impact { .. } | projectiles::Effect::Trail { .. } => {}
        }
    }
}
