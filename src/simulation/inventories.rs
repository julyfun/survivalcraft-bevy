//! Ordered inventory transactions on canonical player and world-container components.
//! Transport adapters validate world access before submitting a container command.
pub use super::physiology::Transfer;
use super::{entities::*, *};
use crate::{crafting_table, inventory::Slot, protocol::BenchTarget};
#[path = "inventory_drops.rs"]
pub mod drops;
#[path = "container_lifecycle.rs"]
pub mod lifecycle;
#[path = "furnace_processing.rs"]
pub mod processing;

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct InventoryStep;

pub enum Operation {
    Equip {
        slot: usize,
        item: u32,
    },
    Move(Transfer),
    CreativeMove(Transfer),
    CreativePage {
        category: usize,
        page: usize,
    },
    Crossbow {
        slot: usize,
        expected: Slot,
        action: crate::weapon_editor::CrossbowAction,
    },
    Transfer {
        bench: Option<BenchTarget>,
        slots: Transfer,
    },
    Close,
    Inspect,
    Parameter {
        slot: usize,
        expected: Slot,
        level: u8,
        kind: crate::electric_parameter::Kind,
    },
    ActiveDrop {
        slot: usize,
        expected: Slot,
    },
    WorldDrop(drops::Request),
    HotbarSize(u8),
    AdoptHotbar,
}
pub struct Request {
    pub player: PlayerId,
    pub operation: Operation,
}
#[derive(Resource, Default)]
pub struct Requests(pub Vec<Request>);
#[derive(Resource, Default)]
pub struct Events(pub Vec<Result<bool, String>>);

pub enum Contents {
    Chest(crate::chest::Chest),
    Table(crafting_table::Table),
    Furnace(crate::furnace::Furnace),
}
/// A placed container has a stable cell and generation identity. The crafting
/// level is selected by server-owned world access, never supplied by a client.
#[derive(Component)]
pub struct Store {
    pub cell: [i32; 3],
    pub level: f32,
    pub contents: Contents,
}
impl Store {
    pub fn identity(&self) -> u64 {
        match &self.contents {
            Contents::Chest(c) => c.identity,
            Contents::Table(c) => c.identity,
            Contents::Furnace(c) => c.identity,
        }
    }
    fn container(&mut self) -> &mut dyn crafting_table::Container {
        match &mut self.contents {
            Contents::Chest(c) => c,
            Contents::Table(c) => c,
            Contents::Furnace(c) => c,
        }
    }
    fn len(&self) -> usize {
        match &self.contents {
            Contents::Chest(c) => c.slots.len(),
            Contents::Table(c) => c.slots.len(),
            Contents::Furnace(c) => c.slots.len(),
        }
    }
}
#[derive(Resource, Default)]
struct Stores(BTreeMap<[i32; 3], Entity>);

pub struct Batch {
    pub requests: Vec<Request>,
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub stores: Vec<Store>,
}
pub struct Output {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub stores: Vec<Store>,
    pub events: Events,
}
pub fn configure(app: &mut App) {
    lifecycle::configure(app);
    processing::configure(app);
    app.init_resource::<Requests>()
        .init_resource::<Events>()
        .init_resource::<Stores>()
        .init_resource::<drops::Pending>()
        .init_resource::<drops::Spawned>()
        .init_schedule(InventoryStep)
        .add_systems(InventoryStep, (process, drops::materialize).chain())
        .add_systems(
            AuthorityStep,
            (
                items::flush_pending,
                lifecycle::reconcile,
                process,
                drops::materialize,
            )
                .chain()
                .in_set(Phase::Inventory),
        );
}
pub fn spawn_store(world: &mut World, store: Store) -> Result<Entity, String> {
    if world.resource::<Stores>().0.contains_key(&store.cell) {
        return Err("Container cell already exists".into());
    }
    let cell = store.cell;
    let entity = spawn_unindexed(world, store);
    world.resource_mut::<Stores>().0.insert(cell, entity);
    Ok(entity)
}
pub(super) fn spawn_unindexed(world: &mut World, store: Store) -> Entity {
    let furnace = matches!(store.contents, Contents::Furnace(_));
    let mut entity = world.spawn(store);
    if furnace {
        entity.insert(processing::FurnaceNode);
    }
    entity.id()
}
fn take_store(world: &mut World, cell: [i32; 3]) -> Result<Store, String> {
    let entity = *world
        .resource::<Stores>()
        .0
        .get(&cell)
        .ok_or("Missing container")?;
    let store = world
        .get_entity_mut(entity)
        .map_err(|_| "Container entity is missing")?
        .take::<Store>()
        .ok_or("Container component is missing")?;
    world.despawn(entity);
    world.resource_mut::<Stores>().0.remove(&cell);
    Ok(store)
}

