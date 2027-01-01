//! Server-owned cabinets and cancellable, per-character reloads.
use crate::{
    authority::Core,
    simulation::{
        entities::{Controller, Equipment},
        interactions::eye_forward,
        placement,
    },
};
use bevy::math::{IVec3, Vec3, Vec3Swizzles};
use sc_world::{
    protocol::PlayerId,
    protocol_core::{self, Action, CABINET, Cabinet, RELOAD_TICKS, View},
    terrain::key,
    world_rules::Mode,
};
use std::collections::BTreeMap;

// Full extents along X, Y and Z. Every generated plaza gets this zone when enabled.
const VILLAGE_SIZE: [u16; 3] = [128, 32, 128];

#[derive(Default)]
pub(crate) struct State {
    pub cabinets: Vec<Cabinet>,
    pub loading: BTreeMap<PlayerId, Reload>,
    pub range: bool,
}

impl State {
    pub fn idle(&self) -> bool {
        self.cabinets.is_empty() && self.loading.is_empty()
    }
}

pub(crate) struct Reload {
    slot: usize,
    weapon: u32,
    start: u64,
}

impl Core {
    pub fn start_protocol_range(&mut self) -> Result<(), String> {
        let mut p = Vec3::from_array(self.simulation.spawn_point())
            .floor()
            .as_ivec3()
            - IVec3::Z * 3;
        self.simulation.terrain_mut().ensure(key(p));
        p.y = self.simulation.terrain().top_height(p.x, p.z) + 1;
        self.place_cabinet(0, p)?;
        self.protocols.range = true;
        Ok(())
    }

    pub(crate) fn equip_range_player(&mut self, id: PlayerId) -> Result<(), String> {
        self.simulation.configure_player(id, |player| {
            player.view.yaw = 0.;
            player.view.pitch = -0.29;
            let bag = &mut player.view.inventory;
            *bag = sc_world::inventory::Inventory {
                visible: sc_world::hotbar::MIN_VISIBLE,
                ..Default::default()
            };
            for (i, value) in [212, 200, 191, 212 | (1 << 14), 124, 3].into_iter().enumerate() {
                if !bag.add_slot(i, value, 1) {
                    return Err("Invalid range item".into());
                }
            }
            // Leave the last hotbar slot free for bare hands.
            let supplies = [
                109,
                205,
                214,
                214 | (1 << 14),
                192 | (5 << 14),
                192 | (6 << 14),
                192,
                192 | (1 << 14),
            ];
            for (i, value) in supplies.into_iter().enumerate() {
                if !bag.add_slot(sc_world::inventory::HOT_SLOTS + i, value, 24) {
                    return Err("Range supplies exceed inventory capacity".into());
                }
            }
            Ok(())
        })?
    }

    fn protocol_spaces(&self, eye: Vec3) -> impl Iterator<Item = Cabinet> {
        let villages = self
            .simulation
            .world_rules()
            .is_some_and(|r| r.debug_village_protocols);
        let radius = i32::from(VILLAGE_SIZE[0].max(VILLAGE_SIZE[2])) / 2 + 32;
        let plazas = villages.then(|| {
            sc_world::generation::settlement::plazas(
                self.simulation.terrain(),
                eye.xz().floor().as_ivec2(),
                radius,
            )
        });
        self.protocols
            .cabinets
            .iter()
            .copied()
            .chain(plazas.into_iter().flatten().map(|p| Cabinet {
                cell: p.to_array(),
                owner: 0,
                enabled: true,
                size: VILLAGE_SIZE,
                village: true,
            }))
    }

    fn can_reload_at(&self, eye: Vec3) -> bool {
        self.protocol_spaces(eye).any(|c| c.covers(eye))
    }

    pub(crate) fn protocol_view(&self, eye: Vec3) -> View {
        let near = |p: Vec3| p.distance_squared(eye) <= 128. * 128.;
        View {
            cabinets: self
                .protocol_spaces(eye)
                .filter(|c| {
                    ((eye - c.center()).abs() - c.half())
                        .max(Vec3::ZERO)
                        .length_squared()
                        <= 128. * 128.
                })
                .collect(),
            loading: self
                .protocols
                .loading
                .iter()
                .filter(|(id, _)| {
                    self.player(**id)
                        .is_some_and(|p| near(p.view.position.into()))
                })
                .map(|(&id, r)| (id, (self.tick() - r.start) as f32 / RELOAD_TICKS as f32))
                .collect(),
        }
    }

    fn place_cabinet(&mut self, owner: PlayerId, cell: IVec3) -> Result<(), String> {
        if !self
            .simulation
            .terrain()
            .loaded_value(cell)
            .is_some_and(|v| v & 1023 == 0)
            || placement::occupied(
                &self.simulation.world,
                cell.as_vec3(),
                cell.as_vec3() + Vec3::ONE,
            )
            || self.simulation.store(&cell.to_array()).is_some()
        {
            return Err("No room for a cabinet".into());
        }
        self.edit(cell, CABINET);
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        self.protocols.cabinets.push(Cabinet {
            cell: cell.to_array(),
            owner,
            enabled: true,
            size: [protocol_core::MIN_SIZE; 3],
            village: false,
        });
        self.simulation.request_save(true);
        Ok(())
    }

