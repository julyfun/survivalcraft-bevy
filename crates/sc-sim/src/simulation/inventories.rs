//! Ordered inventory transactions on canonical player and world-container components.
//! Transport adapters validate world access before submitting a container command.
pub use super::physiology::Transfer;
use super::{entities::*, *};
use sc_world::{
    crafting_table,
    inventory::Slot,
    protocol::BenchTarget,
};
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
        action: sc_world::weapon_editor::CrossbowAction,
    },
    DetachAttachment {
        slot: usize,
        expected: Slot,
        target: sc_world::protocol::DetachTarget,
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
        parameter: sc_world::electric_parameter::Parameter,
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
    Chest(sc_world::chest::Chest),
    Table(crafting_table::Table),
    Furnace(sc_world::furnace::Furnace),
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
    fn occupies(&self, content: u16) -> bool {
        match &self.contents {
            Contents::Chest(c) => c.block() == content,
            Contents::Table(_) => content == 27,
            Contents::Furnace(_) => matches!(content, 64 | 65),
        }
    }

    fn container(&mut self) -> &mut (dyn crafting_table::Container + 'static) {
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
pub(super) struct Stores(pub BTreeMap<[i32; 3], Entity>, pub BTreeSet<[i32; 3]>);

impl Stores {
    fn resolve<'a>(
        &self,
        stores: &'a mut Query<&mut Store>,
        target: &BenchTarget,
    ) -> Result<Mut<'a, Store>, &'static str> {
        let entity = self.0.get(&target.cell).ok_or(CLOSED)?;
        let store = stores
            .get_mut(*entity)
            .map_err(|_| "Container component is missing")?;
        if store.cell != target.cell || store.identity() != target.identity {
            return Err(CLOSED);
        }
        Ok(store)
    }
}

const CLOSED: &str = "Container closed, removed or out of reach";

/// Authority-only access to loaded, placed containers. Slot indices are local to the
/// container, never inventory UI addresses. Reopen retained targets on each substep.
#[derive(bevy::ecs::system::SystemParam)]
pub struct ContainerPorts<'w, 's> {
    index: Res<'w, Stores>,
    stores: Query<'w, 's, &'static mut Store>,
    terrain: Res<'w, Terrain>,
    catalog: Res<'w, Catalog>,
    save: ResMut<'w, SaveRequest>,
}

impl ContainerPorts<'_, '_> {
    pub fn target(&self, cell: [i32; 3]) -> Option<BenchTarget> {
        let store = self.stores.get(*self.index.0.get(&cell)?).ok()?;
        let identity = store.identity();
        (store.cell == cell && store.occupies(self.terrain.get(cell.into())))
            .then_some(BenchTarget { cell, identity })
    }

    pub fn open(&mut self, target: &BenchTarget) -> Option<ContainerPort<'_>> {
        let store = self.index.resolve(&mut self.stores, target).ok()?;
        if !store.occupies(self.terrain.get(target.cell.into())) {
            return None;
        }
        let inputs = match &store.contents {
            Contents::Chest(c) => c.slots.len(),
            Contents::Table(c) => c.result_index(),
            Contents::Furnace(c) => c.result_index(),
        };
        Some(ContainerPort {
            inputs,
            slots: store.len(),
            level: store.level,
            container: store.map_unchanged(Store::container),
            catalog: &self.catalog,
            save: self.save.reborrow(),
        })
    }
}

pub struct ContainerPort<'a> {
    container: Mut<'a, dyn crafting_table::Container>,
    catalog: &'a Catalog,
    save: Mut<'a, SaveRequest>,
    level: f32,
    inputs: usize,
    slots: usize,
}

