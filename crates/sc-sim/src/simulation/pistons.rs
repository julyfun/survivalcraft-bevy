use super::*;
use sc_core::piston::{self, BLOCK_ID, HEAD_BLOCK_ID, PistonMode};
use sc_electric::electricity;
use sc_world::{block_updates::NORMALS, terrain::key};

#[derive(PartialEq, Debug)]
enum Mobility {
    Immovable,
    Movable,
    MovableEnd,
}

pub(super) fn is_blocking(value: u32) -> bool {
    sc_world::thermal::properties(value).collidable
}

fn mobility(value: u32, y: i32, face: u8) -> Mobility {
    use Mobility::*;
    let mounted = |mount| if face == mount { MovableEnd } else { Immovable };
    match value & 1023 {
        0 | 27 | 45 | 64 | 65 | 216 | HEAD_BLOCK_ID | 131 | 132 | 244 | 127 | 126 | 226 | 229 => {
            Immovable
        }
        227 => Movable,
        BLOCK_ID if piston::is_extended(value) => Immovable,
        1 if y <= 1 => Immovable,
        id if sc_world::block_updates::door(id as u16)
            || sc_electric::trapdoor::is_trapdoor(id as u16)
            || sc_world::creative::non_duplicable(value) =>
        {
            Immovable
        }
        59 | 213 | 98 | 211 => mounted(((value >> 14) & 3) as u8),
        _ if electricity::is_mounted_electric(value) => mounted(electricity::mounted_face(value)),
        _ if is_blocking(value) => Movable,
        _ => Immovable,
    }
}

fn matching_head(value: u32, face: u8) -> bool {
    value & 1023 == HEAD_BLOCK_ID && piston::head_face(value) == face
}

fn extension_length(terrain: &Terrain, base: IVec3, face: u8) -> i32 {
    let normal = NORMALS[face as usize];
    (1..=8)
        .take_while(|i| matching_head(terrain.value(base + normal * *i), face))
        .count() as i32
}

fn loaded(terrain: &Terrain, base: IVec3) -> bool {
    let center = key(base);
    (-1..=1).all(|x| (-1..=1).all(|z| terrain.chunks.contains_key(&(center + IVec2::new(x, z)))))
}

fn start_motion(
    env: &mut Environment,
    commands: &mut Commands,
    base: IVec3,
    value: u32,
    target: i32,
    length: i32,
) -> bool {
    let face = piston::face(value);
    let normal = NORMALS[face as usize];
    let Some(mode) = piston::mode(value) else {
        return false;
    };
    let settings = piston::settings(value);
    let extending = target > length;
    let limit = if extending {
        8
    } else if mode == PistonMode::Pushing {
        0
    } else {
        i32::from(settings.pull_count)
    };
    let mut blocks = vec![Block {
        offset: (normal * length).to_array(),
        value: piston::head_value(mode, face, false),
    }];
    let mut end = length;
    for i in length + 1..=length + limit {
        let offset = normal * i;
        let p = base + offset;
        let value = env.terrain.value(p);
        let mobility = mobility(value, p.y, face);
        if mobility == Mobility::Immovable {
            break;
        }
        blocks.push(Block {
            offset: offset.to_array(),
            value,
        });
        end = i;
        if mobility == Mobility::MovableEnd {
            break;
        }
    }
    if extending {
        let next = base + normal * (end + 1);
        if is_blocking(env.terrain.value(next))
            || !(0..256).contains(&(base + normal * (end + target - length)).y)
        {
            return false;
        }
    } else if mode == PistonMode::StrictPulling && end - length < limit {
        return false;
    }
    let (speed, (start, stop)) = piston::speed_params(settings.speed);
    let origin = base.as_vec3();
    let inset = normal.as_vec3() * 0.01;
    let position = if extending { origin + inset } else { origin };
    let destination = (base + normal * (target - length)).as_vec3();
    let mut set = Set {
        id: 0,
        kind: Kind::Piston {
            base: base.to_array(),
            smoothness: [start, stop],
        },
        start: position.to_array(),
        position: position.to_array(),
        target: if target == 0 {
            destination + inset
        } else {
            destination
        }
        .to_array(),
        speed,
        acceleration: 0.,
        drag: 0.,
        velocity: [0.; 3],
        blocks,
    };
    update_shaft(&mut set, base);
    if !env.start(set, commands) {
        return false;
    }
    for i in 1..=end {
        env.take_moving(base + normal * i);
    }
    env.change(base, piston::with_extended(value, true));
    env.events.save = true;
    true
}

