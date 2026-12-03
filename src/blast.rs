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
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::OnceLock,
};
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
#[derive(Clone, Serialize, Deserialize)]
pub struct Fuse {
    pub cell: [i32; 3],
    pub remaining: f32,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct State {
    #[serde(skip)]
    bomb_registered: BTreeSet<u64>,
    #[serde(default)]
    pub material_audio: Option<crate::material_audio::State>,
    #[serde(default = "first_debris")]
    pub next_debris: u64,
    pub explosions: explosions::State,
    pub projectiles: projectiles::State,
    pub next_projectile: u64,
    pub fuses: Vec<Fuse>,
    pub player_fire: BTreeMap<u64, f32>,
    pub creature_fire: BTreeMap<u64, f32>,
    #[serde(default)]
    pub on_fire: BTreeMap<u64, crate::on_fire::State>,
    pub fires: Vec<([i32; 3], f32)>,
    #[serde(default)]
    pub fire: Option<crate::fire::State>,
    #[serde(skip)]
    pub fire_chunks: BTreeSet<[i32; 2]>,
    #[serde(default)]
    pub campfire: Option<crate::campfire::State>,
    #[serde(skip)]
    pub campfire_chunks: BTreeSet<[i32; 2]>,
    #[serde(default)]
    pub fire_audio_random: BTreeMap<u64, Random>,
    #[serde(skip)]
    pub fire_audio_counts: BTreeMap<u64, (u64, usize)>,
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
            bomb_registered: BTreeSet::new(),
            material_audio: None,
            next_debris: 1,
            explosions: explosions::State::new(seed ^ 0x455850),
            projectiles: projectiles::State::new(seed ^ 0x50524a),
            next_projectile: 1,
            fuses: Vec::new(),
            player_fire: BTreeMap::new(),
            creature_fire: BTreeMap::new(),
            on_fire: BTreeMap::new(),
            fires: Vec::new(),
            fire: Some(crate::fire::State::new(seed ^ 0x464952)),
            fire_chunks: BTreeSet::new(),
            campfire: Some(crate::campfire::State::new(seed ^ 0x43414d)),
            campfire_chunks: BTreeSet::new(),
            fire_audio_random: BTreeMap::new(),
            fire_audio_counts: BTreeMap::new(),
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
        let entities = state.projectiles.save_entities();
        state.projectiles.items.clear();
        let retired = if state.egg_random.is_some() || state.throw_random.is_some() {
            self.projectiles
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
        let random = state.projectiles.random.clone();
        let mut ids = BTreeSet::new();
        if state.material_audio.as_ref().is_some_and(|s| s.next == 0)
            || state.next_debris == 0
            || state.on_fire.values().any(|f| !f.valid())
            || state.campfire.as_ref().is_some_and(|f| !f.valid())
            || state.fire.as_ref().is_some_and(|f| !f.valid())
            || saved.entities.iter().any(|p| {
                p.id == 0
                    || p.id >= state.next_projectile
                    || !ids.insert(p.id)
                    || p.value & 1023 == 0
                    || !Vec3::from_array(p.position).is_finite()
                    || !Vec3::from_array(p.velocity).is_finite()
                    || !p.creation_time.is_finite()
            })
            || state
                .fuses
                .iter()
                .any(|f| !f.remaining.is_finite() || !(0..256).contains(&f.cell[1]))
            || state.explosions.queued.iter().any(|r| {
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
        state.projectiles = projectiles::State::load_entities(0, entities);
        state.projectiles.random = random;
        state.scan_bombs();
        Ok(state)
    }
    fn scan_bombs(&mut self) {
        for p in &mut self.projectiles.items {
            if crate::bomb::supported(p.value) && self.bomb_registered.insert(p.id) {
                crate::bomb::register(p);
            }
        }
    }
    pub fn has_work(&self) -> bool {
        self.on_fire
            .values()
            .any(|s| s.duration > 0. || s.touches || s.particles)
            || !self.explosions.queued.is_empty()
            || !self.projectiles.items.is_empty()
            || !self.fuses.is_empty()
            || !self.fires.is_empty()
            || self.fire.as_ref().is_some_and(super::fire::State::has_work)
    }
}
struct Health {
    attack: f32,
    has_fire: bool,
}
fn health(name: &str) -> &'static Health {
    static DATA: OnceLock<BTreeMap<String, Health>> = OnceLock::new();
    let all = DATA.get_or_init(|| {
        let xml = std::fs::read_to_string("assets/imported/Database.xml")
            .expect("original entity database");
        let doc = roxmltree::Document::parse(&xml).expect("original entity XML");
        let by: HashMap<_, _> = doc
            .descendants()
            .filter_map(|n| n.attribute("Guid").map(|id| (id, n)))
            .collect();
        doc.descendants()
            .filter(|n| n.has_tag_name("EntityTemplate"))
            .filter_map(|e| {
                let h = crate::body_profile::component(e, "Health", &by, 0).ok()?;
                let fire = crate::body_profile::component(e, "OnFire", &by, 0).ok()?;
                Some((
                    e.attribute("Name")?.into(),
                    Health {
                        attack: h
                            .get("AttackResilience")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(1.),
                        has_fire: fire
                            .get("Class")
                            .is_some_and(|v| v == "Game.ComponentOnFire"),
                    },
                ))
            })
            .collect()
    });
    all.get(name)
        .unwrap_or_else(|| all.get("Player").expect("original player health"))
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
        .chain(core.creatures.iter().map(|c| BodyId::Creature(c.view.id)))
        .collect()
}
fn body_mut(core: &mut Core, id: BodyId) -> &mut Body {
    match id {
        BodyId::Player(id) => {
            let a = core.players.get_mut(&id).unwrap();
            a.body
                .get_or_insert_with(|| Body::from_eye(Vec3::from_array(a.view.position)))
        }
        BodyId::Creature(id) => {
            let a = core.creatures.iter_mut().find(|c| c.view.id == id).unwrap();
            a.body.get_or_insert_with(|| Body {
                position: a.view.position,
                ..Default::default()
            })
        }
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
    core.body_fire_state(id).set(None, duration);
}
fn template(core: &Core, id: BodyId) -> &str {
    match id {
        BodyId::Player(_) => "Player",
        BodyId::Creature(id) => {
            &core
                .creatures
                .iter()
                .find(|c| c.view.id == id)
                .unwrap()
                .view
                .model
        }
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
                    BodyId::Player(id) => core.players[&id].view.health,
                    BodyId::Creature(id) => {
                        core.creatures
                            .iter()
                            .find(|c| c.view.id == id)
                            .unwrap()
                            .view
                            .health
                    }
                }),
                invulnerable: matches!(id, BodyId::Player(_)) && !core.config.survival,
                hitpoints: None,
                fire: health(template(core, id)).has_fire.then(|| fire(core, id)),
            })
        })
        .collect()
}
fn dynamic_pickables(core: &Core) -> Vec<BlastPickable> {
    core.pickables
        .items
        .iter()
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
    core.blast
        .projectiles
        .items
        .iter()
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
        let b = body_mut(core, id);
        b.total_impulse = state.impulse;
        b.shaking = state.shaking;
        if let Some(h) = state.health {
            let current = match id {
                BodyId::Player(id) => core.players[&id].view.health,
                BodyId::Creature(id) => {
                    core.creatures
                        .iter()
                        .find(|c| c.view.id == id)
                        .unwrap()
                        .view
                        .health
                }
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
    for (face, d) in [IVec3::Z, IVec3::X, IVec3::NEG_Z, IVec3::NEG_X]
        .into_iter()
        .enumerate()
    {
        let v = core.world.value(p + d);
        if v & 1023 == 104 && (v >> 14) & (1 << ((face + 2) % 4)) != 0 {
            return true;
        }
    }
    let above = core.world.value(p + IVec3::Y);
    above & 1023 == 104 && above >> 14 == 0
}
impl Core {
    pub(crate) fn lightning_can_burn(&self, id: BodyId) -> bool {
        health(template(self, id)).has_fire
    }
    pub(crate) fn lightning_burn(&mut self, id: BodyId, duration: f32) {
        self.body_fire_state(id).set(None, duration);
    }
    fn body_fire_state(&mut self, id: BodyId) -> &mut crate::on_fire::State {
        let old = match id {
            BodyId::Player(id) => self.blast.player_fire.remove(&id),
            BodyId::Creature(id) => self.blast.creature_fire.remove(&id),
        }
        .unwrap_or(0.);
        let id = encoded(id);
        let seed = self.config.seed ^ 0x4f4e46 ^ (id as u32) ^ ((id >> 32) as u32);
        self.blast
            .on_fire
            .entry(id)
            .or_insert_with(|| crate::on_fire::State::load_duration(seed, old))
    }
    pub(crate) fn match_body(&mut self, id: BodyId, attacker: u64) -> Option<f32> {
        if !health(template(self, id)).has_fire {
            return None;
        }
        self.body_fire_state(id);
        let mut state = self.blast.on_fire.remove(&encoded(id)).unwrap();
        let pitch = crate::on_fire::use_match(
            &mut self.blast.match_random,
            &mut state,
            Some(attacker << 1),
            false,
        );
        self.blast.on_fire.insert(encoded(id), state);
        self.save_requested = true;
        Some(pitch)
    }
    pub(crate) fn update_on_fire(&mut self) {
        let dt = self.sim_dt;
        use crate::on_fire::Body;
        self.initialize_blast_bodies();
        for id in ids(self) {
            if !health(template(self, id)).has_fire {
                continue;
            }
            self.body_fire_state(id);
            let body = self.body(id).unwrap();
            let (min, max) = body.bounds();
            let data = Body {
                min,
                max,
                feet: Vec3::from_array(body.position),
                immersion: body.immersion_factor,
                water: body.immersion_fluid.is_some_and(crate::fluids::is_water),
                magma: body.immersion_fluid == Some(92),
                added: true,
            };
            let mut state = self.blast.on_fire.remove(&encoded(id)).unwrap();
            let time = self.elapsed;
            let clock = self.tick as f64 / crate::protocol::HZ;
            state.update_clocks(
                &mut Environment { core: self },
                data,
                time,
                clock,
                dt,
                crate::protocol::DT,
            );
            self.blast.on_fire.insert(encoded(id), state);
        }
    }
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
    fn take_fire(&mut self) -> crate::fire::State {
        self.blast
            .fire
            .take()
            .unwrap_or_else(|| crate::fire::State::new(self.config.seed ^ 0x464952))
    }
    pub(crate) fn fire_changed(&mut self, p: IVec3) {
        // None also means a fire operation currently owns the state and runs its own callback.
        if let Some(mut fire) = self.blast.fire.take() {
            fire.changed(&Environment { core: self }, p);
            self.blast.fire = Some(fire);
        }
    }
    pub(crate) fn sync_fire_chunks(&mut self) {
        let loaded: BTreeSet<_> = self
            .world
            .chunks
            .keys()
            .map(bevy::math::IVec2::to_array)
            .collect();
        let mut fire = self.take_fire();
        for k in self.blast.fire_chunks.difference(&loaded) {
            fire.discard(*k);
        }
        let added: Vec<_> = loaded
            .difference(&self.blast.fire_chunks)
            .copied()
            .collect();
        for k in added {
            let origin = IVec3::new(16 * k[0], 0, 16 * k[1]);
            let points = self.world.chunks[&bevy::math::IVec2::from_array(k)].positions_of(104);
            for p in points {
                fire.add(&Environment { core: self }, origin + p, 1.);
            }
        }
        self.blast.fire_chunks = loaded;
        self.blast.fire = Some(fire);
    }
    pub(crate) fn update_fire(&mut self) {
        let dt = self.sim_dt;
        // Migrate first: generated-chunk registration must not overwrite legacy expandability.
        if !self.blast.fires.is_empty() {
            let mut fire = self.take_fire();
            for (p, expand) in std::mem::take(&mut self.blast.fires) {
                let p = IVec3::from_array(p);
                if self.world.get(p) == 104 {
                    fire.add(&Environment { core: self }, p, expand);
                }
            }
            self.blast.fire = Some(fire);
        }
        self.sync_fire_chunks();
        let mut fire = self.take_fire();
        let time = self.elapsed;
        fire.update(&mut Environment { core: self }, time, dt);
        self.blast.fire = Some(fire);
    }
    pub(crate) fn fire_modified(&mut self) {
        let mut fire = self.take_fire();
        fire.process_modified(&mut Environment { core: self });
        self.blast.fire = Some(fire);
    }
    pub(crate) fn take_campfire(&mut self) -> crate::campfire::State {
        self.blast
            .campfire
            .take()
            .unwrap_or_else(|| crate::campfire::State::new(self.config.seed ^ 0x43414d))
    }
    pub(crate) fn campfire_changed(&mut self, p: IVec3) {
        if let Some(mut state) = self.blast.campfire.take() {
            state.changed(p, self.world.value(p));
            self.blast.campfire = Some(state);
        }
    }
    pub(crate) fn update_campfires(&mut self) {
        let dt = self.sim_dt;
        let loaded: BTreeSet<_> = self
            .world
            .chunks
            .keys()
            .map(bevy::math::IVec2::to_array)
            .collect();
        let mut state = self.take_campfire();
        for k in loaded.difference(&self.blast.campfire_chunks) {
            let origin = IVec3::new(16 * k[0], 0, 16 * k[1]);
            for p in self.world.chunks[&bevy::math::IVec2::from_array(*k)].positions_of(209) {
                state.generated(origin + p, self.world.value(origin + p));
            }
        }
        self.blast.campfire_chunks = loaded;
        let time = self.elapsed;
        let clock = self.tick as f64 / crate::protocol::HZ;
        state.update(
            &mut Environment { core: self },
            time,
            dt,
            clock,
            crate::protocol::DT,
        );
        state.process_modified(&mut Environment { core: self });
        self.blast.campfire = Some(state);
    }
    pub(crate) fn campfires_modified(&mut self) {
        let mut state = self.take_campfire();
        state.process_modified(&mut Environment { core: self });
        self.blast.campfire = Some(state);
    }
    pub(crate) fn discard_campfires(&mut self, retained: &BTreeSet<[i32; 2]>) {
        let chunks: Vec<_> = self
            .blast
            .campfire_chunks
            .difference(retained)
            .copied()
            .collect();
        let mut state = self.take_campfire();
        for chunk in chunks {
            state.discard(&mut Environment { core: self }, chunk);
        }
        self.blast.campfire_chunks.retain(|k| retained.contains(k));
        self.blast.campfire = Some(state);
    }
    pub(crate) fn campfire_fuel(&mut self, p: IVec3, value: u32, count: i32) -> bool {
        let mut state = self.take_campfire();
        let result = state.fuel(&mut Environment { core: self }, p, value, count);
        self.blast.campfire = Some(state);
        self.save_requested |= result;
        result
    }
    pub(crate) fn initialize_blast_bodies(&mut self) {
        for id in ids(self) {
            let name = template(self, id).to_owned();
            let profile = self.catalog.bodies.get(&name).copied().unwrap_or_default();
            let b = body_mut(self, id);
            b.profile = profile;
            let position = Vec3::from_array(b.position);
            self.body_space.update(id, position);
        }
    }
    pub fn queue_explosion(&mut self, request: explosions::Request) {
        self.initialize_blast_bodies();
        let mut d = Dynamics {
            bodies: dynamic_bodies(self),
            ..Default::default()
        };
        self.blast.explosions.add(request, &mut d);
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
        let v = explosions::properties(self.world.value(p));
        let time = if v.keg {
            6. + self.blast.fuse_random.unit()
        } else if v.detonator {
            0.8 + 0.4 * self.blast.fuse_random.unit()
        } else {
            return false;
        };
        if !self.blast.fuses.iter().any(|f| f.cell == p.to_array()) {
            self.blast.fuses.push(Fuse {
                cell: p.to_array(),
                remaining: time,
            });
        }
        true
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
            61 | 62 => self.spread.destroy(&mut self.world, &self.catalog, p, 0),
            8 => self.spread.change(&mut self.world, p, 2),
            _ => return,
        }
        self.flush_spread_writes();
        self.emit_blast(Effect::BurntDebris {
            cell: p.to_array(),
            batch: (self.elapsed / 5.).floor() as u64,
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
        self.blast.scan_bombs();
        if crate::spread::periodic(self.calendar.game_time, dt, 0.1) {
            let expired: Vec<_> = self
                .blast
                .projectiles
                .items
                .iter_mut()
                .filter_map(|p| {
                    if crate::bomb::expired(p, self.elapsed) {
                        p.removed = true;
                        Some((p.position, p.value))
                    } else {
                        None
                    }
                })
                .collect();
            for (position, value) in expired {
                self.try_explode_block(Vec3::from_array(position).floor().as_ivec3(), value);
            }
        }
        self.queue_pending_blasts();
        let mut expired = Vec::new();
        for f in &mut self.blast.fuses {
            f.remaining -= dt;
            if f.remaining <= 0. {
                expired.push(f.cell);
            }
        }
        for cell in expired {
            self.try_explode_block(
                IVec3::from_array(cell),
                self.world.value(IVec3::from_array(cell)),
            );
        }
        let mut state = std::mem::replace(&mut self.blast.explosions, explosions::State::new(0));
        let mut dynamics = Dynamics {
            bodies: dynamic_bodies(self),
            pickables: dynamic_pickables(self),
            projectiles: dynamic_projectiles(self),
        };
        let listener = self.connected.first().map_or(Vec3::ZERO, |id| {
            Vec3::from_array(self.players[id].view.position)
        });
        let old = self.blast.projectiles.items.len();
        let batch = state.update(&mut Environment { core: self }, &mut dynamics, listener);
        state.queued.append(&mut self.blast.explosions.queued);
        self.blast.explosions = state;
        if let Some(batch) = batch {
            apply_bodies(self, &dynamics.bodies);
            for (p, after) in self.pickables.items.iter_mut().zip(&dynamics.pickables) {
                p.velocity = after.velocity;
                p.removed = after.to_remove;
            }
            for (p, after) in self
                .blast
                .projectiles
                .items
                .iter_mut()
                .zip(&dynamics.projectiles)
            {
                p.velocity = after.velocity;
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
        let mut projectiles =
            std::mem::replace(&mut self.blast.projectiles, projectiles::State::new(0));
        let elapsed = self.elapsed;
        projectiles.update(&mut Environment { core: self }, elapsed, dt);
        self.blast.projectiles = projectiles;
    }
    pub(crate) fn fire_weapon_projectile(
        &mut self,
        shot: crate::weapon_aim::Shot,
        bounds: (Vec3, Vec3),
        owner: u64,
    ) -> bool {
        let Some(position) = crate::weapon_aim::launch_position(
            shot.position,
            shot.velocity,
            projectiles::tip(shot.value),
            Some(bounds),
            |a, b| crate::raycast::segment(&self.world, a, b).is_some(),
        ) else {
            return false;
        };
        let fire = shot.value & 1023 == 192 && (shot.value >> 14) & 15 == 4;
        let debris = Debris {
            value: shot.value,
            position: position.to_array(),
            velocity: shot.velocity.to_array(),
            angular: shot.angular.to_array(),
            stop: u8::from(shot.disappear || fire),
            incendiary: fire,
            trail: fire.then_some(explosions::Trail {
                size: 0.5,
                duration: f32::MAX,
            }),
        };
        let id = self.blast.next_projectile;
        self.blast.next_projectile += 1;
        let mut state = std::mem::replace(&mut self.blast.projectiles, projectiles::State::new(0));
        let elapsed = self.elapsed;
        state.add(
            &Environment { core: self },
            id,
            debris,
            elapsed,
            Some(owner << 1),
        );
        self.blast.projectiles = state;
        self.blast.scan_bombs();
        true
    }
    fn add_blast_projectile(&mut self, debris: Debris) {
        let id = self.blast.next_projectile;
        self.blast.next_projectile += 1;
        let mut state = std::mem::replace(&mut self.blast.projectiles, projectiles::State::new(0));
        let elapsed = self.elapsed;
        state.add(&Environment { core: self }, id, debris, elapsed, None);
        self.blast.projectiles = state;
        self.blast.scan_bombs();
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
    core.tables.insert(table.to_array(), slots);
    core.edit(IVec3::new(4, 65, 1), 105);
    core.creatures.clear();
    core.creatures.push(crate::authority::Creature {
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
            self.core.blast.fuses.retain(|f| f.cell != p.to_array());
            if old & 1023 == 104 {
                self.core.blast.fires.retain(|(q, _)| *q != p.to_array());
            }
        }
        self.core.spread.change(&mut self.core.world, p, value);
        self.core.flush_spread_writes();
    }
    fn drops(&mut self, value: u32, next: u32, tool: u32) -> Vec<Slot> {
        self.core
            .spread
            .drop_values(&self.core.world, &self.core.catalog, value, next, tool)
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
        let mut fire = self.core.take_fire();
        fire.ignite(self, p, expand);
        self.core.blast.fire = Some(fire);
    }
    fn refresh_dynamics(&mut self, d: &mut Dynamics) {
        d.pickables = dynamic_pickables(self.core);
    }
}
impl crate::fire::World for Environment<'_> {
    fn value(&self, p: IVec3) -> u32 {
        self.core.world.value(p)
    }
    fn change(&mut self, p: IVec3, value: u32) -> bool {
        let before = self.core.world.value(p);
        <Self as explosions::World>::change(self, p, value);
        self.core.world.value(p) != before
    }
    fn listener_distance_squared(&self, p: IVec3) -> f32 {
        self.core
            .connected
            .iter()
            .filter_map(|id| self.core.players.get(id))
            .map(|a| {
                let d = Vec3::from_array(a.view.position) - p.as_vec3();
                d.x * d.x + d.y * d.y + d.z * d.z
            })
            .fold(f32::MAX, f32::min)
    }
    fn view_distance(&self, p: IVec3) -> f32 {
        crate::fire::World::listener_distance_squared(self, p).sqrt()
    }
    fn burnt(&mut self, p: IVec3, _debris: bool, pitch: Option<f32>) {
        // Each client applies the original view-local 15-system/24m cap. A shared
        // nearest-player cap would incorrectly starve another player's burn-away batch.
        self.core.emit_blast(Effect::BurntDebris {
            cell: p.to_array(),
            batch: (self.core.elapsed / 5.).floor() as u64,
        });
        let batch = (self.core.elapsed / 5.).floor() as u64;
        for id in self.core.connected.iter().copied() {
            if self.core.players.get(&id).is_none_or(|a| {
                crate::explosions::length(Vec3::from_array(a.view.position) - p.as_vec3()) >= 16.
            }) {
                continue;
            }
            let entry = self
                .core
                .blast
                .fire_audio_counts
                .entry(id)
                .or_insert((batch, 0));
            if entry.0 != batch {
                *entry = (batch, 0);
            }
            if entry.1 >= 4 {
                continue;
            }
            entry.1 += 1;
            let pitch = pitch.unwrap_or_else(|| {
                -0.25
                    + 0.5
                        * self
                            .core
                            .blast
                            .fire_audio_random
                            .entry(id)
                            .or_insert_with(|| {
                                Random::new(self.core.config.seed ^ 0x53495a ^ id as u32)
                            })
                            .unit()
            });
            self.core.events.push((
                id,
                ServerMessage::BlastEffect(Effect::Sound {
                    directory: "Audio/Sizzles".into(),
                    pitch,
                    position: p.as_vec3().to_array(),
                    minimum: 3.,
                }),
            ));
        }
    }
}
impl crate::campfire::World for Environment<'_> {
    fn value(&self, p: IVec3) -> u32 {
        self.core.world.value(p)
    }
    fn change(&mut self, p: IVec3, value: u32) {
        <Self as explosions::World>::change(self, p, value);
    }
    fn destroy(&mut self, p: IVec3) {
        self.core
            .spread
            .destroy(&mut self.core.world, &self.core.catalog, p, 0);
        self.core.flush_spread_writes();
    }
    fn explode(&mut self, p: IVec3, value: u32) -> bool {
        if self
            .core
            .connected
            .iter()
            .any(|id| !self.core.players.contains_key(id))
        {
            // Interact temporarily owns the actor. Queue shakes after it is reinserted,
            // before the following tick's physics and explosion processing.
            let b = explosions::properties(value);
            let pressure = b.pressure[((value >> 14) & 15) as usize];
            if pressure > 0. {
                self.core
                    .pending_explosions
                    .push(crate::furnace::ExplosionRequest {
                        cell: p.to_array(),
                        pressure,
                        incendiary: b.incendiary,
                    });
                true
            } else {
                false
            }
        } else {
            self.core.try_explode_block(p, value)
        }
    }
    fn precipitation(&self, p: IVec3) -> (f32, i32) {
        let shaft = crate::weather::column(&self.core.world, p.x, p.z);
        (shaft.intensity, shaft.y_limit)
    }
    fn listener_squared(&self, p: IVec3) -> f32 {
        crate::fire::World::listener_distance_squared(self, p)
    }
    fn sound(&mut self, p: IVec3, increase: bool) {
        self.core.emit_blast(campfire_sound(p, increase));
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
impl crate::on_fire::World for Environment<'_> {
    fn value(&self, p: IVec3) -> u32 {
        self.core.world.value(p)
    }
    fn listener(&self, p: Vec3) -> f32 {
        self.core
            .connected
            .iter()
            .filter_map(|id| self.core.players.get(id))
            .map(|a| crate::explosions::length(Vec3::from_array(a.view.position) - p))
            .fold(f32::MAX.sqrt(), f32::min)
    }
    fn sizzle(&mut self, p: Vec3) {
        self.core.emit_blast(Effect::Sound {
            directory: "Audio/SizzleLong".into(),
            pitch: 0.,
            position: p.to_array(),
            minimum: 4.,
        });
    }
}
impl projectiles::World for Environment<'_> {
    fn ready(&self, p: IVec3) -> bool {
        self.core.world.chunks.contains_key(&key(p))
    }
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
        if self.value(hit.cell) & 1023 == 45
            && !p.removed
            && self.core.add_chest(hit.cell).acquire(p.value, 1) == 0
        {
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
        let profile = health(template(self.core, id));
        if power > 0. {
            if let BodyId::Player(player) = id {
                power = self.core.armor_power(player, power);
                power /= self.core.players[&player]
                    .level_factors(self.core.mode() as u8)
                    .resilience;
            }
            self.core.blast.attack_random.range(0, 5);
            let damage = power / profile.attack;
            self.core.injure_body(id, damage, false, "Attacked");
            if damage > 0. {
                self.core.blast.attack_random.unit();
            }
            if power > 0. {
                let random = explosions::random_direction(&mut self.core.blast.attack_random) * 0.1;
                let impulse = explosions::normalized(direction + random + Vec3::Y * 0.2) * 2.;
                let b = body_mut(self.core, id);
                b.total_impulse = (Vec3::from_array(b.total_impulse) + impulse).to_array();
                b.stun_time = b.stun_time.max(0.2);
            }
        }
    }
    fn can_burn_body(&self, id: u64) -> bool {
        health(template(self.core, decoded(id))).has_fire
    }
    fn burn_body(&mut self, id: u64, duration: f32, owner: Option<u64>) {
        self.core.body_fire_state(decoded(id)).set(owner, duration);
    }
    fn destroy(&mut self, p: IVec3) {
        self.change(p, 0);
    }
    fn water_surface(&self, p: IVec3) -> Option<f32> {
        crate::fluids::surface(&self.core.world, p).map(|v| v.0)
    }
    fn on_fire(&self, p: IVec3) -> bool {
        on_fire(self.core, p)
    }
    fn pickable(&mut self, value: u32, position: [f32; 3], stuck: Option<[f32; 16]>) {
        self.core
            .pickables
            .add(value, 1, position, Some([0.; 3]), stuck, self.core.elapsed);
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
                self.core.blast.bomb_registered.remove(&id);
            }
            projectiles::Effect::Impact { .. } | projectiles::Effect::Trail { .. } => {}
        }
    }
}
