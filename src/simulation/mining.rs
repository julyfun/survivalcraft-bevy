//! Validated block targets advance mining on the existing player entity.
//! Terrain notifications and presentation effects are published after this step.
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
pub(super) struct Target(pub Option<(PlayerId, crate::terrain::RayHit)>);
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
    profiles: Res<'w, crate::miner::Profiles>,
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
        let power = tool_block
            .and_then(|b| b.power.get(block.dig))
            .copied()
            .unwrap_or(0.);
        let duration = crate::miner::dig_time(
            block.resilience,
            power,
            conditions
                .level_factors(values, equipment, metabolism, rules.mode)
                .strength,
            !rules.survival,
            rules.mode == crate::world_rules::Mode::Adventure as u8,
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
            crate::miner::Action::None => Ok(None),
            crate::miner::Action::Tap => Ok(Some(Effect::Tap {
                value,
                cell: hit.cell,
                point: hit.point + (hit.adjacent - hit.cell).as_vec3() * 0.1,
            })),
            crate::miner::Action::Break => {
                actions.weapon.last_action = frame.game_time;
                projection.0.mining = None;
                Ok(Some(Effect::Break {
                    value,
                    cell: hit.cell,
                    replacement: if id == 133 {
                        crate::electricity::dig_wire(value, hit.box_index)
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
