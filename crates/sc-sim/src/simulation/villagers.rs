//! Server-driven characters use the same bodies, inventories and actions as humans.
mod combat;
use super::{entities::*, *};
pub(super) use combat::drive;
use sc_core::noise::{Random, hash};
use sc_world::{
    generation::settlement::{self, House},
    inventory::{Inventory, Slot},
    item_processing,
    locomotion::EYE,
    player_profile::SKINS,
    plugin_items,
    terrain::key,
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
#[require(InfiniteAmmo, UnbreakableTools, combat::Brain)]
pub(crate) struct Villager {
    home: [f32; 3],
    outward: [i32; 2],
}

#[derive(Resource, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Population {
    pub births: u64,
    pub members: BTreeMap<PlayerId, FactionId>,
    towns: Vec<Town>,
    #[serde(skip)]
    alerts: Vec<combat::Alert>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Town {
    center: [i32; 2],
    faction: FactionId,
    settled: BTreeSet<[i32; 3]>,
    next_birth: f64,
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
            self.world.entity_mut(entity).insert(resident);
        }
        Ok(())
    }

    pub(crate) fn spawn_villager(&mut self, position: Vec3) -> Result<PlayerId, String> {
        let seed = self.seed()
            ^ (self.world.resource::<Population>().births as u32).wrapping_mul(0x9e37_79b9);
        spawn(
            &mut self.world,
            Villager {
                home: position.to_array(),
                outward: [0, 0],
            },
            FactionId(0),
            seed,
            seed & 1 == 0,
        )
    }
}

fn spawn(
    world: &mut World,
    resident: Villager,
    faction: FactionId,
    seed: u32,
    female: bool,
) -> Result<PlayerId, String> {
    let serial = world.resource::<Population>().births;
    let id = FIRST_ID
        .checked_add(serial)
        .filter(|&id| id < 2 * FIRST_ID)
        .ok_or("Character identity exhausted")?;
    let mut rng = Random::new(seed);
    let mut skins: Vec<_> = SKINS.iter().filter(|s| s.female == female).collect();
    let first = rng.range(0, skins.len() as i32 - 1) as usize;
    skins.rotate_left(first);
    let used: Vec<_> = world
        .resource::<Population>()
        .members
        .iter()
        .filter(|&(_, team)| *team == faction)
        .filter_map(|(&id, _)| players::read(world, id).map(|p| p.view.skin))
        .collect();
    let skin = skins
        .into_iter()
        .min_by_key(|s| used.iter().filter(|&&id| id == s.id).count())
        .ok_or("No matching character skin")?;
    let inventory = loadout(&mut rng, world.resource::<Catalog>())?;
    let level = world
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
        position: resident.home,
        inventory,
        clothing: outfit(seed, &mut rng),
    };
    let mut bundle = PlayerBundle::born(
        spawn,
        world.resource::<Frame>().tick,
        world.resource::<Terrain>().seed,
    );
    bundle.values.level = level as f32;
    bundle
        .values
        .statistics
        .spawn(world.resource::<Frame>().age, false);
    let e = spawn_player_bundle(world, bundle, false, faction == FactionId(0))?;
    world.entity_mut(e).insert(resident);
    let mut population = world.resource_mut::<Population>();
    population.births += 1;
    population.members.insert(id, faction);
    world.resource_mut::<SaveRequest>().record(true);
    Ok(id)
}

fn house_seed(seed: u32, house: House) -> u32 {
    hash(seed ^ hash(house.door.x as u32) ^ hash(house.door.z as u32).rotate_left(13))
}

fn housing(terrain: &Terrain, house: House) -> Option<Villager> {
    let floor = house.at(0, 0, 1);
    let ground = terrain.loaded_value(floor)? & 1023;
    if !terrain.collidable[ground as usize] || matches!(ground, 0 | 18 | 92) {
        return None;
    }
    let eye = floor.as_vec3() + Vec3::new(0.5, 1.125 + EYE, 0.5);
    (!super::spawn::blocked(eye, terrain)).then_some(Villager {
        home: eye.to_array(),
        outward: (-house.forward).to_array(),
    })
}

