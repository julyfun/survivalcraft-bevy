//! Health is simulated inside Core for both local and TCP Runtime transports.
use crate::{
    authority::Core,
    health::{self, Context, Effect},
    locomotion::{Body, BodyId},
    protocol::ServerMessage,
};
use bevy::math::{IVec3, Vec3};

fn context(core: &Core, body: &Body, eye_y: f32, encoded: u64) -> Context {
    let feet = Vec3::from_array(body.position);
    let eye = IVec3::new(
        feet.x.floor() as i32,
        eye_y.floor() as i32,
        feet.z.floor() as i32,
    );
    Context {
        time: core.calendar.game_time,
        age: core.elapsed,
        dt: core.sim_dt,
        age_delta: core.sim_dt,
        player: false,
        mode: 2,
        food: 0.,
        sleep: 0.,
        resilience: 1.,
        invulnerable: false,
        y: feet.y,
        eye_fluid: crate::fluids::max_level(core.world.get(eye)).is_some(),
        immersion: body.immersion_factor,
        magma: body.immersion_fluid == Some(92),
        embedded: body.embedded_in_ice(),
        crushed: body.crushed,
        collision: body.motion.collision[1],
        standing: body.standing,
        standing_body: body.standing_body.is_some(),
        burning: core
            .blast
            .on_fire
            .get(&encoded)
            .is_some_and(|s| s.duration > 0. || s.touches),
    }
}
impl Core {
    /// Commands can injure while the world is paused, before the first body
    /// frame, or immediately before disconnect. Finalize that transaction before
    /// a save can retain a dead player with undropped inventory.
    pub(crate) fn finish_pending_player_deaths(&mut self) {
        let ids: Vec<_> = self
            .players
            .iter()
            .filter_map(|(&id, a)| {
                (a.view.health <= 0. && a.life.as_ref().is_none_or(|s| s.death_tick.is_none()))
                    .then_some(id)
            })
            .collect();
        for id in ids {
            let a = self.players.get_mut(&id).unwrap();
            a.body
                .get_or_insert_with(|| Body::from_eye(Vec3::from_array(a.view.position)));
            let state = a.life.get_or_insert_with(Default::default);
            state.death_tick = Some(self.tick);
            state.death_time = Some(self.elapsed);
            state.last = 0.;
            a.view.level = (a.view.level / 2.).floor().max(1.);
            a.view.mining = None;
            a.open_bench = None;
            a.crossbow_drag = None;
            a.inspecting_stats = false;
            self.drop_dead_player(id);
            self.emit_death_particles(BodyId::Player(id));
        }
    }
    pub(crate) fn injure_body(&mut self, id: BodyId, amount: f32, ignore: bool, cause: &str) {
        match id {
            BodyId::Player(id) => {
                let a = self.players.get_mut(&id).unwrap();
                a.life
                    .get_or_insert_with(|| crate::health::State {
                        last: a.view.health,
                        ..Default::default()
                    })
                    .injure(
                        &mut a.view.health,
                        amount,
                        !self.config.survival,
                        ignore,
                        cause,
                    );
            }
            BodyId::Creature(id) => {
                let a = self.creatures.iter_mut().find(|a| a.view.id == id).unwrap();
                a.life
                    .get_or_insert_with(|| crate::health::State {
                        last: a.view.health,
                        ..Default::default()
                    })
                    .injure(&mut a.view.health, amount, false, ignore, cause);
            }
        }
    }
    pub(crate) fn update_health(&mut self) {
        let ids: Vec<_> = self.connected.iter().copied().collect();
        for id in ids {
            let a = &self.players[&id];
            let Some(body) = a.body.as_ref() else {
                continue;
            };
            let mut c = context(self, body, body.eye_with_yaw(a.view.yaw).y, id << 1);
            c.player = true;
            c.mode = self.mode() as i32;
            c.food = a.view.food;
            c.sleep = a.sleep.as_ref().map_or(0., |s| s.factor);
            c.resilience = a.calculate_level_factors(self.mode() as u8).resilience;
            c.invulnerable = !self.config.survival;
            let a = self.players.get_mut(&id).unwrap();
            let state = a.life.get_or_insert_with(Default::default);
            let effects = state.update(
                &mut a.view.health,
                &mut a.view.air,
                health::profile("Player"),
                &c,
            );
            if a.view.health <= 0. && state.death_tick.is_none() {
                state.death_tick = Some(self.tick);
                a.view.level = (a.view.level / 2.).floor().max(1.);
                a.view.mining = None;
                a.open_bench = None;
                a.crossbow_drag = None;
                a.inspecting_stats = false;
            }
            let mut view = state.view(self.tick);
            let (min, max) = a.body.as_ref().unwrap().bounds();
            view.center = ((min + max) / 2.).to_array();
            a.view.life = Some(view);
            for effect in effects {
                match effect {
                    Effect::Death => {
                        self.drop_dead_player(id);
                        self.emit_death_particles(BodyId::Player(id));
                    }
                    Effect::ComeBack => self.events.push((
                        id,
                        ServerMessage::VitalNotice {
                            text: "Come back!".into(),
                            blinking: true,
                            notify: false,
                        },
                    )),
                    Effect::Pain => {
                        let a = self.players.get_mut(&id).unwrap();
                        let (last, random) = a
                            .vital_sounds
                            .get_or_insert_with(|| (-1000., crate::noise::Random::new(id as u32)));
                        if c.time > *last + 1. {
                            *last = c.time;
                            let pitch = -0.1 + 0.2 * random.unit();
                            let effect = crate::blast::Effect::CreatureSound {
                                directory: "Audio/Creatures/MalePain".into(),
                                pitch,
                                position: a.body.as_ref().unwrap().position,
                                minimum: 4.,
                            };
                            self.emit_blast(effect);
                        }
                    }
                    Effect::Despawn => {} // PlayerData owns removal of the player entity.
                }
            }
        }
        let ids: Vec<_> = self.creatures.iter().map(|a| a.view.id).collect();
        let mut remove = Vec::new();
        let mut deaths = Vec::new();
        let mut pains = Vec::new();
        for id in ids {
            let a = self.creatures.iter().find(|a| a.view.id == id).unwrap();
            let Some(body) = a.body.as_ref() else {
                continue;
            };
            // Current animal model eye offset is the existing body-relative view.
            let c = context(
                self,
                body,
                body.position[1] + body.profile.size[1] * 0.95,
                (id << 1) | 1,
            );
            let a = self.creatures.iter_mut().find(|a| a.view.id == id).unwrap();
            let state = a.life.get_or_insert_with(Default::default);
            let mut air = state.air;
            let effects = state.update(
                &mut a.view.health,
                &mut air,
                health::profile(&a.view.model),
                &c,
            );
            state.air = air;
            if effects.contains(&Effect::Death) {
                deaths.push(BodyId::Creature(id));
            }
            if effects.contains(&Effect::Pain) {
                pains.push(id);
            }
            if effects.contains(&Effect::Despawn) {
                state.despawn_time.get_or_insert(self.elapsed);
            }
            if state.despawn_time.is_some_and(|t| self.elapsed >= t + 2.) {
                remove.push(id);
            }
        }
        for id in deaths {
            self.emit_death_particles(id);
        }
        for id in pains {
            self.creature_pain(id);
        }
        self.update_loot();
        for &id in &remove {
            self.remove_creature_attacker(BodyId::Creature(id));
        }
        self.creatures.retain(|a| !remove.contains(&a.view.id));
        for id in remove {
            self.body_space.remove(BodyId::Creature(id));
        }
    }
    fn emit_death_particles(&mut self, id: BodyId) {
        let body = self.body(id).expect("dead entity body");
        let position =
            (Vec3::from_array(body.position) + Vec3::Y * (body.height() / 2.)).to_array();
        let size = body.profile.size[0];
        let serial = self.blast.next_debris;
        self.blast.next_debris += 1;
        self.emit_blast(crate::blast::Effect::DeathParticles {
            position,
            size,
            serial,
            seed: self.config.seed ^ serial as u32 ^ 0x4b494c4c,
        });
    }
    fn drop_dead_player(&mut self, id: u64) {
        let a = self.players.get_mut(&id).unwrap();
        let body = a.body.as_ref().unwrap();
        let (min, max) = body.bounds();
        let point = ((min + max) / 2.).to_array();
        let state = a.life.as_mut().unwrap();
        let random = state.drop_random.get_or_insert_with(|| {
            crate::noise::Random::new(self.config.seed ^ id as u32 ^ self.tick as u32 ^ 0x44454144)
        });
        let mut clothes_random =
            crate::noise::Random::new(self.config.seed ^ id as u32 ^ self.tick as u32 ^ 0x434c4f54);
        let drops = PlayerInventories {
            active: &mut a.view.inventory,
            inactive: a
                .inactive_inventory
                .as_mut()
                .map(|other| &mut other.inventory),
            crafting: &mut a.view.personal_crafting,
            clothing: a.clothing.as_mut(),
        }
        .drop_all(&self.catalog, random, &mut clothes_random);
        if let Some(clothes) = a.clothing.as_ref() {
            a.view.clothes = clothes.into();
        }
        for (slot, velocity) in drops {
            self.pickables.add(
                slot.value,
                slot.count,
                point,
                Some(velocity),
                None,
                self.elapsed,
            );
        }
    }
    pub(crate) fn respawn(&mut self, id: u64) -> Result<(), String> {
        let a = &self.players[&id];
        if a.view.health > 0. {
            return Err("Player is alive".into());
        }
        if !a
            .life
            .as_ref()
            .is_some_and(|s| s.view(self.tick).respawn_ready)
        {
            return Err("Respawn delay".into());
        }
        match self.rules().respawn_action() {
            crate::world_rules::DeathAction::Menu => {
                return Err("Cannot respawn in Cruel game mode".into());
            }
            crate::world_rules::DeathAction::RestartAdventure => {
                self.restart_requested = true;
                return Ok(());
            }
            crate::world_rules::DeathAction::Respawn => {}
        }
        // Entity recreation is server-owned. Identity and level belong to PlayerData.
        let level = a.view.level;
        let token = a.token.clone();
        let acknowledged = a.view.acknowledged;
        let name = a.view.name.clone();
        let strikes = a.view.lightning_strikes;
        let food_statistics = a.food_statistics.clone();
        let sleep_statistics = a.sleep_statistics.clone();
        let personal_spawn = a.personal_spawn;
        let respawn_position = self.respawn_position(id);
        let mut fresh = self.new_actor(id, name)?;
        fresh.view.inventory = if self.config.survival {
            Default::default()
        } else {
            crate::inventory::Inventory::creative()
        };
        fresh.token = token;
        fresh.view.level = level;
        fresh.view.acknowledged = acknowledged;
        fresh.view.lightning_strikes = strikes;
        fresh.food_statistics = food_statistics;
        fresh.sleep_statistics = sleep_statistics;
        fresh.personal_spawn = personal_spawn;
        fresh.clothing = Some(crate::clothing::State::new(id as u32));
        fresh.view.clothes = fresh.clothing.as_ref().unwrap().into();
        fresh.view.position = respawn_position;
        // A respawn creates a new entity. Remembered attacker bodies refer to
        // the removed corpse, even though the player's network identity is reused.
        self.remove_creature_attacker(BodyId::Player(id));
        self.blast.on_fire.remove(&(id << 1));
        self.blast.player_fire.remove(&id);
        self.players.insert(id, fresh);
        self.adopt_hotbar(id)?;
        self.save_requested = true;
        Ok(())
    }
}
pub fn drop_velocity(random: &mut crate::noise::Random) -> [f32; 3] {
    let speed = 5. + 5. * random.unit();
    let v = Vec3::new(
        -1. + 2. * random.unit(),
        1. + random.unit(),
        -1. + 2. * random.unit(),
    );
    (crate::explosions::normalized(v) * speed).to_array()
}

