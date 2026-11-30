//! Fish CreatureModels phase, after all bodies; hit moments feed the next brain phase.
use crate::{
    authority::Core,
    creature_model::{Rig, State, View},
    fish_model::Context,
};
use bevy::math::Vec3;
impl Core {
    pub(crate) fn update_fish_models(&mut self) {
        for actor in &mut self.creatures {
            let Some(profile) = crate::fish_profile::profiles().get(&actor.view.model) else {
                continue;
            };
            let Some(body) = actor.body.as_ref() else {
                continue;
            };
            if let Some(navigation) = actor.navigation.as_mut()
                && let Some(behavior) = navigation.behavior.as_mut()
            {
                let axes = navigation.motion.rotation.axes();
                let eye = crate::fish_model::eye(
                    Vec3::from_array(body.position),
                    axes[1],
                    -axes[2],
                    body.profile.size,
                );
                behavior.update_look_at_eye(
                    eye,
                    &mut navigation.motion,
                    self.sim_dt,
                    navigation.look_at.take(),
                );
            }
            let context = Context {
                dt: self.sim_dt,
                swim: actor
                    .navigation
                    .as_ref()
                    .and_then(|n| n.motion.last_swim)
                    .map(|v| v.to_array()),
                turn: actor
                    .navigation
                    .as_ref()
                    .map_or(0., |n| n.motion.last_turn.x),
                bend: None,
                // Existing brains have no FishModel Bend/Dig orders yet.
                dig: 0.,
                attack: actor.navigation.as_ref().is_some_and(|n| n.attack_order),
                feed: actor.navigation.as_ref().is_some_and(|n| {
                    n.eating.as_ref().is_some_and(|s| s.feed)
                        || n.random_feed.as_ref().is_some_and(|s| s.feed)
                }),
                health: actor.view.health,
                change: actor.life.as_ref().map_or(0., |s| s.change),
                ice: body.embedded_in_ice(),
            };
            let state = actor.model_state.get_or_insert_with(|| {
                State::new(
                    self.config.seed ^ actor.view.id as u32 ^ 0x51475044,
                    self.elapsed - 2.,
                )
            });
            let fish = state.fish.get_or_insert_with(Default::default);
            let (min, max) = body.bounds();
            fish.update(profile, &context, max.y - min.y);
            state.hit = fish.hit;
            state.view = View {
                phase: fish.phase,
                death: fish.death,
                injury: fish.injury,
                rig: Some(Rig::Fish(fish.pose.clone())),
                ..View::default()
            };
            state.refresh_opacity(
                self.elapsed,
                actor.life.as_ref().and_then(|s| s.despawn_time),
            );
            actor.view.phase = state.view.phase;
            actor.view.pose = Some(state.view.clone());
        }
    }
}
