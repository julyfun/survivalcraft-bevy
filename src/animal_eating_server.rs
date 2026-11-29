//! Authoritative point-item events. Registration and AI update remain separate phases.
use crate::{animal_eating, authority::Core, creature_navigation, pickables::Event};
use bevy::math::Vec3;
impl Core {
    pub(crate) fn dispatch_animal_food_events(&mut self) {
        let events = std::mem::take(&mut self.pickables.events);
        for event in events {
            for a in &mut self.creatures {
                let template = crate::chase_server::template(&a.view.model);
                let Some(profile) = animal_eating::data().profiles.get(template) else {
                    continue;
                };
                if !crate::creature_behavior::data()
                    .profiles
                    .get(template)
                    .is_some_and(|p| p.walk && p.look)
                {
                    continue;
                }
                let seed = self.config.seed ^ a.view.id as u32;
                let n = a.navigation.get_or_insert_with(|| {
                    creature_navigation::State::new(
                        seed ^ 0x50494c54,
                        seed ^ 0x4c4f434f,
                        a.view.yaw,
                    )
                });
                let eater = n
                    .eating
                    .get_or_insert_with(|| animal_eating::State::new(seed ^ 0x45415450));
                match event {
                    Event::Added {
                        id,
                        value,
                        position,
                    } => eater.added(
                        id,
                        value,
                        Vec3::from_array(position),
                        Vec3::from_array(a.body.as_ref().map_or(a.view.position, |b| b.position)),
                        profile,
                    ),
                    Event::Removed(id) => eater.removed(id),
                }
            }
        }
    }
}