#[derive(bevy::ecs::system::SystemParam)]
struct Context<'w> {
    identities: Res<'w, Identities>,
    stores: Res<'w, Stores>,
    rules: Res<'w, Rules>,
    catalog: Res<'w, Catalog>,
}
fn process(
    mut requests: ResMut<Requests>,
    mut events: ResMut<Events>,
    context: Context,
    mut players: Query<InventoryPlayer>,
    mut stores: Query<&mut Store>,
    mut drops: ResMut<drops::Pending>,
) {
    events.0.clear();
    drops.0.clear();
    for request in std::mem::take(&mut requests.0) {
        let result = (|| -> Result<bool, String> {
            let entity = context
                .identities
                .players
                .get(&request.player)
                .ok_or("Unknown player")?;
            let (
                mut equipment,
                mut actions,
                mut values,
                life,
                conditions,
                body,
                mut controller,
                pending,
            ) = players
                .get_mut(*entity)
                .map_err(|_| "Inventory player components are missing")?;
            if matches!(request.operation, Operation::Close) {
                actions.crossbow_drag = None;
                actions.open_bench = None;
                actions.inspecting_stats = false;
                return Ok(false);
            }
            let capacity = matches!(
                request.operation,
                Operation::HotbarSize(_) | Operation::AdoptHotbar
            );
            if !capacity {
                if life.health <= 0. {
                    return Err("Player is dead".into());
                }
                if conditions.sleep_blocked() {
                    return Err("Player input is locked during sleep".into());
                }
            }
            let inventory = &mut equipment.inventory;
            match request.operation {
                Operation::Inspect => {
                    actions.inspecting_stats = true;
                    actions.crossbow_drag = None;
                    actions.open_bench = None;
                    Ok(false)
                }
                Operation::Parameter {
                    slot,
                    expected,
                    level,
                    kind,
                } => {
                    if level > kind.maximum() {
                        return Err(kind.invalid().into());
                    }
                    if slot >= crate::inventory::SLOTS
                        || inventory.slot(slot) != expected
                        || expected.count == 0
                    {
                        return Err(kind.changed().into());
                    }
                    let next = kind
                        .edited_slot(expected, level, inventory.creative)
                        .ok_or(kind.invalid())?;
                    if next == expected {
                        return Ok(false);
                    }
                    inventory.remove_slot(slot, expected.count);
                    if !inventory.add_slot(slot, next.value, 1) {
                        return Err(kind.invalid().into());
                    }
                    Ok(true)
                }
                operation @ (Operation::ActiveDrop { .. }
                | Operation::WorldDrop(_)
                | Operation::HotbarSize(_)
                | Operation::AdoptHotbar) => {
                    let mut store = if let Operation::WorldDrop(ref request) = operation {
                        request.validate()?;
                        if let Some(bench) = request.bench() {
                            let entity = context
                                .stores
                                .0
                                .get(&bench.cell)
                                .ok_or("Container closed, removed or out of reach")?;
                            Some(
                                stores
                                    .get_mut(*entity)
                                    .map_err(|_| "Container component is missing")?,
                            )
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    drops::apply(
                        &mut drops::Player {
                            equipment: &mut equipment,
                            actions: &actions,
                            values: &mut values,
                            body: &body.body,
                            controller: &mut controller,
                            pending: pending.is_some(),
                        },
                        operation,
                        &context.rules,
                        &context.catalog,
                        store.as_deref_mut(),
                        &mut drops.0,
                    )
                }
                Operation::Equip { slot, item } => {
                    if slot >= usize::from(inventory.visible)
                        || !inventory.counts().contains_key(&item)
                    {
                        return Err("Item is not owned".into());
                    }
                    if !inventory.equip(slot, item) {
                        return Err("Cannot equip item".into());
                    }
                    Ok(false)
                }
                Operation::Move(t) => {
                    if t.from >= crate::inventory::SLOTS
                        || t.to >= crate::inventory::SLOTS
                        || t.from == t.to
                        || inventory.slot(t.from) != t.source
                        || inventory.slot(t.to) != t.target
                    {
                        return Err("Inventory changed; refresh slots".into());
                    }
                    let moved = if t.split {
                        inventory.move_items(t.from, t.to, 1)
                    } else {
                        inventory.drag(t.from, t.to, t.single)
                    };
                    if !moved {
                        return Err("Cannot move inventory items".into());
                    }
                    Ok(true)
                }
                Operation::CreativeMove(t) => {
                    if context.rules.survival || !inventory.creative || actions.open_bench.is_some()
                    {
                        return Err("Creative inventory is unavailable".into());
                    }
                    if t.from == t.to
                        || t.from >= inventory.slots_count()
                        || t.to >= inventory.slots_count()
                        || t.source.count == 0
                        || inventory.slot(t.from) != t.source
                        || inventory.slot(t.to) != t.target
                    {
                        return Err("Creative inventory slots changed".into());
                    }
                    let moved = if t.split {
                        inventory.move_items(t.from, t.to, if t.single { 1 } else { u32::MAX })
                    } else {
                        inventory.drag(t.from, t.to, t.single)
                    };
                    if !moved {
                        return Err("Cannot move creative item".into());
                    }
                    Ok(true)
                }
                Operation::CreativePage { category, page } => {
                    if context.rules.survival || actions.open_bench.is_some() {
                        return Err("Creative inventory is unavailable".into());
                    }
                    let category = category.min(crate::creative::catalog().categories.len() - 1);
                    let page = if category != inventory.category {
                        0
                    } else {
                        page.min(crate::creative::pages(category).saturating_sub(1))
                    };
                    inventory.category = category;
                    inventory.page = page;
                    Ok(true)
                }
                Operation::Crossbow {
                    slot,
                    expected,
                    action,
                } => {
                    if actions.open_bench.is_some()
                        || slot >= crate::inventory::SLOTS
                        || expected.count == 0
                        || inventory.slot(slot) != expected
                        || (!inventory.creative && expected.count != 1)
                    {
                        return Err("Crossbow inventory slot changed".into());
                    }
                    use crate::weapon_editor::CrossbowAction;
                    if !matches!(action, CrossbowAction::Begin)
                        && actions.crossbow_drag != Some(slot)
                    {
                        return Err("Crossbow pull has not begun".into());
                    }
                    let value = crate::weapon_editor::transition(expected.value, action)?;
                    actions.crossbow_drag = match action {
                        CrossbowAction::Release => None,
                        _ => Some(slot),
                    };
                    inventory.remove_slot(slot, 1);
                    if !inventory.add_slot(slot, value, 1) {
                        return Err("Cannot update crossbow".into());
                    }
                    Ok(true)
                }
                Operation::Transfer { bench, slots } => {
                    if let Some(bench) = bench {
                        let entity = context
                            .stores
                            .0
                            .get(&bench.cell)
                            .ok_or("Container closed, removed or out of reach")?;
                        let mut store = stores
                            .get_mut(*entity)
                            .map_err(|_| "Container component is missing")?;
                        if actions.open_bench != Some(bench.cell)
                            || store.cell != bench.cell
                            || store.identity() != bench.identity
                        {
                            return Err("Container closed, removed or out of reach".into());
                        }
                        let level = store.level;
                        transfer(
                            &mut crafting_table::Stores {
                                bag: inventory,
                                table: store.container(),
                                catalog: &context.catalog,
                                level,
                            },
                            &slots,
                        )?;
                    } else {
                        let Equipment {
                            inventory,
                            personal_crafting,
                            ..
                        } = &mut *equipment;
                        transfer(
                            &mut crafting_table::Stores {
                                bag: inventory,
                                table: personal_crafting,
                                catalog: &context.catalog,
                                level: values.level,
                            },
                            &slots,
                        )?;
                        actions.open_bench = None;
                        actions.crossbow_drag = None;
                    }
                    Ok(true)
                }
                Operation::Close => unreachable!("close handled before alive and sleep gates"),
            }
        })();
        events.0.push(result);
    }
}
type InventoryPlayer = (
    &'static mut Equipment,
    &'static mut Actions,
    &'static mut CharacterValues,
    &'static Life,
    &'static Conditions,
    &'static PhysicalBody,
    &'static mut Controller,
    Option<&'static BodyPending>,
);
fn transfer(stores: &mut crafting_table::Stores<'_>, t: &Transfer) -> Result<(), String> {
    if t.from == t.to
        || !stores.valid(t.from)
        || !stores.valid(t.to)
        || stores.slot(t.from) != t.source
        || stores.slot(t.to) != t.target
    {
        return Err("Container slots changed; refresh the container".into());
    }
    if !stores.transfer(t.from, t.to, t.single, t.split) {
        return Err("Cannot move container items".into());
    }
    Ok(())
}

impl AuthorityWorld {
    pub fn inventory_changes(
        &mut self,
        rules: Rules,
        frame: Frame,
        batch: Batch,
        catalog: &mut Catalog,
        pickables: &mut crate::pickables::Pickables,
    ) -> Result<Output, String> {
        let ids: Vec<_> = batch.players.keys().copied().collect();
        let cold: BTreeSet<_> = batch
            .players
            .iter()
            .filter_map(|(&id, a)| a.body.is_none().then_some(id))
            .collect();
        let mut cells = Vec::with_capacity(batch.stores.len());
        for actor in batch.players.into_values() {
            spawn_player(&mut self.world, actor, true)?;
        }
        for store in batch.stores {
            cells.push(store.cell);
            spawn_store(&mut self.world, store)?;
        }
        self.world.insert_resource(rules);
        self.world.insert_resource(frame);
        self.world.resource_mut::<Requests>().0 = batch.requests;
        std::mem::swap(catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(pickables, &mut self.world.resource_mut::<items::Pool>().0);
        self.world.run_schedule(InventoryStep);
        std::mem::swap(pickables, &mut self.world.resource_mut::<items::Pool>().0);
        std::mem::swap(catalog, &mut self.world.resource_mut::<Catalog>());
        for entity in std::mem::take(&mut self.world.resource_mut::<drops::Spawned>().0) {
            let item = self
                .world
                .get_entity_mut(entity)
                .map_err(|_| "Inventory drop entity is missing")?
                .take::<items::DroppedItem>()
                .ok_or("Inventory drop component is missing")?;
            pickables.items.push(item.state);
            self.world.despawn(entity);
        }
        let mut players = BTreeMap::new();
        for id in ids {
            let (mut actor, _) = take_player(&mut self.world, id)?;
            if cold.contains(&id) {
                actor.body = None;
            }
            players.insert(id, actor);
        }
        let stores = cells
            .into_iter()
            .map(|cell| take_store(&mut self.world, cell))
            .collect::<Result<_, _>>()?;
        Ok(Output {
            players,
            stores,
            events: std::mem::take(&mut *self.world.resource_mut::<Events>()),
        })
    }
}

#[cfg(test)]
#[path = "inventories_tests.rs"]
mod tests;
