//! Placement geometry, support and inventory consumption on player components.
//! Peer bounds are derived from resident players.
use super::{entities::*, *};
use sc_electric::piston;

#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub min: Vec3,
    pub max: Vec3,
}
pub fn player_bounds(feet: Vec3, height: f32, inset: f32) -> Bounds {
    let half = sc_world::locomotion::WIDTH / 2.;
    Bounds {
        min: feet - Vec3::new(half, 0., half) + Vec3::splat(inset),
        max: feet + Vec3::new(half, height, half) - Vec3::splat(inset),
    }
}
pub(crate) fn occupied(world: &World, min: Vec3, max: Vec3) -> bool {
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

#[derive(Clone, Debug)]
pub struct Request {
    pub hit: sc_world::terrain::RayHit,
    pub direction: Vec3,
    pub item: u32,
    pub peers: Vec<Bounds>,
}
#[derive(Clone, Copy, Debug)]
pub struct Effect {
    pub destination: IVec3,
    pub value: u32,
}
#[derive(Resource, Default)]
pub(super) struct Target(pub Option<(PlayerId, Request)>);
#[derive(Resource, Default)]
pub(super) struct Events(pub Option<Result<Option<Effect>, String>>);
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct PlacementStep;
pub fn configure(app: &mut App) {
    app.init_resource::<Target>()
        .init_resource::<Events>()
        .init_schedule(PlacementStep)
        .add_systems(PlacementStep, place);
}

pub(super) fn run_action(
    world: &mut World,
    player: PlayerId,
    request: Request,
    loose_enabled: bool,
) -> Result<bool, String> {
    let program = if sc_world::electric_parameter::program_size(request.item).is_some() {
        Some(world.resource::<circuits::Runtime>().item_program(request.item)?.to_vec())
    } else {
        None
    };
    world.resource_mut::<Target>().0 = Some((player, request));
    world.run_schedule(PlacementStep);
    let effect = world
        .resource_mut::<Events>()
        .0
        .take()
        .ok_or("Placement result is missing")??;
    let Some(effect) = effect else {
        return Ok(false);
    };
    world
        .resource_mut::<Terrain>()
        .ensure(sc_world::terrain::key(effect.destination));
    world
        .run_system_cached_with(
            terrain_changes::destroy_cell,
            (effect.destination, effect.value, 0),
        )
        .map_err(|error| format!("Placement terrain mutation failed: {error}"))?;
    if let Some(data) = program {
        let mut circuit = world.resource_mut::<circuits::Runtime>();
        let cell = effect.destination.to_array();
        if data.is_empty() {
            circuit.state.programs.remove(&cell);
        } else {
            circuit.state.programs.insert(cell, data);
        }
    }
    players::statistics_mut(world, player)?.blocks_placed += 1;
    if sc_world::block_updates::door((effect.value & 1023) as u16) {
        terrain_changes::change_terrain(world, effect.destination + IVec3::Y, effect.value);
    }
    let mut fault = None;
    terrain_changes::flush_shapes(world, loose_enabled, &mut fault);
    support::process_block_updates(world, loose_enabled, &mut fault);
    interactions::publish_place(world, player);
    fault.map_or(Ok(true), Err)
}
type PlayerData = (
    &'static mut Equipment,
    &'static CharacterValues,
    &'static PhysicalBody,
    Option<&'static BodyPending>,
);
#[derive(bevy::ecs::system::SystemParam)]
struct Context<'w> {
    target: ResMut<'w, Target>,
    events: ResMut<'w, Events>,
    identities: Res<'w, Identities>,
    terrain: Res<'w, Terrain>,
    catalog: Res<'w, Catalog>,
    rules: Res<'w, Rules>,
}
fn place(context: Context, mut players: Query<PlayerData>) {
    let Context {
        mut target,
        mut events,
        identities,
        terrain,
        catalog,
        rules,
    } = context;
    events.0 = Some((|| {
        let (player, request) = target.0.take().ok_or("Placement target is missing")?;
        let entity = identities
            .players
            .get(&player)
            .ok_or("Placement player is missing")?;
        let (mut equipment, values, body, pending) = players
            .get_mut(*entity)
            .map_err(|_| "Placement player components are missing")?;
        if rules.mode > sc_world::world_rules::Mode::Survival as u8
            && !(pending.is_none()
                && (body.body.standing.is_some()
                    || body.body.standing_body.is_some()
                    || body.body.immersion_factor > 0.01
                    || body.body.motion.ladder.is_some()))
        {
            return Ok(None);
        }
        let Request {
            hit,
            direction,
            item,
            peers,
        } = request;
        if item & 1023 == 167 && terrain.magnets.len() >= 8 {
            return Ok(None);
        }
        let (placed, merge) = if let Some(value) =
            sc_electric::logic_gates::placement(item, hit.face, direction.to_array())
                .or_else(|| {
                    sc_electric::electricity::rotatable(item).then(|| {
                        let item = if sc_world::electric_parameter::program_size(item).is_some() {
                            item & 1023
                        } else {
                            item
                        };
                        sc_electric::logic_gates::mounted_placement(item, hit.face, direction.to_array())
                    })
                })
                .or_else(|| sc_electric::wire_through::placement(item, direction.to_array()))
                .or_else(|| {
                    sc_electric::electricity::placement(item, terrain.value(hit.adjacent), hit.face)
                })
                .or_else(|| {
                    let id = item & 1023;
                    if !matches!(id, 226 | 229 | 232 | 233) {
                        return None;
                    }
                    let adjacent = terrain.value(hit.adjacent);
                    if adjacent & 1023 != 18 {
                        return Some(0);
                    }
                    let water_data = adjacent >> 14;
                    let data = if matches!(id, 226 | 229) {
                        (water_data & !0x1f00) | ((hit.face as u32 & 7) << 8)
                    } else {
                        water_data
                    };
                    Some(id | (data << 14))
                }) {
            (value, false)
        } else {
            let forward = if matches!(item & 1023, 97 | 189 | 210 | 216 | piston::BLOCK_ID) {
                interactions::eye_forward(values.yaw, values.pitch)
            } else {
                direction
            };
            sc_world::shapes::placement(
                item,
                terrain.value(hit.cell),
                hit.face,
                hit.point.y - hit.cell.y as f32,
                forward,
            )
        };
        if placed & 1023 == 0 {
            return Ok(None);
        }
        let destination = if merge { hit.cell } else { hit.adjacent };
        let door = sc_world::block_updates::door((placed & 1023) as u16);
        let above = destination + IVec3::Y;
        let placed = if door {
            if !sc_world::block_updates::door_floor(&terrain, destination)
                || terrain.get(above) != 0
                || sc_world::block_updates::door(terrain.get(destination - IVec3::Y))
            {
                return Ok(None);
            }
            let scores = [direction.z, direction.x, -direction.z, -direction.x];
            let best = scores.into_iter().fold(f32::NEG_INFINITY, f32::max);
            let facing = scores.iter().position(|&score| score == best).unwrap_or(0);
            let rotation = (facing + 2) % 4;
            let left = [IVec3::NEG_X, IVec3::Z, IVec3::X, IVec3::NEG_Z][rotation];
            let left_hinge =
                !sc_world::thermal::properties(terrain.value(destination + left)).transparent;
            (placed & 1023) | (((rotation as u32) | (u32::from(left_hinge) << 3)) << 14)
        } else {
            placed
        };
        let height = if pending.is_some() {
            sc_world::locomotion::HEIGHT
        } else {
            body.body.height()
        };
        let own = player_bounds(Vec3::from_array(body.body.position), height, 0.2);
        let overlaps = |bounds: &Bounds| {
            terrain.collidable[(placed & 1023) as usize]
                && (sc_world::shapes::intersects(placed, destination, bounds.min, bounds.max)
                    || door && sc_world::shapes::intersects(placed, above, bounds.min, bounds.max))
        };
        if !(1..sc_core::WORLD_HEIGHT).contains(&destination.y)
            || overlaps(&own)
            || peers.iter().any(overlaps)
        {
            return Ok(None);
        }
        if !catalog
            .blocks
            .get(&((item & 1023) as u16))
            .is_some_and(|block| block.placeable)
        {
            return Ok(None);
        }
        if rules.survival
            && equipment
                .inventory
                .remove_slot(usize::from(values.selected), 1)
                != 1
        {
            return Ok(None);
        }
        Ok(Some(Effect {
            destination,
            value: placed,
        }))
    })());
}

#[cfg(test)]
#[path = "placement_tests.rs"]
mod tests;
