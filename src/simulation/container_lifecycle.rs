//! Changed-cell container ownership, item release and viewer invalidation.
use super::*;

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct LifecycleStep;
pub struct Change {
    pub cell: [i32; 3],
    /// Generation selected by the authoritative ordered world-write pipeline.
    pub identity: u64,
}
#[derive(Resource, Default)]
pub struct Requests(pub Vec<Change>);
#[derive(Resource, Default)]
pub struct Events {
    pub save_requested: bool,
    pub results: Vec<Result<(), String>>,
}
/// Legacy saves can temporarily hold several container kinds at one cell.
/// This index only identifies real components, in chest/table/furnace order.
#[derive(Resource, Default)]
struct Candidates(BTreeMap<[i32; 3], Vec<Entity>>);
#[cfg(test)]
pub struct Batch {
    pub change: Change,
    pub players: players::Input,
    pub stores: Vec<Store>,
}
#[cfg(test)]
pub struct Context {
    pub rules: Rules,
    pub frame: Frame,
}
#[cfg(test)]
pub struct Output {
    #[cfg(test)]
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub events: Events,
}
pub(super) fn configure(app: &mut App) {
    app.init_resource::<Requests>()
        .init_resource::<Events>()
        .init_resource::<Candidates>()
        .init_schedule(LifecycleStep)
        .add_systems(LifecycleStep, (reconcile, drops::materialize).chain());
}
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Resources<'w> {
    requests: ResMut<'w, Requests>,
    identities: ResMut<'w, Stores>,
    candidates: ResMut<'w, Candidates>,
    terrain: Res<'w, Terrain>,
    catalog: Res<'w, Catalog>,
    rules: Res<'w, Rules>,
    drops: ResMut<'w, drops::Pending>,
    events: ResMut<'w, Events>,
}
pub(super) fn reconcile(
    mut resources: Resources,
    mut stores: Query<&mut Store>,
    mut viewers: Query<&mut Actions>,
    mut commands: Commands,
) {
    *resources.events = Events::default();
    // Notifications describe the current terrain snapshot. Repeated writes to
    // one cell retain the generation created by its first notification.
    let mut seen = BTreeSet::new();
    for change in std::mem::take(&mut resources.requests.0) {
        if !seen.insert(change.cell) {
            resources.events.results.push(Ok(()));
            continue;
        }
        let result = (|| -> Result<(), String> {
            let cell = IVec3::from_array(change.cell);
            if !(0..256).contains(&cell.y) {
                return Err("Container change is outside the world".into());
            }
            let content = resources.terrain.get(cell);
            let candidates = resources
                .candidates
                .0
                .remove(&change.cell)
                .unwrap_or_else(|| {
                    resources
                        .identities
                        .0
                        .get(&change.cell)
                        .copied()
                        .into_iter()
                        .collect()
                });
            let mut removed = false;
            let mut survivor = None;
            for entity in candidates {
                let mut store = stores
                    .get_mut(entity)
                    .map_err(|_| "Changed container component is missing")?;
                if store.cell != change.cell {
                    return Err("Changed container identity has the wrong cell".into());
                }
                let keep = match &store.contents {
                    Contents::Chest(_) => content == 45,
                    Contents::Table(_) => content == 27,
                    Contents::Furnace(_) => matches!(content, 64 | 65),
                };
                if keep {
                    survivor = Some(entity);
                    continue;
                }
                if matches!(store.contents, Contents::Furnace(_)) {
                    resources.identities.1.remove(&change.cell);
                }
                let drops = match &mut store.contents {
                    Contents::Chest(c) => c.drop_all(),
                    Contents::Table(c) => c.drop_all(&resources.catalog),
                    Contents::Furnace(c) => c.drop_all(),
                };
                for (slot, velocity) in drops {
                    resources.drops.0.push(drops::Emission {
                        value: slot.value,
                        count: slot.count,
                        position: (cell.as_vec3() + Vec3::splat(0.5)).to_array(),
                        velocity,
                    });
                }
                commands.entity(entity).despawn();
                if resources.identities.0.get(&change.cell) == Some(&entity) {
                    resources.identities.0.remove(&change.cell);
                }
                removed = true;
                resources.events.save_requested = true;
            }
            if removed {
                for mut actions in &mut viewers {
                    if actions.open_bench == Some(change.cell) {
                        actions.open_bench = None;
                        actions.crossbow_drag = None;
                    }
                }
            }
            if survivor.is_none() {
                let seed = resources.rules.seed ^ (cell.x as u32).wrapping_mul(397) ^ cell.z as u32;
                let contents = match content {
                    45 => Some(Contents::Chest(crate::chest::Chest::new(
                        change.identity,
                        seed,
                    ))),
                    64 | 65 => Some(Contents::Furnace(crate::furnace::Furnace::new(
                        2,
                        change.identity,
                        seed,
                    ))),
                    _ => None,
                };
                if let Some(contents) = contents {
                    let furnace = matches!(contents, Contents::Furnace(_));
                    let mut entity = commands.spawn(Store {
                        cell: change.cell,
                        level: 1.,
                        contents,
                    });
                    if furnace {
                        entity.insert(processing::FurnaceNode);
                        resources.identities.1.insert(change.cell);
                    }
                    survivor = Some(entity.id());
                }
            }
            if let Some(entity) = survivor {
                resources.identities.0.insert(change.cell, entity);
            }
            Ok(())
        })();
        let failed = result.is_err();
        resources.events.results.push(result);
        if failed {
            break;
        }
    }
}

