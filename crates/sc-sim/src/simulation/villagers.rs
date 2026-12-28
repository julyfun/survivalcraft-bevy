//! Server-driven characters use the same bodies, inventories and actions as humans.
use super::{entities::*, *};
use sc_world::{inventory::Inventory, player_profile::SKINS};
use serde::{Deserialize, Serialize};

// Keep generated identities out of the account allocator, including after a rollback.
pub(crate) const FIRST_ID: PlayerId = 1 << 48;

#[derive(Component, Clone, Serialize, Deserialize)]
pub(crate) struct Villager {
    pub home: [f32; 3],
}

#[derive(Resource, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Population {
    pub births: u64,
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
        let skin = SKINS[seed as usize % SKINS.len()];
        let spawn = PlayerSpawn {
            id,
            name: format!("{} (AI)", skin.name),
            female: skin.female,
            skin: skin.id.into(),
            token: String::new(),
            position: position.to_array(),
            inventory: Inventory::default(),
            clothing: sc_world::clothing::State::new(seed),
        };
        let mut bundle = PlayerBundle::born(spawn, self.tick(), self.seed());
        bundle.values.statistics.spawn(self.time().elapsed, false);
        let e = spawn_player_bundle(&mut self.world, bundle, false, true)?;
        self.world.entity_mut(e).insert(Villager {
            home: position.to_array(),
        });
        self.world.resource_mut::<Population>().births += 1;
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
    villagers: Query<(Entity, &Identity, &Life), With<Villager>>,
) {
    for (entity, id, life) in &villagers {
        if let BodyId::Player(id) = id.id
            && life.state.as_ref().is_some_and(|s| s.death_tick.is_some())
        {
            ids.players.remove(&id);
            spatial.0.remove(BodyId::Player(id));
            save.record(true);
            commands.entity(entity).despawn();
        }
    }
}