fn occupied(world: &World, resident: &Villager) -> bool {
    let (min, max) = sc_world::locomotion::Body::from_eye(Vec3::from_array(resident.home)).bounds();
    let ids = world.resource::<Identities>();
    ids.players
        .values()
        .chain(ids.creatures.values())
        .filter(|&&e| world.get::<Simulated>(e).is_some() || world.get::<Villager>(e).is_some())
        .filter_map(|&e| world.get::<PhysicalBody>(e))
        .any(|body| {
            let (lo, hi) = body.body.bounds();
            min.cmplt(hi).all() && max.cmpgt(lo).all()
        })
}

fn settle(world: &mut World, center: IVec2, mut homes: Vec<House>) -> Result<(), String> {
    let seed = world.resource::<Terrain>().seed;
    let now = world.resource::<Frame>().age;
    homes.sort_by_key(|&h| house_seed(seed, h));
    let count = (homes.len() * 21 + 50) / 100;
    let count = count.clamp(if homes.len() >= 6 { 2 } else { 0 }, 20);
    let mut population = world.resource_mut::<Population>();
    let index = population
        .towns
        .iter()
        .position(|s| s.center == center.to_array())
        .unwrap_or_else(|| {
            let index = population.towns.len();
            population.towns.push(Town {
                center: center.to_array(),
                faction: FactionId(index as u64 + 1),
                settled: default(),
                next_birth: now + 480. + f64::from(hash(seed ^ center.x as u32) % 421),
            });
            index
        });
    let faction = population.towns[index].faction;
    for (rank, &house) in homes.iter().take(count).enumerate() {
        let door = house.door.to_array();
        if world.resource::<Population>().towns[index]
            .settled
            .contains(&door)
        {
            continue;
        }
        let Some(position) = housing(world.resource::<Terrain>(), house) else {
            continue;
        };
        if !habitable(world.resource::<Terrain>(), house) || occupied(world, &position) {
            continue;
        }
        let roll = house_seed(seed, house);
        let female = if rank < 2 {
            (rank == 0) == (seed & 1 == 0)
        } else {
            hash(roll) & 1 == 0
        };
        spawn(world, position, faction, roll, female)?;
        world.resource_mut::<Population>().towns[index]
            .settled
            .insert(door);
    }
    grow(world, index, &homes, now)
}

fn habitable(terrain: &Terrain, house: House) -> bool {
    let solid = |p| {
        terrain
            .loaded_value(p)
            .is_some_and(|v| v & 1023 != 0 && terrain.collidable[(v & 1023) as usize])
    };
    let middle = house.depth / 2;
    let wall = house.half_width;
    // Sample the floor, three walls and both roof slopes. Repairs can use other materials.
    solid(house.at(0, 0, middle))
        && solid(house.at(0, 1, house.depth))
        && [-1, 1].into_iter().all(|side| {
            solid(house.at(side * wall, 1, middle))
                && (house.eave..=house.eave + wall + 1).any(|y| solid(house.at(side, y, middle)))
        })
        && terrain
            .loaded_value(house.at(0, 1, 0))
            .is_some_and(|v| v & 1023 == 0)
}

fn grow(world: &mut World, index: usize, homes: &[House], now: f64) -> Result<(), String> {
    let mut population = world.resource_mut::<Population>();
    let town = &mut population.towns[index];
    if now < town.next_birth {
        return Ok(());
    }
    town.next_birth = now + 30.;
    let faction = town.faction;
    let mut people = world.query::<(
        &Identity,
        &Villager,
        &PhysicalBody,
        &Life,
        &CharacterValues,
        Has<Simulated>,
    )>();
    let population = world.resource::<Population>();
    let residents: Vec<_> = people
        .iter(world)
        .filter_map(|(identity, bot, body, life, values, active)| {
            let BodyId::Player(id) = identity.id else {
                return None;
            };
            (life.health > 0. && population.members.get(&id) == Some(&faction)).then_some((
                bot.home,
                Vec3::from_array(body.body.position),
                values.female,
                active,
            ))
        })
        .collect();
    if !residents.iter().any(|(_, a, female, active)| {
        *active
            && *female
            && residents
                .iter()
                .any(|(_, b, f, awake)| *awake && !f && a.distance_squared(*b) < 40. * 40.)
    }) {
        return Ok(());
    }
    let terrain = world.resource::<Terrain>();
    // Unloaded buildings cannot justify a birth. Existing residents keep their homes.
    let available: Vec<_> = homes
        .iter()
        .copied()
        .filter(|&h| habitable(terrain, h))
        .filter_map(|h| housing(terrain, h))
        .collect();
    if residents.len() >= available.len().div_ceil(2).min(20) {
        return Ok(());
    }
    let Some(position) = available
        .into_iter()
        .find(|p| residents.iter().all(|(home, ..)| *home != p.home) && !occupied(world, p))
    else {
        return Ok(());
    };
    let seed = hash(terrain.seed ^ population.births as u32);
    spawn(world, position, faction, seed, seed & 1 == 0)?;
    world.resource_mut::<Population>().towns[index].next_birth = now + 480. + f64::from(seed % 421);
    Ok(())
}