pub(in crate::simulation) fn reconcile_terrain_container(
    world: &mut World,
    cell: [i32; 3],
    value: u32,
    identity: u64,
) -> Result<bool, String> {
    let contents = world
        .resource::<Stores>()
        .0
        .get(&cell)
        .and_then(|&entity| world.get::<Store>(entity))
        .map(|store| &store.contents);
    let chest = matches!(contents, Some(Contents::Chest(_)));
    let table = matches!(contents, Some(Contents::Table(_)));
    let furnace = matches!(contents, Some(Contents::Furnace(_)));
    let content = value & 1023;
    let removes = (chest && content != 45)
        || (table && content != 27)
        || (furnace && !matches!(content, 64 | 65));
    let creates = (content == 45 && !chest) || (matches!(content, 64 | 65) && !furnace);
    if !removes && !creates {
        return Ok(false);
    }
    world
        .resource_mut::<Requests>()
        .0
        .push(Change { cell, identity });
    world.run_schedule(LifecycleStep);
    let events = std::mem::take(&mut *world.resource_mut::<Events>());
    for result in events.results {
        result?;
    }
    Ok(events.save_requested)
}

#[cfg(test)]
impl AuthorityWorld {
    pub fn reconcile_containers(
        &mut self,
        context: Context,
        batch: Batch,
    ) -> Result<Output, String> {
        let cell = batch.change.cell;
        if batch.stores.iter().any(|store| store.cell != cell) {
            return Err("Container lifecycle batch contains an unrelated cell".into());
        }
        if let Some(&entity) = self.world.resource::<Stores>().0.get(&cell) {
            self.world
                .resource_mut::<Candidates>()
                .0
                .entry(cell)
                .or_default()
                .push(entity);
        }
        let cohort = self.enter_players(batch.players)?;
        for store in batch.stores {
            let cell = store.cell;
            let entity = spawn_unindexed(&mut self.world, store);
            self.world
                .resource_mut::<Candidates>()
                .0
                .entry(cell)
                .or_default()
                .push(entity);
        }
        self.world.insert_resource(context.rules);
        self.world.insert_resource(context.frame);
        self.world.resource_mut::<Requests>().0 = vec![batch.change];
        self.world.run_schedule(LifecycleStep);
        let _players = self.finish_players(cohort, true)?;
        Ok(Output {
            #[cfg(test)]
            players: _players,
            events: std::mem::take(&mut *self.world.resource_mut::<Events>()),
        })
    }
}

#[cfg(test)]
#[path = "container_lifecycle_tests.rs"]
mod tests;
