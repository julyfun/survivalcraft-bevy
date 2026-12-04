//! Interaction admission and inventory changes on the canonical player components.
use super::{entities::*, *};

pub struct Context {
    pub player: PlayerId,
    pub held: Option<u32>,
    pub eye: Vec3,
    pub direction: Vec3,
    pub dig: bool,
    pub use_item: bool,
    pub dig_blocked: bool,
    pub target: Option<crate::protocol::Target>,
}
pub enum Edit {
    ClearMining,
    ClearMiner,
    OpenBench([i32; 3]),
    RemoveSelected(u32),
    DamageSelected,
    ReplaceSelected { expected: u32, value: u32 },
}
pub struct Bucket {
    pub player: PlayerId,
    pub item: u32,
    pub gather: Option<crate::terrain::RayHit>,
    pub interaction: Option<crate::terrain::RayHit>,
    pub body_gather: bool,
    pub body_interaction: bool,
}
type PlayerData = (
    &'static mut Actions,
    &'static Controller,
    &'static Equipment,
    &'static CharacterValues,
    &'static Life,
    &'static mut PlayerProjection,
);
fn prepare(
    In(id): In<PlayerId>,
    identities: Res<Identities>,
    clock: Res<timeflow::WorldTime>,
    mut players: Query<PlayerData>,
) -> Result<Option<Context>, String> {
    let entity = *identities
        .players
        .get(&id)
        .ok_or("Interaction player is missing")?;
    let (mut actions, controller, equipment, values, life, mut projection) = players
        .get_mut(entity)
        .map_err(|_| "Interaction components are missing")?;
    if actions.weapon.last_action > 0.
        && clock.calendar.game_time - actions.weapon.last_action <= 0.33000001311302185
    {
        actions.miner.cell = None;
        projection.0.mining = None;
        return Ok(None);
    }
    if !controller.input.dig
        && let Some(combat) = actions.combat.as_mut()
    {
        combat.dig_blocked = false;
    }
    if life.health <= 0. || (!controller.input.dig && !controller.input.use_item) {
        projection.0.mining = None;
        return Ok(None);
    }
    Ok(Some(Context {
        player: id,
        held: equipment.inventory.item(usize::from(values.selected)),
        eye: Vec3::from_array(projection.0.position),
        direction: Quat::from_euler(bevy::math::EulerRot::YXZ, values.yaw, values.pitch, 0.)
            * Vec3::NEG_Z,
        dig: controller.input.dig,
        use_item: controller.input.use_item,
        dig_blocked: actions.combat.as_ref().is_some_and(|c| c.dig_blocked),
        target: controller.input.target.clone(),
    }))
}
fn edit(
    In((id, edit)): In<(PlayerId, Edit)>,
    identities: Res<Identities>,
    mut players: Query<(
        &mut Actions,
        &mut Equipment,
        &CharacterValues,
        &mut PlayerProjection,
    )>,
) -> Result<bool, String> {
    let entity = *identities
        .players
        .get(&id)
        .ok_or("Interaction player is missing")?;
    let (mut actions, mut equipment, values, mut projection) = players
        .get_mut(entity)
        .map_err(|_| "Interaction components are missing")?;
    let slot = usize::from(values.selected);
    Ok(match edit {
        Edit::ClearMining => {
            projection.0.mining = None;
            true
        }
        Edit::ClearMiner => {
            actions.miner.cell = None;
            true
        }
        Edit::OpenBench(cell) => {
            actions.open_bench = Some(cell);
            true
        }
        Edit::RemoveSelected(count) => equipment.inventory.remove_slot(slot, count) > 0,
        Edit::DamageSelected => {
            crate::item_damage::active(&mut equipment.inventory, slot, 1);
            true
        }
        Edit::ReplaceSelected { expected, value } => {
            crate::bucket::replace_active(&mut equipment.inventory, slot, expected, value)
        }
    })
}
fn bucket(
    In(request): In<Bucket>,
    identities: Res<Identities>,
    mut terrain: ResMut<Terrain>,
    catalog: Res<Catalog>,
    mut spread: ResMut<items::SpreadState>,
    mut players: Query<(&mut Equipment, &CharacterValues)>,
) -> Result<crate::bucket::Outcome, String> {
    let entity = *identities
        .players
        .get(&request.player)
        .ok_or("Bucket player is missing")?;
    let (mut equipment, values) = players
        .get_mut(entity)
        .map_err(|_| "Bucket components are missing")?;
    Ok(crate::bucket::apply(
        &mut terrain,
        &catalog,
        &mut spread.0,
        &mut equipment.inventory,
        crate::bucket::Request {
            slot: usize::from(values.selected),
            item: request.item,
            gather: request.gather.as_ref(),
            interaction: request.interaction.as_ref(),
            body_gather: request.body_gather,
            body_interaction: request.body_interaction,
        },
    ))
}
impl AuthorityWorld {
    pub fn prepare_interaction(&mut self, id: PlayerId) -> Result<Option<Context>, String> {
        self.world
            .run_system_cached_with(prepare, id)
            .map_err(|e| format!("Interaction admission system failed: {e}"))?
    }
    pub fn interaction_edit(&mut self, id: PlayerId, operation: Edit) -> Result<bool, String> {
        self.world
            .run_system_cached_with(edit, (id, operation))
            .map_err(|e| format!("Interaction edit system failed: {e}"))?
    }
    pub fn use_bucket(
        &mut self,
        terrain: &mut Terrain,
        catalog: &mut Catalog,
        request: Bucket,
    ) -> Result<crate::bucket::Outcome, String> {
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(catalog, &mut self.world.resource_mut::<Catalog>());
        let result = self
            .world
            .run_system_cached_with(bucket, request)
            .map_err(|e| format!("Bucket system failed: {e}"));
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(catalog, &mut self.world.resource_mut::<Catalog>());
        result?
    }
}
