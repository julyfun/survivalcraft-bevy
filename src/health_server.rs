//! Player respawn commands and external injuries.
#[cfg(test)]
use crate::simulation::life;
use crate::{authority::Core, locomotion::BodyId};
use bevy::math::Vec3;

impl Core {
    #[cfg(test)]
    pub(crate) fn injure_body(&mut self, id: BodyId, amount: f32, ignore: bool, cause: &str) {
        if self.simulation_error.is_some() {
            return;
        }
        let injury = life::Injury {
            target: id,
            amount,
            ignore,
            cause: cause.into(),
        };
        if let Err(error) = self
            .simulation
            .injure_resident(injury, self.simulation.survival())
        {
            self.simulation_error = Some(error);
        }
    }
    pub(crate) fn respawn(&mut self, id: u64) -> Result<(), String> {
        let a = self.player(id).ok_or("Unknown player")?;
        if a.view.health > 0. {
            return Err("Player is alive".into());
        }
        if !a
            .life
            .as_ref()
            .is_some_and(|s| s.view(self.tick()).respawn_ready)
        {
            return Err("Respawn delay".into());
        }
        match self.rules().respawn_action() {
            crate::world_rules::DeathAction::Menu => {
                return Err("Cannot respawn in Cruel game mode".into());
            }
            crate::world_rules::DeathAction::RestartAdventure => {
                self.simulation.set_restart_requested(true);
                return Ok(());
            }
            crate::world_rules::DeathAction::Respawn => {}
        }
        let respawn_position = self.simulation.respawn_position(id);
        // Attackers refer to the old body. Clear their references before
        // installing the new body on the same stable player identity.
        self.remove_creature_attacker(BodyId::Player(id));
        self.simulation.clear_body_fire(BodyId::Player(id));
        self.simulation.respawn_player(
            id,
            respawn_position,
            self.simulation.seed(),
            self.simulation.survival(),
        )?;
        self.adopt_hotbar(id)?;
        self.simulation.request_save(true);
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
