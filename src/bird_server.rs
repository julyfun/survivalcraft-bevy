//! Original BirdModel phase after all authoritative bodies, independent of render FPS.
use crate::{
    authority::Core,
    bird_model::{self, Context},
    creature_model::{Rig, State, View},
};
use bevy::math::Vec3;
impl Core {
    pub(crate) fn update_bird_models(&mut self) {
        for actor in &mut self.creatures {
            let Some(profile) = crate::bird_profile::profiles().get(&actor.view.model) else {
                continue;
            };
            let Some(body) = &actor.body else { continue };
            let rotation = actor.navigation.as_ref().map_or_else(
                || crate::creature_motion::Rotation::yaw(actor.view.yaw),
                |n| n.motion.rotation,
            );
            let axes = rotation.axes();
            let forward = -axes[2];
            if let Some(navigation) = &mut actor.navigation
                && let Some(behavior) = &mut navigation.behavior
            {
                let eye = Vec3::from_array(body.position)
                    + axes[1] * (0.95 * body.profile.size[1])
                    + forward * (0.45 * body.profile.size[2]);
                behavior.update_look_at_eye(
                    eye,
                    &mut navigation.motion,
                    self.sim_dt,
                    navigation.look_at.take(),
                );
            }
            let velocity = body.velocity;
            let (min, max) = body.bounds();
            let context = Context {
                dt: self.sim_dt,
                clock_dt: self.sim_dt,
                speed: velocity[0] * forward.x + velocity[1] * forward.y + velocity[2] * forward.z,
                velocity,
                fly: actor
                    .navigation
                    .as_ref()
                    .and_then(|n| n.motion.last_fly)
                    .map(|v| v.to_array()),
                standing: body.standing.is_some(),
                immersion: body.immersion_factor,
                feed: actor.navigation.as_ref().is_some_and(|n| {
                    n.eating.as_ref().is_some_and(|s| s.feed)
                        || n.random_feed.as_ref().is_some_and(|s| s.feed)
                }),
                health: actor.view.health,
                change: actor.life.as_ref().map_or(0., |s| s.change),
                look: actor
                    .navigation
                    .as_ref()
                    .map_or([0.; 2], |n| n.motion.look.to_array()),
                angles: bird_model::angles(rotation.0),
                height: max.y - min.y,
            };
            let state = actor.model_state.get_or_insert_with(|| {
                State::new(
                    self.config.seed ^ actor.view.id as u32 ^ 0x51475044,
                    self.elapsed - 2.,
                )
            });
            let bird = state.bird.get_or_insert_with(Default::default);
            bird.update(profile, &context);
            state.view = View {
                phase: bird.phase,
                bob: bird.bob,
                death: bird.death,
                injury: bird.injury,
                rig: Some(Rig::Bird(bird.pose.clone())),
                ..View::default()
            };
            state.refresh_opacity(
                self.elapsed,
                actor.life.as_ref().and_then(|s| s.despawn_time),
            );
            actor.view.yaw = context.angles[0];
            actor.view.phase = state.view.phase;
            actor.view.pose = Some(state.view.clone());
        }
    }
}
