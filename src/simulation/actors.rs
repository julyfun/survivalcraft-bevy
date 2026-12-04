//! Continuous character simulation: decisions, bodies, animation and footsteps.
//! Native ownership crosses this boundary once; entities survive every phase inside it.
use super::{entities::*, *};
use crate::material_audio;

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
    pub frame: Frame,
    pub rules: Rules,
    pub sky: f32,
}
pub struct Batch {
    pub players: players::Input,
    pub connected: BTreeSet<PlayerId>,
    pub creatures: residents::CreatureInput,
    pub audio: Option<material_audio::State>,
    pub friendly_fire: bool,
}
pub struct Output {
    #[cfg(test)]
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    #[cfg(test)]
    pub creatures: Vec<crate::authority::Creature>,
    pub audio: Option<material_audio::State>,
    pub events: brains::Events,
    pub motion: motion::Events,
    pub sounds: footfalls::Events,
    pub model_error: Option<String>,
}
impl AuthorityWorld {
    pub fn actors(&mut self, context: Context<'_>, batch: Batch) -> Result<Output, String> {
        let cohort = self.enter_players(batch.players.roster(&batch.connected))?;
        for id in &batch.connected {
            if !self.world.resource::<Identities>().players.contains_key(id) {
                self.finish_players(cohort, true, false)?;
                return Err(format!("Connected player {id} is missing"));
            }
        }
        let (cohort, residents) =
            self.enter_creatures_with_players(cohort, batch.creatures, false)?;
        self.world.insert_resource(context.frame);
        self.world.insert_resource(context.rules);
        self.world.insert_resource(brains::Policy {
            enabled: true,
            sky: context.sky,
        });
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
        self.world.run_schedule(ActorsStep);
        std::mem::swap(context.terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(context.catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(
            context.lighting,
            &mut self.world.resource_mut::<population::LogicalLight>().0,
        );
        let _players = self.finish_players(cohort, false, false)?;
        let _creatures = self.finish_creatures(residents, false, true)?;
        Ok(Output {
            #[cfg(test)]
            players: _players,
            #[cfg(test)]
            creatures: _creatures,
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