impl ContainerPort<'_> {
    pub fn slot(&self, index: usize) -> Option<Slot> {
        (index < self.slots).then(|| self.container.slot(index))
    }

    /// All or nothing. Only ingredient, fuel and chest slots accept input.
    pub fn insert(&mut self, index: usize, stack: Slot) -> bool {
        if index >= self.inputs
            || stack.count == 0
            || sc_world::pickables::properties(stack.value).id == 0
        {
            return false;
        }
        let slot = self.container.slot(index);
        if (slot.count > 0 && slot.value != stack.value)
            || stack.count
                > self
                    .container
                    .capacity(index, stack.value)
                    .saturating_sub(slot.count)
        {
            return false;
        }
        let added = self
            .container
            .add(index, stack.value, stack.count, self.catalog, self.level);
        self.save.record(added);
        added
    }

    /// Crafting outputs may yield fewer items than requested to preserve whole recipes.
    pub fn extract(&mut self, index: usize, limit: u32) -> Option<Slot> {
        let slot = self.slot(index)?;
        let count = limit.min(slot.count);
        if count == 0 {
            return None;
        }
        let count = self
            .container
            .remove(index, count, self.catalog, self.level);
        self.save.record(count > 0);
        (count > 0).then_some(Slot { count, ..slot })
    }
}

