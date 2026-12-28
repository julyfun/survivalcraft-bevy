//! Server-driven characters use the same bodies, inventories and actions as humans.
use super::{entities::*, *};
use sc_core::noise::Random;
use sc_world::{
    inventory::{Inventory, Slot},
    item_processing,
    player_profile::SKINS,
    plugin_items,
};
use serde::{Deserialize, Serialize};

// Keep generated identities out of the account allocator, including after a rollback.
pub(crate) const FIRST_ID: PlayerId = 1 << 48;

#[derive(Component, Default)]
pub(super) struct InfiniteAmmo;
#[derive(Component, Default)]
pub(super) struct UnbreakableTools;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct FactionId(pub u64);

#[derive(Component, Clone, Serialize, Deserialize)]
#[require(InfiniteAmmo, UnbreakableTools)]
pub(crate) struct Villager {
    pub home: [f32; 3],
}

#[derive(Resource, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Population {
    pub births: u64,
    pub members: BTreeMap<PlayerId, FactionId>,
}

impl Population {
    pub(super) fn allies(&self, a: PlayerId, b: PlayerId) -> bool {
        self.members
            .get(&a)
            .is_some_and(|team| self.members.get(&b) == Some(team))
    }
}

fn outfit(seed: u32, rng: &mut Random) -> sc_world::clothing::State {
    let mut clothing = sc_world::clothing::State::new(seed);
    let armor: &[u32] = if rng.unit() < 0.25 {
        &[10, 3, 4, 9]
    } else {
        &[23, 28]
    };
    for &piece in armor {
        clothing.process_clothing(203 | (piece << 14), 1);
    }
    clothing
}

fn loadout(rng: &mut Random, catalog: &Catalog) -> Result<Inventory, String> {
    let gun = rng.unit() < 0.35;
    let (mut weapon, ammo, loads): (u32, u32, &[u32]) = if gun {
        (212, 214, &[109, 205, 214])
    } else {
        (191, 192, &[192])
    };
    let slot = |value| Slot { value, count: 1 };
    for &item in loads {
        weapon = item_processing::replacement(slot(weapon), item).ok_or("Invalid weapon preset")?;
    }
    if gun
        && rng.unit() < 0.2
        && let Some(scope) = plugin_items::items()
            .iter()
            .find(|i| i.crafting_id == "sniperscope" && catalog.blocks.contains_key(&i.id))
        && let Some(scoped) = plugin_items::install_attachment(slot(weapon), u32::from(scope.id))
    {
        weapon = scoped;
    }
    let mut inventory = Inventory::default();
    inventory.add_slot(0, weapon, 1);
    inventory.add_slot(1, ammo, 10);
    Ok(inventory)
}

impl AuthorityWorld {
    pub(crate) fn saved_villagers(&self) -> BTreeMap<PlayerId, Villager> {
        self.world
            .resource::<Identities>()
            .players
            .range(FIRST_ID..)
            .filter_map(|(&id, &e)| self.world.get::<Villager>(e).map(|v| (id, v.clone())))
            .collect()
    }

    pub(crate) fn restore_villagers(
        &mut self,
        saved: BTreeMap<PlayerId, Villager>,
    ) -> Result<(), String> {
        for (id, resident) in saved {
            let entity = self.player(id).ok_or("Missing villager")?.entity;
            if !Vec3::from_array(resident.home).is_finite() {
                return Err("Invalid villager home".into());
            }
            self.world.entity_mut(entity).insert((resident, Simulated));
        }
        Ok(())
    }

    pub(crate) fn spawn_villager(&mut self, position: Vec3) -> Result<PlayerId, String> {
        let serial = self.world.resource::<Population>().births;
        let id = FIRST_ID
            .checked_add(serial)
            .filter(|&id| id < 2 * FIRST_ID)
            .ok_or("Character identity exhausted")?;
        let seed = self.seed() ^ (id as u32).wrapping_mul(0x9e37_79b9);
        let mut rng = Random::new(seed);
        let skin = SKINS[rng.range(0, SKINS.len() as i32 - 1) as usize];
        let inventory = loadout(&mut rng, self.catalog())?;
        let level = self
            .world
            .resource::<sc_world::miner::Profiles>()
            .all()
            .get(&((inventory.slot(0).value & 1023) as u16))
            .map_or(1, |profile| profile.level.max(1));
        let spawn = PlayerSpawn {
            id,
            name: format!("{} (AI)", skin.name),
            female: skin.female,
            skin: skin.id.into(),
            token: String::new(),
            position: position.to_array(),
            inventory,
            clothing: outfit(seed, &mut rng),
        };
        let mut bundle = PlayerBundle::born(spawn, self.tick(), self.seed());
        bundle.values.level = level as f32;
        bundle.values.statistics.spawn(self.time().elapsed, false);
        let e = spawn_player_bundle(&mut self.world, bundle, false, true)?;
        self.world.entity_mut(e).insert(Villager {
            home: position.to_array(),
        });
        let mut population = self.world.resource_mut::<Population>();
        population.births += 1;
        population.members.insert(id, FactionId(0));
        self.request_save(true);
        Ok(id)
    }
}

pub(super) fn drive(
    frame: Res<Frame>,
    mut villagers: Query<(&CharacterValues, &mut Controller), (With<Villager>, With<Simulated>)>,
) {
    for (values, mut controller) in &mut villagers {
        controller.input = Input {
            active: true,
            yaw: values.yaw,
            pitch: values.pitch,
            selected: values.selected,
            ..default()
        };
        controller.last_input = frame.tick;
    }
}

pub(super) fn retire(
    mut commands: Commands,
    mut ids: ResMut<Identities>,
    mut spatial: ResMut<SpatialIndex>,
    mut save: ResMut<SaveRequest>,
    mut population: ResMut<Population>,
    shots: Query<&weapons::ProjectileBody>,
    villagers: Query<(Entity, &Identity, &Life), With<Villager>>,
) {
    for (entity, id, life) in &villagers {
        if let BodyId::Player(id) = id.id
            && life.state.as_ref().is_some_and(|s| s.death_tick.is_some())
        {
            spatial.0.remove(BodyId::Player(id));
            // Keep attribution and faction checks until the last shot resolves.
            if shots.iter().any(|p| p.state.owner == Some(id << 1)) {
                commands.entity(entity).remove::<Simulated>();
                continue;
            }
            ids.players.remove(&id);
            population.members.remove(&id);
            save.record(true);
            commands.entity(entity).despawn();
        }
    }
}
