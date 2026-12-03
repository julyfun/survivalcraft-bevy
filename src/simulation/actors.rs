//! Continuous character simulation: decisions, bodies, animation and footsteps.
//! Native ownership crosses this boundary once; entities survive every phase inside it.
use super::{entities::*, *};
use crate::{combat, material_audio};

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ActorsStep;
pub fn configure(app: &mut App) {
    app.init_schedule(ActorsStep)
        .configure_sets(
            ActorsStep,
            (
                Phase::Brains,
                Phase::Drive,
                Phase::Spatial,
                Phase::Integrate,
                Phase::Act,
                Phase::Project,
                Phase::Contacts,
                Phase::Footsteps,
                Phase::Models,
            )
                .chain(),
        )
        .add_systems(ActorsStep, begin.before(Phase::Brains));
    for phase in [
        Phase::Drive,
        Phase::Spatial,
        Phase::Integrate,
        Phase::Act,
        Phase::Project,
        Phase::Contacts,
        Phase::Footsteps,
        Phase::Models,
    ] {
        app.configure_sets(ActorsStep, phase.run_if(healthy));
    }
}
fn healthy(events: Res<brains::Events>) -> bool {
    events.error.is_none()
}
fn begin(
    mut motion: ResMut<motion::Events>,
    mut models: ResMut<models::Events>,
    mut sounds: ResMut<footfalls::Events>,
) {
    *motion = motion::Events::default();
    *models = models::Events::default();
    *sounds = footfalls::Events::default();
}

pub struct Context<'a> {
    pub terrain: &'a mut Terrain,
    pub catalog: &'a mut Catalog,
    pub lighting: &'a mut crate::lighting::State,
    pub fluids: &'a mut Fluids,
    pub spatial: &'a mut crate::body_space::BodySpace,
    pub paths: &'a mut crate::pathfinding::Scheduler,
    pub frame: Frame,
    pub rules: Rules,
    pub sky: f32,
}
pub struct Batch {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub connected: BTreeSet<PlayerId>,
    pub creatures: Vec<crate::authority::Creature>,
    pub pickables: crate::pickables::Pickables,
    pub shared: Option<combat::Shared>,
    pub audio: Option<material_audio::State>,
    pub friendly_fire: bool,
}
pub struct Output {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub creatures: Vec<crate::authority::Creature>,
    pub pickables: crate::pickables::Pickables,
    pub shared: Option<combat::Shared>,
    pub audio: Option<material_audio::State>,
    pub events: brains::Events,
    pub motion: motion::Events,
    pub sounds: footfalls::Events,
    pub model_error: Option<String>,
}
impl AuthorityWorld {
    pub fn actors(&mut self, context: Context<'_>, batch: Batch) -> Result<Output, String> {
        for id in &batch.connected {
            if !batch.players.contains_key(id) {
                return Err(format!("Connected player {id} is missing"));
            }
        }
        let mut players = Vec::new();
        for actor in batch.players.into_values() {
            let online = batch.connected.contains(&actor.view.id);
            players.push((actor.view.id, !online && actor.body.is_none()));
            spawn_player(&mut self.world, actor, online)?;
        }
        for creature in batch.creatures {
            spawn_creature(&mut self.world, creature)?;
        }
        self.world.insert_resource(context.frame);
        self.world.insert_resource(context.rules);
        self.world.insert_resource(brains::Policy {
            enabled: true,
            sky: context.sky,
        });
        self.world.insert_resource(items::Pool(batch.pickables));
        self.world.insert_resource(strikes::State(batch.shared));
        self.world.insert_resource(strikes::Policy {
            friendly_fire: batch.friendly_fire,
        });
        self.world.insert_resource(reactions::Audio(batch.audio));
        self.world.resource_mut::<reactions::Audience>().0 = None;
        std::mem::swap(context.terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(context.catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(
            context.lighting,
            &mut self.world.resource_mut::<population::LogicalLight>().0,
        );
        std::mem::swap(
            context.spatial,
            &mut self.world.resource_mut::<SpatialIndex>().0,
        );
        std::mem::swap(
            context.paths,
            &mut self.world.resource_mut::<brains::Paths>().0,
        );
        std::mem::swap(
            context.fluids,
            &mut self.world.resource_mut::<FluidState>().0,
        );
        self.world.run_schedule(ActorsStep);
        std::mem::swap(
            context.fluids,
            &mut self.world.resource_mut::<FluidState>().0,
        );
        std::mem::swap(context.terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(context.catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(
            context.lighting,
            &mut self.world.resource_mut::<population::LogicalLight>().0,
        );
        std::mem::swap(
            context.spatial,
            &mut self.world.resource_mut::<SpatialIndex>().0,
        );
        std::mem::swap(
            context.paths,
            &mut self.world.resource_mut::<brains::Paths>().0,
        );
        let mut output_players = BTreeMap::new();
        for (id, cold) in players {
            let (mut actor, _) = take_player(&mut self.world, id)?;
            if cold {
                actor.body = None;
            }
            output_players.insert(id, actor);
        }
        let ids: Vec<_> = self
            .world
            .resource::<Identities>()
            .creatures
            .keys()
            .copied()
            .collect();
        let mut creatures = Vec::new();
        for id in ids {
            creatures.push(take_creature(&mut self.world, id)?.0);
        }
        let mut order: Vec<_> = self
            .world
            .query::<(Entity, &items::DroppedItem)>()
            .iter(&self.world)
            .map(|(e, p)| (p.order, e))
            .collect();
        order.sort_by_key(|(order, _)| *order);
        let mut pickables = std::mem::take(&mut self.world.resource_mut::<items::Pool>().0);
        for (_, entity) in order {
            let item = self
                .world
                .entity_mut(entity)
                .take::<items::DroppedItem>()
                .ok_or("Brain point item missing")?;
            pickables.items.push(item.state);
            self.world.despawn(entity);
        }
        Ok(Output {
            players: output_players,
            creatures,
            pickables,
            shared: self.world.resource_mut::<strikes::State>().0.take(),
            audio: self.world.resource_mut::<reactions::Audio>().0.take(),
            events: std::mem::take(&mut *self.world.resource_mut::<brains::Events>()),
            motion: std::mem::take(&mut *self.world.resource_mut::<motion::Events>()),
            sounds: std::mem::take(&mut *self.world.resource_mut::<footfalls::Events>()),
            model_error: self.world.resource_mut::<models::Events>().error.take(),
        })
    }
}

#[cfg(test)]
#[path = "actors_tests.rs"]
mod tests;
