//! Continuous character simulation: decisions, bodies, animation and footsteps.
use super::{entities::*, *};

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
                Phase::Readback,
                Phase::Contacts,
            )
                .chain(),
        )
        // Model poses and player footsteps work on independent state.
        // Their sounds still enter the shared stream in the original order.
        .configure_sets(
            ActorsStep,
            (Phase::Footsteps, Phase::Models).after(Phase::Contacts),
        )
        .add_systems(ActorsStep, begin.before(Phase::Brains));
    for phase in [
        Phase::Drive,
        Phase::Spatial,
        Phase::Integrate,
        Phase::Readback,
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

#[cfg(test)]
pub struct Context {
    pub frame: Frame,
    pub rules: Rules,
    pub sky: f32,
}
#[cfg(test)]
pub struct Batch {
    pub players: players::Input,
    pub connected: BTreeSet<PlayerId>,
    pub creatures: residents::CreatureInput,
    pub friendly_fire: bool,
}
#[cfg(test)]
pub struct Output {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub creatures: Vec<crate::authority::Creature>,
    pub events: brains::Events,
}
impl AuthorityWorld {
    #[cfg(test)]
    pub(crate) fn run_resident_actors(
        &mut self,
        rules: Rules,
        friendly_fire: bool,
    ) -> Result<(), String> {
        self.world.insert_resource(self.phase_frame());
        self.world.insert_resource(rules);
        update_resident_actors(&mut self.world, friendly_fire)
    }

    #[cfg(test)]
    pub fn actors(&mut self, context: Context, batch: Batch) -> Result<Output, String> {
        let cohort = self.enter_players(batch.players.roster(&batch.connected))?;
        for id in &batch.connected {
            if !self.world.resource::<Identities>().players.contains_key(id) {
                self.finish_players(cohort, true)?;
                return Err(format!("Connected player {id} is missing"));
            }
        }
        let (cohort, residents) =
            self.enter_creatures_with_players(cohort, batch.creatures, false)?;
        self.world.insert_resource(context.frame);
        self.world.insert_resource(context.rules);
        run_actor_schedule(&mut self.world, context.sky, batch.friendly_fire);
        let players = self.finish_players(cohort, false)?;
        let creatures = self.finish_creatures(residents, false, true)?;
        let events = collect_actor_events(&mut self.world);
        Ok(Output {
            players,
            creatures,
            events,
        })
    }
}

pub(super) fn update_resident_actors(world: &mut World, friendly_fire: bool) -> Result<(), String> {
    let identities = &world.resource::<Identities>().players;
    for id in &world.resource::<ConnectedPlayers>().0 {
        if !identities.contains_key(id) {
            return Err(format!("Connected player {id} is missing"));
        }
    }
    let clock = world.resource::<timeflow::WorldTime>();
    let sky = clock.calendar.view(clock.elapsed).sky;
    residents::set_creature_order(world, false)?;
    run_actor_schedule(world, sky, friendly_fire);
    world
        .resource_mut::<residents::Registry>()
        .0
        .sort_unstable();
    let events = collect_actor_events(world);
    world.resource_mut::<SaveRequest>().record(events.save);
    events.error.map_or(Ok(()), Err)
}

fn run_actor_schedule(world: &mut World, sky: f32, friendly_fire: bool) {
    world.insert_resource(brains::Policy { enabled: true, sky });
    world.insert_resource(strikes::Policy { friendly_fire });
    world.run_schedule(ActorsStep);
}

fn collect_actor_events(world: &mut World) -> brains::Events {
    let mut events = std::mem::take(&mut *world.resource_mut::<brains::Events>());
    let sounds = std::mem::take(&mut *world.resource_mut::<footfalls::Events>());
    let outbox = &mut world.resource_mut::<effects::Outbox>().0;
    outbox.append(&mut events.messages);
    outbox.extend(sounds.messages);
    let mut blast = world.resource_mut::<blast_runtime::Runtime>();
    blast.unsupported.append(&mut events.unsupported);
    events.save |= sounds.save;
    events.error = events
        .error
        .or(world.resource_mut::<models::Events>().error.take());
    events
}

#[cfg(test)]
#[path = "actors_tests.rs"]
mod tests;