pub(super) fn update_shaft(set: &mut Set, base: IVec3) {
    // Keep the head and payload stable while resizing the trailing shaft.
    let head = &set.blocks[0];
    let face = piston::head_face(head.value);
    let normal = NORMALS[face as usize];
    let offset = IVec3::from(head.offset);
    let travel = (Vec3::from(set.position) - base.as_vec3()).dot(normal.as_vec3());
    let count = (travel.ceil() as i32 + offset.dot(normal)).clamp(1, 8);
    let Some(mode) = piston::head_mode(head.value) else {
        return;
    };
    let shaft = piston::head_value(mode, face, true);
    let first = set.blocks.partition_point(|b| b.value != shaft);
    let size = first + count as usize - 1;
    set.blocks.truncate(size);
    while set.blocks.len() < size {
        let i = (set.blocks.len() - first + 1) as i32;
        set.blocks.push(Block {
            offset: (offset - normal * i).to_array(),
            value: shaft,
        });
    }
}

pub(super) fn stop_motion(env: &mut Environment, set: &Set, base: IVec3) {
    let origin = Vec3::from(set.position).round().as_ivec3();
    let value = env.terrain.value(base);
    let present =
        piston::valid(value) && piston::face(value) == piston::head_face(set.blocks[0].value);
    for block in &set.blocks {
        let p = origin + IVec3::from(block.offset);
        if p != base && (present || block.value & 1023 != HEAD_BLOCK_ID) {
            env.destroy(p, block.value);
        }
    }
    if present {
        let extended = extension_length(&env.terrain, base, piston::face(value)) > 0;
        env.change(base, piston::with_extended(value, extended));
    }
    env.registry.stopped.insert(base.to_array());
}

fn dispatch(
    mut env: Environment,
    mut runtime: ResMut<circuits::Runtime>,
    sets: Query<&MovingSet, Without<Retired>>,
    mut commands: Commands,
) -> Vec<IVec3> {
    let active: BTreeSet<_> = sets
        .iter()
        .filter_map(|s| match s.0.kind {
            Kind::Piston { base, .. } => Some(base),
            Kind::LooseColumn => None,
        })
        .collect();
    let mut started = Vec::new();
    runtime.piston_requests.retain(|&point, requested| {
        let base = IVec3::from(point);
        if env.registry.stopped.contains(&point)
            || active.contains(&point)
            || !loaded(&env.terrain, base)
        {
            return true;
        }
        let value = env.terrain.value(base);
        if !piston::valid(value) {
            return false;
        }
        let length = extension_length(&env.terrain, base, piston::face(value));
        let target = i32::from((*requested).min(piston::settings(value).max_extension));
        if target == length {
            return false;
        }
        if start_motion(&mut env, &mut commands, base, value, target, length) {
            started.push(base);
        }
        true
    });
    started
}

fn refresh_colliders(world: &mut World) -> Result<(), String> {
    world
        .run_system_cached(refresh)
        .map_err(|e| format!("Moving collider update failed: {e}"))
}

pub(in crate::simulation) fn run_pistons(world: &mut World, enabled: bool) -> Result<(), String> {
    let frame = world.resource::<Frame>();
    if world
        .resource::<circuits::Runtime>()
        .piston_requests
        .is_empty()
        || !sc_world::spread::periodic(frame.game_time, frame.dt, 0.125)
    {
        return Ok(());
    }
    let started = world
        .run_system_cached(dispatch)
        .map_err(|e| format!("Piston update failed: {e}"))?;
    let events = std::mem::take(&mut *world.resource_mut::<Events>());
    publish(world, enabled, events)?;
    if !started.is_empty() {
        refresh_colliders(world)?;
        let clock = world.resource::<Frame>().game_time;
        let seed = world.resource::<Rules>().seed;
        for base in started {
            let sound = effects::material_state(world, seed).fixed(
                "Audio/Piston".into(),
                1.,
                0.,
                base.as_vec3(),
                2.,
                clock,
            );
            effects::publish_material(world, sound, true)?;
        }
    }
    Ok(())
}

