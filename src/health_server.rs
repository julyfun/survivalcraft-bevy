//! Legacy transport/storage adapters for the ECS health and death systems.
use crate::{
    authority::Core,
    locomotion::BodyId,
    protocol::ServerMessage,
    simulation::{
        Frame, Rules,
        life::{self, Batch, Pass, PlayerEffect},
    },
};
use bevy::math::Vec3;
use std::collections::{BTreeMap, BTreeSet};

impl Core {
    fn run_life(&mut self, batch: Batch) -> Result<life::Events, String> {
        let rules = Rules {
            seed: self.config.seed,
            survival: self.config.survival,
            mode: self.mode() as u8,
            mechanics: self.mechanics(),
        };
        let frame = Frame {
            tick: self.tick,
            age: self.simulation.time().elapsed,
            game_time: self.simulation.time().calendar.game_time,
            dt: self.sim_dt,
        };
        let output =
            self.simulation
                .life(&mut self.world, &mut self.catalog, rules, frame, batch)?;
        self.players.extend(output.players);
        self.creatures.extend(output.creatures);
        self.creatures.sort_by_key(|c| c.view.id);
        Ok(output.events)
    }
    fn apply_life_events(&mut self, events: life::Events) {
        for event in events.players {
            match event {
                PlayerEffect::Drop {
                    value,
                    count,
                    position,
                    velocity,
                } => {
                    self.simulation.add_pickable(
                        value,
                        count,
                        position,
                        Some(velocity),
                        None,
                        self.simulation.time().elapsed,
                    );
                }
                PlayerEffect::Death(id) => self.emit_death_particles(id),
                PlayerEffect::Blast(effect) => self.emit_blast(effect),
                PlayerEffect::ComeBack(id) => self.events.push((
                    id,
                    ServerMessage::VitalNotice {
                        text: "Come back!".into(),
                        blinking: true,
                        notify: false,
                    },
                )),
            }
        }
        for id in events.creature_deaths {
            self.emit_death_particles(id);
        }
        for id in events.creature_pains {
            self.creature_pain(id);
        }
        for drop in events.loot {
            self.simulation.add_pickable(
                drop.value,
                1,
                drop.position,
                None,
                None,
                self.simulation.time().elapsed,
            );
        }
        for &id in &events.remove {
            self.remove_creature_attacker(BodyId::Creature(id));
        }
        self.creatures
            .retain(|c| !events.remove.contains(&c.view.id));
        for id in events.remove {
            self.simulation
                .body_space_mut()
                .remove(BodyId::Creature(id));
        }
    }
    pub(crate) fn finish_pending_player_deaths(&mut self) {
        if self.simulation_error.is_some() {
            return;
        }
        let ids: Vec<_> = self
            .players
            .iter()
            .filter_map(|(&id, a)| {
                (a.view.health <= 0. && a.life.as_ref().is_none_or(|s| s.death_tick.is_none()))
                    .then_some(id)
            })
            .collect();
        if ids.is_empty() {
            return;
        }
        let result = (|| -> Result<(), String> {
            let mut players = BTreeMap::new();
            for id in ids {
                players.insert(
                    id,
                    self.players.remove(&id).ok_or("Dead player is missing")?,
                );
            }
            let events = self.run_life(Batch {
                pass: Pass::Finalize,
                players,
                creatures: Vec::new(),
                burning: BTreeSet::new(),
                burning_loot: BTreeSet::new(),
            })?;
            // Only player transactions run here, even when the world is paused.
            for event in events.players {
                match event {
                    PlayerEffect::Drop {
                        value,
                        count,
                        position,
                        velocity,
                    } => {
                        self.simulation.add_pickable(
                            value,
                            count,
                            position,
                            Some(velocity),
                            None,
                            self.simulation.time().elapsed,
                        );
                    }
                    PlayerEffect::Death(id) => self.emit_death_particles(id),
                    PlayerEffect::Blast(effect) => self.emit_blast(effect),
                    PlayerEffect::ComeBack(_) => {}
                }
            }
            Ok(())
        })();
        if let Err(error) = result {
            self.simulation_error = Some(error);
        }
    }
    pub(crate) fn injure_body(&mut self, id: BodyId, amount: f32, ignore: bool, cause: &str) {
        if self.simulation_error.is_some() {
            return;
        }
        let mut players = BTreeMap::new();
        let mut creatures = Vec::new();
        match id {
            BodyId::Player(player) => {
                let Some(actor) = self.players.remove(&player) else {
                    return;
                };
                players.insert(player, actor);
            }
            BodyId::Creature(creature) => {
                let Some(index) = self.creatures.iter().position(|c| c.view.id == creature) else {
                    return;
                };
                creatures.push(self.creatures.remove(index));
            }
        }
        let injury = life::Injury {
            target: id,
            amount,
            ignore,
            cause: cause.into(),
        };
        if let Err(error) = self.run_life(Batch {
            pass: Pass::Injury(injury),
            players,
            creatures,
            burning: BTreeSet::new(),
            burning_loot: BTreeSet::new(),
        }) {
            self.simulation_error = Some(error);
        }
    }
    pub(crate) fn update_health(&mut self) {
        if self.simulation_error.is_some() {
            return;
        }
        let result = (|| -> Result<(), String> {
            let mut ids = Vec::new();
            for &id in &self.connected {
                if self
                    .players
                    .get(&id)
                    .ok_or("Connected player is missing")?
                    .body
                    .is_some()
                {
                    ids.push(id);
                }
            }
            let mut players = BTreeMap::new();
            for id in ids {
                players.insert(
                    id,
                    self.players.remove(&id).ok_or("Player life is missing")?,
                );
            }
            let (creatures, cold): (Vec<_>, Vec<_>) = std::mem::take(&mut self.creatures)
                .into_iter()
                .partition(|c| c.body.is_some());
            self.creatures = cold;
            let burning = self
                .blast
                .on_fire
                .iter()
                .filter_map(|(&encoded, state)| {
                    if state.duration <= 0. && !state.touches {
                        return None;
                    }
                    Some(if encoded & 1 == 0 {
                        BodyId::Player(encoded >> 1)
                    } else {
                        BodyId::Creature(encoded >> 1)
                    })
                })
                .collect();
            let events = self.run_life(Batch {
                pass: Pass::Update,
                players,
                creatures,
                burning,
                burning_loot: self
                    .blast
                    .on_fire
                    .iter()
                    .filter_map(|(&encoded, state)| {
                        (state.duration > 0.).then_some(if encoded & 1 == 0 {
                            BodyId::Player(encoded >> 1)
                        } else {
                            BodyId::Creature(encoded >> 1)
                        })
                    })
                    .collect(),
            })?;
            self.apply_life_events(events);
            Ok(())
        })();
        if let Err(error) = result {
            self.simulation_error = Some(error);
        }
    }
    fn emit_death_particles(&mut self, id: BodyId) {
        let Some(body) = self.body(id) else {
            self.simulation_error = Some("Dead entity body is missing".into());
            return;
        };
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
    pub(crate) fn respawn(&mut self, id: u64) -> Result<(), String> {
        let a = self.players.get(&id).ok_or("Unknown player")?;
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
        let clothing = crate::clothing::State::new(id as u32);
        fresh.view.clothes = (&clothing).into();
        fresh.clothing = Some(clothing);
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
