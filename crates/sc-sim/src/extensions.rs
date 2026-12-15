//! World-local creative actions. Only transitions rebuild the replicated state.
use crate::simulation::{
    AuthorityWorld, Frame, Simulated,
    entities::{BodyPending, Conditions, PhysicalBody, PlayerProjection},
    tick,
};
use bevy::prelude::*;
use sc_world::{
    extensions::WorldOption,
    protocol::{ExtensionSnapshot, PlayerId},
    world_rules::Rules,
};

pub trait AreaEffect: Send + Sync + 'static {
    fn trigger(&mut self, player: PlayerId, position: Vec3, tick: u64) -> Result<(), String>;
    fn expire(&mut self, tick: u64) -> bool;
    fn clear(&mut self);
    fn snapshot(&self) -> Option<serde_json::Value>;
    fn thermal_delta(&self, position: Vec3, tick: u64) -> f32;
}

#[derive(Resource, Default)]
pub struct Effects {
    entries: Vec<(&'static WorldOption, Box<dyn AreaEffect>)>,
    snapshot: ExtensionSnapshot,
    revision: u64,
}

pub fn register(app: &mut App, option: &'static WorldOption, effect: impl AreaEffect) {
    if !app.world().contains_resource::<Effects>() {
        app.init_resource::<Effects>();
        tick::configure_effects(app);
    }
    let mut effects = app.world_mut().resource_mut::<Effects>();
    assert!(!effects.entries.iter().any(|(o, _)| o.id == option.id));
    effects.entries.push((option, Box::new(effect)));
}

impl Effects {
    pub fn state(&self) -> (u64, &ExtensionSnapshot) {
        (self.revision, &self.snapshot)
    }

    fn publish(&mut self) {
        self.snapshot = self
            .entries
            .iter()
            .filter_map(|(option, effect)| Some((option.id.to_owned(), effect.snapshot()?)))
            .collect();
        self.revision += 1;
    }

    pub(crate) fn active(effects: Res<Self>) -> bool {
        !effects.snapshot.is_empty()
    }

    fn target(&self, body: &PhysicalBody, conditions: &Conditions, tick: u64) -> f32 {
        let position = Vec3::from_array(body.body.position);
        conditions.vitals.target
            + self
                .entries
                .iter()
                .map(|(_, effect)| effect.thermal_delta(position, tick))
                .sum::<f32>()
    }
}

type Players<'w, 's> = Query<
    'w,
    's,
    (
        &'static PhysicalBody,
        &'static Conditions,
        &'static mut PlayerProjection,
    ),
    With<Simulated>,
>;

// Never accumulate offsets or change the saved terrain sample and body physiology.
pub(crate) fn apply_thermal(frame: Res<Frame>, effects: Res<Effects>, mut players: Players) {
    for (body, conditions, mut projection) in &mut players {
        projection.0.vitals.target = effects.target(body, conditions, frame.tick);
    }
}

pub(crate) fn expire(world: &mut World) {
    let tick = world.resource::<Frame>().tick;
    update(world, |_, effect| effect.expire(tick));
}

pub(crate) fn configure(world: &mut World, rules: Option<&Rules>) {
    update(world, |option, effect| {
        if rules.is_some_and(|r| option.enabled(&r.extensions)) {
            return false;
        }
        effect.clear();
        true
    });
}

fn update(world: &mut World, mut change: impl FnMut(&WorldOption, &mut dyn AreaEffect) -> bool) {
    let Some(mut effects) = world.get_resource_mut::<Effects>() else {
        return;
    };
    let Effects {
        entries, snapshot, ..
    } = &mut *effects;
    let mut changed = false;
    for (option, effect) in entries {
        if snapshot.contains_key(option.id) {
            changed |= change(option, effect.as_mut());
        }
    }
    if changed {
        effects.publish();
        // Also restore paused players when the last effect ends outside a substep.
        assert!(world.run_system_cached(apply_thermal).is_ok());
    }
}

impl AuthorityWorld {
    pub fn effects(&self) -> Option<&Effects> {
        self.world.get_resource()
    }

    pub(crate) fn trigger(&mut self, action: &str, player: PlayerId) -> Result<(), String> {
        let actor = self.player(player).ok_or("Missing player")?;
        if self.world.get::<BodyPending>(actor.entity).is_some() {
            return Err("Player is not spawned".into());
        }
        let position = Vec3::from_array(actor.body.as_ref().ok_or("Missing body")?.position);
        let tick = self.tick();
        let version = self
            .world_rules()
            .and_then(|rules| rules.extensions.get(action))
            .copied()
            .ok_or("Disabled action")?;
        let mut effects = self
            .world
            .get_resource_mut::<Effects>()
            .ok_or("Missing extensions")?;
        let (_, effect) = effects
            .entries
            .iter_mut()
            .find(|(option, _)| option.id == action && option.version == version)
            .ok_or("Unknown action")?;
        effect.trigger(player, position, tick)?;
        effects.publish();
        Ok(())
    }
}
