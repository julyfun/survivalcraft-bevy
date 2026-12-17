//! Validated block targets advance mining on the existing player entity.
//! Terrain notifications and presentation effects follow the mining operation.
use super::{entities::*, *};

#[derive(Clone, Copy, Debug)]
pub enum Effect {
    Tap {
        value: u32,
        cell: IVec3,
        point: Vec3,
    },
    Break {
        value: u32,
        cell: IVec3,
        replacement: u32,
        tool_level: u32,
    },
}
#[derive(Resource, Default)]
pub(super) struct Target(pub Option<(PlayerId, sc_world::terrain::RayHit)>);
#[derive(Resource, Default)]
pub(super) struct Events(pub Option<Result<Option<Effect>, String>>);
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct MiningStep;
pub fn configure(app: &mut App) {
    app.init_resource::<Target>()
        .init_resource::<Events>()
        .init_schedule(MiningStep)
        .add_systems(MiningStep, mine);
}

pub(super) fn run_action(
    world: &mut World,
    player: PlayerId,
    hit: sc_world::terrain::RayHit,
    loose_enabled: bool,
) -> Result<(), String> {
    world.resource_mut::<Target>().0 = Some((player, hit));
    world.run_schedule(MiningStep);
    let effect = world
        .resource_mut::<Events>()
        .0
        .take()
        .ok_or("Mining result is missing")??;
    let Some(effect) = effect else { return Ok(()) };
    let mut fault = None;
    let (cell, value, loudness) = match effect {
        Effect::Tap { cell, value, .. } => (cell, value, 1.),
        Effect::Break {
            cell,
            value,
            replacement,
            tool_level,
        } => {
            world
                .run_system_cached_with(
                    terrain_changes::destroy_cell,
                    (cell, replacement, tool_level),
                )
                .map_err(|error| format!("Mining terrain mutation failed: {error}"))?;
            players::statistics_mut(world, player)?.blocks_dug += 1;
            if world.resource::<Rules>().survival {
                interactions::run_edit(world, player, interactions::Edit::DamageSelected)?;
            }
            terrain_changes::flush_shapes(world, loose_enabled, &mut fault);
            (cell, value, 2.)
        }
    };
    if let Err(error) = effects::publish_impact(world, value, cell.as_vec3(), loudness) {
        fault.get_or_insert(error);
    }
    world.resource_mut::<SaveRequest>().record(true);
    if let Effect::Tap { point, .. } = effect {
        let seed = world.resource::<Rules>().seed;
        match effects::publish_debris(
            world,
            seed,
            effects::Debris {
                value,
                position: point,
                strength: 0.35,
                distance_origin: point,
                radius: 16.,
            },
        ) {
            Ok(emitted) => world.resource_mut::<SaveRequest>().record(emitted),
            Err(error) => {
                fault.get_or_insert(error);
            }
        }
    }
    fault.map_or(Ok(()), Err)
}
type PlayerData = (
    &'static mut Actions,
    &'static Equipment,
    &'static CharacterValues,
    &'static Conditions,
    &'static Metabolism,
    &'static mut PlayerProjection,
);
#[derive(bevy::ecs::system::SystemParam)]
struct Context<'w> {
    target: ResMut<'w, Target>,
    events: ResMut<'w, Events>,
    identities: Res<'w, Identities>,
    terrain: Res<'w, Terrain>,
    catalog: Res<'w, Catalog>,
    profiles: Res<'w, sc_world::miner::Profiles>,
    frame: Res<'w, Frame>,
    rules: Res<'w, Rules>,
}
fn mine(context: Context, mut players: Query<PlayerData>) {
    let Context {
        mut target,
        mut events,
        identities,
        terrain,
        catalog,
        profiles,
        frame,
        rules,
    } = context;
    events.0 = Some((|| {
        let (player, hit) = target.0.take().ok_or("Mining target is missing")?;
        let entity = identities
            .players
            .get(&player)
            .ok_or("Mining player is missing")?;
        let (mut actions, equipment, values, conditions, metabolism, mut projection) = players
            .get_mut(*entity)
            .map_err(|_| "Mining player components are missing")?;
        let value = terrain.value(hit.cell);
        let id = (value & 1023) as u16;
        let Some(block) = catalog.blocks.get(&id) else {
            return Ok(None);
        };
        let tool = (equipment
            .inventory
            .item(usize::from(values.selected))
            .unwrap_or(0)
            & 1023) as u16;
        let tool_block = catalog.blocks.get(&tool);
        let power = profiles
            .all()
            .get(&tool)
            .and_then(|p| p.power.get(block.dig))
            .copied()
            .or_else(|| {
                catalog
                    .blocks
                    .get(&tool)
                    .and_then(|b| b.power.get(block.dig))
                    .copied()
            })
            .unwrap_or(0.);
        let duration = sc_world::miner::dig_time(
            block.resilience,
            power,
            conditions
                .level_factors(values, equipment, metabolism, rules.mode)
                .strength,
            !rules.survival,
            rules.mode == sc_world::world_rules::Mode::Adventure as u8,
        );
        let sufficient = profiles.sufficient(tool, values.level, !rules.survival, rules.mechanics);
        match actions.miner.dig(
            hit.cell.to_array(),
            frame.game_time,
            frame.tick,
            duration,
            sufficient,
            !rules.survival,
        ) {
            sc_world::miner::Action::None => Ok(None),
            sc_world::miner::Action::Tap => Ok(Some(Effect::Tap {
                value,
                cell: hit.cell,
                point: hit.point + (hit.adjacent - hit.cell).as_vec3() * 0.1,
            })),
            sc_world::miner::Action::Break => {
                actions.weapon.last_action = frame.game_time;
                if let Some(anchor) = &mut actions.dig_target
                    && anchor.target.cell == hit.cell.to_array()
                {
                    anchor.broken = true;
                }
                projection.0.mining = None;
                Ok(Some(Effect::Break {
                    value,
                    cell: hit.cell,
                    replacement: if id == 133 {
                        sc_electric::electricity::dig_wire(value, hit.box_index)
                    } else {
                        0
                    },
                    tool_level: tool_block.map_or(0, |b| b.tool_level),
                }))
            }
        }
    })());
}

#[cfg(test)]
#[path = "mining_tests.rs"]
mod tests;