pub struct Batch {
    pub requests: Vec<Request>,
    pub players: players::Input,
    pub stores: Vec<Store>,
}
pub struct Output {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub events: Events,
}
pub fn configure(app: &mut App) {
    lifecycle::configure(app);
    processing::configure(app);
    app.init_resource::<Requests>()
        .init_resource::<Events>()
        .init_resource::<Stores>()
        .init_resource::<drops::Pending>()
        .init_schedule(InventoryStep)
        .add_systems(InventoryStep, (process, drops::materialize).chain());
    #[cfg(test)]
    app.add_systems(
        AuthorityStep,
        (
            items::flush_pending,
            lifecycle::reconcile,
            process,
            drops::materialize,
        )
            .chain()
            .in_set(FixturePhase::Inventory),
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
    let cell = store.cell;
    let mut entity = world.spawn(store);
    if furnace {
        entity.insert(processing::FurnaceNode);
    }
    let id = entity.id();
    if furnace {
        world.resource_mut::<Stores>().1.insert(cell);
    }
    id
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
                    parameter,
                } => {
                    if slot >= sc_world::inventory::SLOTS
                        || inventory.slot(slot) != expected
                        || expected.count == 0
                    {
                        return Err(parameter.error("changed"));
                    }
                    let next = parameter
                        .edited_slot(expected, inventory.creative)
                        .ok_or_else(|| parameter.error("invalid"))?;
                    if next == expected {
                        return Ok(false);
                    }
                    inventory.remove_slot(slot, expected.count);
                    if !inventory.add_slot(slot, next.value, next.count) {
                        return Err(parameter.error("invalid"));
                    }
                    Ok(true)
                }
                operation @ (Operation::ActiveDrop { .. }
                | Operation::WorldDrop(_)
                | Operation::HotbarSize(_)
                | Operation::AdoptHotbar) => {
                    let mut store = if let Operation::WorldDrop(ref request) = operation {
                        request.validate()?;
                        request
                            .bench()
                            .map(|bench| context.stores.resolve(&mut stores, bench))
                            .transpose()?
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
                    if t.from >= sc_world::inventory::SLOTS
                        || t.to >= sc_world::inventory::SLOTS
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
                    let category = category.min(sc_world::creative::catalog().categories.len() - 1);
                    let page = if category != inventory.category {
                        0
                    } else {
                        page.min(sc_world::creative::pages(category).saturating_sub(1))
                    };
                    inventory.category = category;
                    inventory.page = page;
                    Ok(true)
                }
                Operation::DetachAttachment {
                    slot,
                    expected,
                    target,
                } => {
                    if actions.open_bench.is_some()
                        || slot >= sc_world::inventory::SLOTS
                        || (slot < sc_world::inventory::HOT_SLOTS
                            && slot >= usize::from(inventory.visible))
                        || expected.count == 0
                        || inventory.slot(slot) != expected
                        || (!inventory.creative && expected.count != 1)
                    {
                        return Err("Weapon inventory slot changed".into());
                    }
                    let (host_after, detached) =
                        sc_world::plugin_items::detach_attachment(expected.value)
                            .ok_or("No attachment mounted")?;
                    if inventory.capacity(slot, host_after) < 1 {
                        return Err("Weapon slot cannot accept updated item".into());
                    }
                    match target {
                        sc_world::protocol::DetachTarget::Slot { to } => {
                            let to = usize::from(to);
                            if to >= sc_world::inventory::SLOTS
                                || to == slot
                                || (to < sc_world::inventory::HOT_SLOTS
                                    && to >= usize::from(inventory.visible))
                                || inventory.slot(to).count != 0
                                || inventory.capacity(to, detached) < 1
                            {
                                return Err("Target slot unavailable for detached attachment".into());
                            }
                            inventory.remove_slot(slot, expected.count);
                            let _ = inventory.add_slot(slot, host_after, 1);
                            let _ = inventory.add_slot(to, detached, 1);
                        }
                        sc_world::protocol::DetachTarget::WorldDrop { direction } => {
                            inventory.remove_slot(slot, expected.count);
                            let _ = inventory.add_slot(slot, host_after, 1);
                            let eye = body.body.eye_with_yaw(values.yaw);
                            drops.0.push(drops::detach_drop(eye, detached, direction));
                        }
                    }
                    actions.crossbow_drag = None;
                    Ok(true)
                }
                Operation::Crossbow {
                    slot,
                    expected,
                    action,
                } => {
                    if actions.open_bench.is_some()
                        || slot >= sc_world::inventory::SLOTS
                        || expected.count == 0
                        || inventory.slot(slot) != expected
                        || (!inventory.creative && expected.count != 1)
                    {
                        return Err("Crossbow inventory slot changed".into());
                    }
                    use sc_world::weapon_editor::CrossbowAction;
                    if !matches!(action, CrossbowAction::Begin)
                        && actions.crossbow_drag != Some(slot)
                    {
                        return Err("Crossbow pull has not begun".into());
                    }
                    let value = sc_world::weapon_editor::transition(expected.value, action)?;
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
                    let (count, has_result) = if let Some(bench) = bench {
                        let mut store = context.stores.resolve(&mut stores, &bench)?;
                        if actions.open_bench != Some(bench.cell) {
                            return Err(CLOSED.into());
                        }
                        let level = store.level;
                        let has_result = !matches!(store.contents, Contents::Chest(_));
                        let count = transfer(
                            &mut crafting_table::Stores {
                                bag: inventory,
                                table: store.container(),
                                catalog: &context.catalog,
                                level,
                            },
                            &slots,
                        )?;
                        (count, has_result)
                    } else {
                        let Equipment {
                            inventory,
                            personal_crafting,
                            ..
                        } = &mut *equipment;
                        let count = transfer(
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
                        (count, true)
                    };
                    if has_result && slots.from == crafting_table::RESULT {
                        values.statistics.items_crafted += u64::from(count);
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
fn transfer(stores: &mut crafting_table::Stores<'_>, t: &Transfer) -> Result<u32, String> {
    if t.from == t.to
        || !stores.valid(t.from)
        || !stores.valid(t.to)
        || stores.slot(t.from) != t.source
        || stores.slot(t.to) != t.target
    {
        return Err("Container slots changed; refresh the container".into());
    }
    stores
        .transfer_count(t.from, t.to, t.single, t.split)
        .ok_or_else(|| "Cannot move container items".into())
}

impl AuthorityWorld {
    pub fn run_inventory(&mut self, rules: Rules, frame: Frame, requests: Vec<Request>) -> Events {
        self.world.insert_resource(rules);
        self.world.insert_resource(frame);
        self.world.resource_mut::<Requests>().0 = requests;
        self.world.run_schedule(InventoryStep);
        std::mem::take(&mut *self.world.resource_mut::<Events>())
    }
    pub fn inventory_changes(
        &mut self,
        rules: Rules,
        frame: Frame,
        batch: Batch,
    ) -> Result<Output, String> {
        let cohort = self.enter_players(batch.players)?;
        for store in batch.stores {
            spawn_store(&mut self.world, store)?;
        }
        let events = self.run_inventory(rules, frame, batch.requests);
        let players = self.finish_players(cohort, true)?;
        Ok(Output { players, events })
    }
}

#[cfg(test)]
#[path = "inventories_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "scope_tests.rs"]
pub(crate) mod scope_tests;