    pub(crate) fn protocol_action(&mut self, id: PlayerId, action: Action) -> Result<(), String> {
        let p = self.player(id).ok_or("Unknown player")?;
        let eye = Vec3::from_array(p.view.position);
        if p.view.health <= 0. || p.sleep_blocked() || !self.simulation.connected().contains(&id) {
            return Err("Player unavailable".into());
        }
        match action {
            Action::Place => {
                if self.mode() == Mode::Adventure
                    || self.protocols.cabinets.iter().any(|c| c.owner == id)
                {
                    return Err("Cannot place another cabinet".into());
                }
                let hit = self
                    .simulation
                    .terrain()
                    .ray_hit(eye, eye_forward(p.view.yaw, p.view.pitch))
                    .filter(|h| h.distance <= 4.5 && h.adjacent == h.cell + IVec3::Y)
                    .ok_or("Aim at nearby ground")?;
                self.place_cabinet(id, hit.adjacent)?;
            }
            Action::Enable(cell, _) | Action::Resize(cell, ..) | Action::Remove(cell) => {
                let index = self
                    .protocols
                    .cabinets
                    .iter()
                    .position(|c| c.cell == cell && c.accessible(id, eye))
                    .ok_or("Cabinet unavailable")?;
                let cabinet = self.protocols.cabinets[index];
                let pos = IVec3::from_array(cell);
                if !protocol_core::is_cabinet(self.simulation.terrain().value(pos)) {
                    return Err("Cabinet changed".into());
                }
                if let Action::Resize(_, axis, size) = action {
                    if !(protocol_core::MIN_SIZE..=protocol_core::MAX_SIZE).contains(&size)
                        || !size.is_power_of_two()
                    {
                        return Err("Invalid cabinet dimension".into());
                    }
                    *self.protocols.cabinets[index]
                        .size
                        .get_mut(usize::from(axis))
                        .ok_or("Invalid axis")? = size;
                } else if let Action::Enable(_, enabled) = action {
                    self.protocols.cabinets[index].enabled = enabled;
                } else {
                    if cabinet.owner != id || self.mode() == Mode::Adventure {
                        return Err("Cannot remove this cabinet".into());
                    }
                    self.edit(pos, 0);
                    self.protocols.cabinets.swap_remove(index);
                }
                self.simulation.request_save(true);
            }
            Action::Reload { slot, weapon } => {
                if !self.can_reload_at(eye)
                    || self.protocols.loading.contains_key(&id)
                    || p.input.selected != slot
                    || slot >= p.view.inventory.visible
                {
                    return Err("Reload unavailable".into());
                }
                let slot = usize::from(slot);
                let held = p.view.inventory.slot(slot);
                if held.value != weapon {
                    return Err("Weapon changed".into());
                }
                protocol_core::plan(p.view.inventory, held)
                    .map_err(|_| "Missing ammunition")?;
                self.protocols.loading.insert(
                    id,
                    Reload {
                        slot,
                        weapon,
                        start: self.tick(),
                    },
                );
            }
        }
        Ok(())
    }

    pub(crate) fn tick_protocols(&mut self) {
        let terrain = self.simulation.terrain();
        self.protocols.cabinets.retain(|c| {
            terrain
                .loaded_value(c.cell.into())
                .is_none_or(protocol_core::is_cabinet)
        });
        let mut loading = std::mem::take(&mut self.protocols.loading);
        loading.retain(|&id, r| self.continue_reload(id, r));
        self.protocols.loading = loading;
    }

    fn continue_reload(&mut self, id: PlayerId, r: &Reload) -> bool {
        let Some(p) = self.player(id) else {
            return false;
        };
        let held = p.view.inventory.slot(r.slot);
        if !self
            .simulation
            .world
            .get::<Controller>(p.entity)
            .is_some_and(|c| c.active(self.tick()))
            || p.view.health <= 0.
            || p.view.selected as usize != r.slot
            || held.value != r.weapon
            || p.input.aim
            || p.input.dig
            || p.input.fire_weapon
            || p.sleep_blocked()
            || p.weapon.binding.is_some()
            || p.crossbow_drag.is_some()
            || !self.can_reload_at(p.view.position.into())
        {
            return false;
        }
        if self.tick() - r.start < RELOAD_TICKS {
            return true;
        }
        // Nothing is reserved. Recheck every ingredient before committing the transaction.
        let Ok(load) = protocol_core::plan(p.view.inventory, held) else {
            return false;
        };
        let entity = p.entity;
        let eye = Vec3::from_array(p.view.position);
        if let Some(mut equipment) = self.simulation.world.get_mut::<Equipment>(entity) {
            let bag = &mut equipment.inventory;
            for i in load.sources {
                bag.remove_slot(i, 1);
            }
            bag.slots[r.slot].value = load.loaded;
            let clip = match r.weapon & 1023 {
                212 => "Audio/HammerCock",
                200 => "Audio/CrossbowDraw",
                _ => "Audio/UI/ItemMoved",
            };
            self.simulation.player_sound(id, eye, clip);
        }
        false
    }
}