pub fn drop_inventory(
    inventory: &mut crate::inventory::Inventory,
    random: &mut crate::noise::Random,
) -> Vec<(crate::inventory::Slot, [f32; 3])> {
    // ComponentCreativeInventory.DropAllItems is deliberately empty.
    if inventory.creative {
        return Vec::new();
    }
    let mut drops = Vec::new();
    for i in 0..inventory.slots.len() {
        let velocity = drop_velocity(random);
        let s = inventory.slot(i);
        let count = inventory.remove_slot(i, s.count);
        if count > 0 {
            drops.push((crate::inventory::Slot { count, ..s }, velocity));
        }
    }
    drops
}
pub fn drop_clothes(
    clothes: &mut crate::clothing::State,
    random: &mut crate::noise::Random,
) -> Vec<(crate::inventory::Slot, [f32; 3])> {
    let mut drops = Vec::new();
    for i in 0..4 {
        if let Some(&value) = clothes.layers[i].last() {
            let count = clothes.remove(i, 1);
            drops.push((
                crate::inventory::Slot { value, count },
                drop_velocity(random),
            ));
        }
    }
    drops
}

/// Entity.FindComponents<IInventory> visits clothing, the normal bag and the
/// personal crafting table in that order in both original player templates.
/// Furniture and creative inventories have no-op DropAllItems methods.
pub(crate) struct PlayerInventories<'a> {
    pub active: &'a mut crate::inventory::Inventory,
    pub inactive: Option<&'a mut crate::inventory::Inventory>,
    pub crafting: &'a mut crate::crafting_table::Table,
    pub clothing: Option<&'a mut crate::clothing::State>,
}
impl PlayerInventories<'_> {
    pub fn drop_all(
        self,
        catalog: &crate::catalog::Catalog,
        normal_random: &mut crate::noise::Random,
        clothing_random: &mut crate::noise::Random,
    ) -> Vec<(crate::inventory::Slot, [f32; 3])> {
        let mut drops = self
            .clothing
            .map_or_else(Vec::new, |clothes| drop_clothes(clothes, clothing_random));
        if !self.active.creative {
            drops.extend(drop_inventory(self.active, normal_random));
        } else if let Some(normal) = self.inactive {
            drops.extend(drop_inventory(normal, normal_random));
        } else {
            // The other original component exists even before its first mode
            // switch. Preserve the empty bag's per-slot random consumption.
            drops.extend(drop_inventory(&mut Default::default(), normal_random));
        }
        drops.extend(self.crafting.drop_all(catalog));
        drops
    }
}