fn viewers(world: &World) -> Vec<Vec3> {
    world
        .resource::<ConnectedPlayers>()
        .0
        .iter()
        .filter_map(|&id| players::read(world, id).map(|p| Vec3::from_array(p.view.position)))
        .collect()
}

pub(super) fn update(world: &mut World, generate: bool) -> Result<(), String> {
    if !generate || world.resource::<Frame>().tick % 20 != 1 {
        return Ok(());
    }
    let viewers = viewers(world);
    let mut visited = BTreeSet::new();
    for pos in viewers {
        let k = key(pos.floor().as_ivec3());
        for x in [-4, 0, 4] {
            for z in [-4, 0, 4] {
                let sample = k + IVec2::new(x, z);
                let terrain = world.resource::<Terrain>();
                if terrain.chunks.contains_key(&sample)
                    && let Some((center, houses)) = settlement::housing(terrain, sample)
                    && visited.insert(center.to_array())
                {
                    settle(world, center, houses)?;
                }
            }
        }
    }
    Ok(())
}

pub(super) fn activate(world: &mut World) {
    let viewers = viewers(world);
    let mut residents = world.query_filtered::<(Entity, &Identity, &PhysicalBody, &Life, Has<Simulated>), With<Villager>>();
    let terrain = world.resource::<Terrain>();
    let changes: Vec<_> = residents
        .iter(world)
        .filter_map(|(e, id, body, life, active)| {
            let pos = Vec3::from_array(body.body.position);
            let nearby = life.health > 0.
                && viewers.iter().any(|p| p.distance_squared(pos) <= 96. * 96.)
                && [-1., 1.].into_iter().all(|x| {
                    [-1., 1.].into_iter().all(|z| {
                        terrain
                            .chunks
                            .contains_key(&key((pos + Vec3::new(x, 0., z)).floor().as_ivec3()))
                    })
                });
            (nearby != active).then_some((e, id.id, nearby))
        })
        .collect();
    for (e, id, nearby) in changes {
        if nearby {
            world.entity_mut(e).insert(Simulated);
        } else {
            world.entity_mut(e).remove::<Simulated>();
            world.resource_mut::<SpatialIndex>().0.remove(id);
        }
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

#[cfg(test)]
fn load_house(terrain: &mut Terrain, h: House) {
    for x in [-h.half_width, h.half_width] {
        for z in [0, h.depth] {
            terrain.ensure(key(h.at(x, 0, z)));
        }
    }
}

#[test]
fn settlement_once_across_chunk_loads_and_reload() {
    let mut sim = AuthorityWorld::new().unwrap();
    let mut terrain = Terrain::new(42, false);
    terrain.configure_blocks(sim.catalog());
    let (center, homes) = settlement::housing(&terrain, IVec2::new(33, 71)).unwrap();
    assert_eq!(homes.len(), 38);
    for h in homes.iter().filter(|h| h.door.x <= center.x) {
        load_house(&mut terrain, *h);
    }
    sim.set_terrain(terrain);
    settle(&mut sim.world, center, homes.clone()).unwrap();
    let first = sim.saved_villagers();
    assert!((1..8).contains(&first.len()));

    let people = sim.saved_players();
    let state = serde_json::to_vec(sim.world.resource::<Population>()).unwrap();
    sim.restore_players(people).unwrap();
    sim.world
        .insert_resource(serde_json::from_slice::<Population>(&state).unwrap());
    sim.restore_villagers(first).unwrap();
    for h in homes.iter().rev() {
        load_house(&mut sim.world.resource_mut::<Terrain>(), *h);
    }
    settle(&mut sim.world, center, homes.clone()).unwrap();
    settle(&mut sim.world, center, homes).unwrap();
    let female = sim.players().filter(|p| p.view.female).count();
    assert!((1..8).contains(&female));
    assert_eq!(sim.saved_villagers().len(), 8);
    assert_eq!(players::active(&sim.world).count(), 0);
}

#[test]
fn growth_requires_housing_a_nearby_pair_and_peace() {
    let mut sim = AuthorityWorld::new().unwrap();
    let mut terrain = Terrain::new(42, false);
    terrain.configure_blocks(sim.catalog());
    let (center, homes) = settlement::housing(&terrain, IVec2::new(33, 71)).unwrap();
    for &h in &homes {
        load_house(&mut terrain, h);
        assert!(habitable(&terrain, h), "{h:?}");
    }
    let h = homes[0];
    for y in h.eave..=h.eave + h.half_width + 1 {
        terrain.edit(h.at(1, y, h.depth / 2), 0);
    }
    assert!(!habitable(&terrain, h));
    sim.set_terrain(terrain);
    settle(&mut sim.world, center, homes.clone()).unwrap();
    let count = sim.saved_villagers().len();
    assert!(occupied(&sim.world, &sim.saved_villagers()[&FIRST_ID]));
    grow(&mut sim.world, 0, &homes, 1000.).unwrap();
    assert_eq!(sim.saved_villagers().len(), count);
    let ids: Vec<_> = sim.players().map(|p| p.entity).collect();
    for (i, &e) in ids.iter().enumerate() {
        sim.world.entity_mut(e).insert(Simulated);
        sim.world.get_mut::<CharacterValues>(e).unwrap().female = i == 0;
        sim.world.get_mut::<PhysicalBody>(e).unwrap().body.position = [536. + i as f32, 75., 1144.];
    }
    sim.world
        .resource_mut::<Population>()
        .attacked(FIRST_ID, BodyId::Player(1), Vec3::ZERO, 1030.);
    grow(&mut sim.world, 0, &homes, 1100.).unwrap();
    assert_eq!(sim.saved_villagers().len(), count);
    grow(&mut sim.world, 0, &homes[..10], 1200.).unwrap();
    assert_eq!(sim.saved_villagers().len(), count);
    grow(&mut sim.world, 0, &homes, 1300.).unwrap();
    grow(&mut sim.world, 0, &homes, 1301.).unwrap();
    assert_eq!(sim.saved_villagers().len(), count + 1);
}

#[test]
fn village_snapshot_and_deaths_survive_reopening_the_world() {
    use crate::authority::{Config, Core};
    use sc_world::protocol::ServerMessage;
    let dir = tempfile::tempdir().unwrap();
    let open = || {
        Core::open(
            Config {
                seed: 42,
                flat: false,
                survival: true,
                natural_spawning: true,
                save: dir.path().join("world.json"),
                source: None,
            },
            Catalog::load(std::path::Path::new("assets")).unwrap(),
        )
        .unwrap()
    };
    let mut core = open();
    let (id, token) = core.join("Visitor".into(), None).unwrap();
    let load = |core: &mut Core| {
        let tick = core.tick().next_multiple_of(20);
        core.configure_player(id, |p| {
            p.view.position = [536.5, 95., 1144.5];
            p.body = None;
            p.input.active = true;
            p.last_input = tick;
        });
        let terrain = core.simulation.terrain_mut();
        for x in 29..=37 {
            for z in 67..=75 {
                terrain.ensure(IVec2::new(x, z));
            }
        }
        core.simulation.set_tick(tick);
        core.step();
        core.step();
        assert!(
            core.simulation_error.is_none(),
            "{:?}",
            core.simulation_error
        );
        let ServerMessage::Snapshot { others, .. } = core.snapshot(id) else {
            panic!()
        };
        assert_eq!(core.characters().len(), 1);
        assert_eq!(
            others
                .iter()
                .map(|p| &p.name)
                .collect::<BTreeSet<_>>()
                .len(),
            others.len()
        );
        others.into_iter().map(|o| o.id).collect::<Vec<_>>()
    };
    let mut before = load(&mut core);
    assert_eq!(before.len(), 8);
    let dead = before.remove(0);
    assert!(core.delete_character_by_id(dead).is_err());
    strikes::apply(
        &mut core.simulation.world,
        strikes::Request {
            target: BodyId::Player(dead),
            source: None,
            power: 10_000.,
            direction: Vec3::Z,
            melee: false,
            experience: false,
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(core.player(dead).unwrap().view.health, 0.);
    core.step();
    assert!(core.player(dead).is_none());
    core.save().unwrap();
    drop(core);
    let mut core = open();
    core.join("Visitor".into(), Some(&token)).unwrap();
    assert_eq!(load(&mut core), before);
}
