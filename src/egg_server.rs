//! Server-owned entity allocation and real egg impact integration.
use crate::{
    authority::{Core, Creature},
    locomotion::{Body, BodyId},
    noise::Random,
    protocol::{CreatureView, ServerMessage},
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
        let id = self.next_creature.unwrap_or_else(|| {
            self.creatures
                .iter()
                .map(|c| c.view.id)
                .max()
                .unwrap_or(0)
                .saturating_add(1)
        });
        if id == 0 || id >= u64::MAX / 2 {
            return Err("Creature identity space exhausted".into());
        }
        self.next_creature = Some(id + 1);
        let seed = self.config.seed ^ id as u32;
        let navigation =
            crate::creature_navigation::State::new(seed ^ 0x50494c54, seed ^ 0x4c4f434f, yaw);
        let mut model = crate::quadruped::State::new(seed ^ 0x51475044, self.elapsed);
        model.spawn_duration = duration;
        self.creatures.push(Creature {
            constant_spawn: crate::natural_spawn::data()
                .defaults
                .get(template)
                .is_some_and(|p| p.constant),
            udder: None,
            navigation: Some(navigation),
            model_state: Some(model.clone()),
            loot: None,
            life: None,
            body: Some(Body {
                profile,
                position: position.to_array(),
                ..Default::default()
            }),
            home: [position.x, position.z],
            view: CreatureView {
                id,
                model: template.into(),
                position: position.to_array(),
                yaw,
                phase: 0.,
                speed: 0.,
                health: 1.,
                pose: Some(model.view),
            },
        });
        self.body_space.update(BodyId::Creature(id), position);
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
            self.creatures.len() + self.connected.len(),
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
    pub(crate) fn egg_laid(&mut self, egg: crate::lay_egg::Laid) {
        self.pickables.add(
            egg.value,
            1,
            egg.position.to_array(),
            Some(egg.velocity.to_array()),
            None,
            self.elapsed,
        );
        let audio = self.blast.material_audio.get_or_insert_with(|| {
            crate::material_audio::State::new(
                self.config.seed ^ 0x534d5049,
                self.config.seed ^ 0x534d434c,
            )
        });
        let sound = audio.fixed(
            "Audio/EggLaid".into(),
            1.,
            egg.pitch,
            egg.position,
            2.,
            self.calendar.game_time,
        );
        for &id in &self.connected {
            if let Some(a) = self.players.get(&id) {
                self.events.push((
                    id,
                    ServerMessage::MaterialSound(sound.clone().for_listeners_with_delay(
                        std::iter::once(Vec3::from_array(a.view.position)),
                        true,
                    )),
                ));
            }
        }
        self.save_requested = true;
    }
    pub(crate) fn update_unanimated_spawn_fades(&mut self) {
        for a in &mut self.creatures {
            if crate::quadruped::data()
                .profiles
                .get(&a.view.model)
                .is_some_and(|p| p.neck.is_some())
                || crate::flightless::data()
                    .profiles
                    .get(&a.view.model)
                    .is_some_and(|p| p.neck.is_some())
                || crate::fish_profile::profiles().contains_key(&a.view.model)
                || crate::bird_profile::profiles().contains_key(&a.view.model)
            {
                continue;
            }
            if let Some(s) = a.model_state.as_mut() {
                s.refresh_opacity(self.elapsed, a.life.as_ref().and_then(|l| l.despawn_time));
                a.view.pose = Some(s.view.clone());
            }
        }
    }
}