fn force_stop(
    In(bases): In<BTreeSet<[i32; 3]>>,
    mut env: Environment,
    frame: Res<Frame>,
    mut sets: Query<(Entity, &mut MovingSet, &Order), Without<Retired>>,
    mut commands: Commands,
) {
    for (entity, mut moving, order) in &mut sets {
        let set = &mut moving.0;
        if let Kind::Piston { base, .. } = set.kind
            && bases.contains(&base)
        {
            set.snap_stop();
            update_shaft(set, base.into());
            stop_motion(&mut env, set, base.into());
            env.retire(entity, order.0, frame.tick, &mut commands);
            env.state.revision += 1;
        }
    }
}

fn stop_bases(world: &mut World, bases: BTreeSet<[i32; 3]>) -> Result<(), String> {
    if bases.is_empty() || world.resource::<Registry>().active.is_empty() {
        return Ok(());
    }
    world
        .run_system_cached_with(force_stop, bases)
        .map_err(|e| format!("Piston stop failed: {e}"))?;
    refresh_colliders(world)?;
    world.resource_mut::<SaveRequest>().record(true);
    Ok(())
}

pub(in crate::simulation) fn stop_unloading(
    world: &mut World,
    retained: &BTreeSet<[i32; 2]>,
    enabled: bool,
) -> Result<(), String> {
    let mut bases = BTreeSet::new();
    for &entity in world.resource::<Registry>().active.values() {
        let MovingSet(set) = world
            .get::<MovingSet>(entity)
            .ok_or("Missing active moving set")?;
        if let Kind::Piston { base, .. } = set.kind {
            let (lo, hi) = set.bounds(false);
            let margin = Vec3::new(16., 0., 16.);
            if chunks((lo - margin, hi + margin)).iter().any(|k| {
                !retained.contains(&k.to_array())
                    && world.resource::<Terrain>().chunks.contains_key(k)
            }) {
                bases.insert(base);
            }
        }
    }
    if bases.is_empty() {
        return Ok(());
    }
    stop_bases(world, bases)?;
    let events = std::mem::take(&mut *world.resource_mut::<Events>());
    publish(world, enabled, events)
}

fn dismantle(
    mut terrain: ResMut<Terrain>,
    mut spread: ResMut<items::SpreadState>,
    catalog: Res<Catalog>,
) -> BTreeSet<[i32; 3]> {
    let mut bases = BTreeSet::new();
    while let Some((p, old)) = spread.0.removed_pistons.pop() {
        let face = piston::face(old);
        let Some(&normal) = NORMALS.get(face as usize) else {
            continue;
        };
        let is_base = old & 1023 == BLOCK_ID;
        if is_base {
            bases.insert(p.to_array());
        }
        for direction in [normal, -normal] {
            let mut cursor = p + direction;
            while matching_head(terrain.value(cursor), face) {
                spread.0.take_moving(&mut terrain, cursor);
                cursor += direction;
            }
            if is_base {
                break;
            }
            let value = terrain.value(cursor);
            if direction == -normal && value & 1023 == BLOCK_ID && piston::face(value) == face {
                spread.0.destroy(&mut terrain, &catalog, cursor, 0);
            }
        }
    }
    bases
}

pub(in crate::simulation) fn process_removals(world: &mut World) -> Result<(), String> {
    if world
        .resource::<items::SpreadState>()
        .0
        .removed_pistons
        .is_empty()
    {
        return Ok(());
    }
    let bases = world
        .run_system_cached(dismantle)
        .map_err(|e| format!("Piston removal failed: {e}"))?;
    stop_bases(world, bases)
}

#[cfg(test)]
#[path = "pistons_tests.rs"]
mod tests;
