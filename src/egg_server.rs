//! Server-owned entity allocation and real egg impact integration.
use crate::{
    authority::Core,
    locomotion::BodyId,
    noise::Random,
    protocol::ServerMessage,
    simulation::entities::{CreatureBirth, CreatureBundle},
};
use bevy::math::Vec3;
impl Core {
    pub(crate) fn spawn_creature(
        &mut self,
        template: &str,
        position: Vec3,
        yaw: f32,
        duration: f32,
    ) -> Result<u64, String> {
        let profile = *self
            .catalog
            .bodies
            .get(template)
            .ok_or("Unknown creature body")?;
        let id = self.simulation.next_creature().unwrap_or_else(|| {
            self.simulation
                .creatures()
                .map(|c| c.view.id)
                .max()
                .unwrap_or(0)
                .saturating_add(1)
        });
        if id == 0 || id >= u64::MAX / 2 {
            return Err("Creature identity space exhausted".into());
        }
        self.simulation.set_next_creature(Some(id + 1));
        let (creature, _) = CreatureBundle::born(CreatureBirth {
            id,
            template,
            position,
            yaw,
            duration,
            seed: self.config.seed,
            age: self.simulation.time().elapsed,
            profile,
        })
        .into_legacy()?;
        self.simulation.add_creature(creature)?;
        self.simulation
            .body_space_mut()
            .update(BodyId::Creature(id), position);
        self.save_requested = true;
        Ok(id)
    }
    pub(crate) fn egg_projectile_hit(&mut self, value: u32, position: Vec3, owner: Option<u64>) {
        let mut random = self
            .blast
            .egg_random
            .clone()
            .unwrap_or_else(|| Random::new(self.config.seed ^ 0x45474753));
        let before = random.state();
        let out = crate::eggs::impact(
            &mut random,
            value,
            !self.config.survival,
            self.simulation.creature_count() + self.connected.len(),
        );
        if self.blast.egg_random.is_some() || random.state() != before {
            self.blast.egg_random = Some(random);
            self.save_requested = true;
        }
        match out {
            Ok(crate::eggs::Impact::Spawn { index, yaw }) => {
                let template = &crate::eggs::data().types[index as usize].template;
                let _ = self.spawn_creature(template, position, yaw, 0.25);
            }
            Ok(crate::eggs::Impact::TooMany) => {
                if let Some(owner) = owner.filter(|id| id & 1 == 0) {
                    let id = owner >> 1;
                    if self.connected.contains(&id) {
                        self.events.push((
                            id,
                            ServerMessage::CreatureNotice(crate::eggs::Notice::TooManyCreatures),
                        ));
                    }
                }
            }
            _ => {}
        }
    }
}
