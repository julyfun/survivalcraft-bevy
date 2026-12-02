//! Authority adapters for body-panel processing and disease. Both transports
//! use these methods; camera pixels, text catalogs and device input stay outside.
use crate::{
    authority::Core,
    inventory::Slot,
    protocol::{HZ, ServerMessage},
    sickness::{self, Effect},
};
use bevy::math::Vec3;
impl Core {
    pub(crate) fn physiology_sound(
        &mut self,
        directory: &str,
        pitch: f32,
        position: [f32; 3],
        minimum: f32,
    ) {
        let paths =
            crate::feeding_audio::paths(directory).expect("registered physiology sound directory");
        let audio = self.blast.material_audio.get_or_insert_with(|| {
            crate::material_audio::State::new(
                self.config.seed ^ 0x534d5049,
                self.config.seed ^ 0x534d434c,
            )
        });
        if let Some(sound) = audio.select_paths(
            paths,
            1.,
            pitch,
            Vec3::from_array(position),
            minimum,
            self.calendar.game_time,
        ) {
            for &id in &self.connected {
                if let Some(actor) = self.players.get(&id) {
                    self.events.push((
                        id,
                        ServerMessage::MaterialSound(sound.for_listeners_with_delay(
                            std::iter::once(Vec3::from_array(actor.view.position)),
                            false,
                        )),
                    ));
                }
            }
            self.save_requested = true;
        }
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "existing observed-slot clothing intent envelope"
    )]
    pub(crate) fn clothing_move(
        &mut self,
        id: u64,
        from: u8,
        to: u8,
        source: Slot,
        target: Slot,
        single: bool,
        split: bool,
    ) -> Result<(), String> {
        let dt = self.sim_dt;
        let mode = self.mode() as u8;
        let mechanics = self.mechanics();
        let actor = self.players.get_mut(&id).ok_or("Unknown player")?;
        if actor.open_bench.is_some() {
            return Err("Close the container before changing clothes".into());
        }
        let (from, to) = (usize::from(from), usize::from(to));
        if [from, to]
            .iter()
            .any(|&i| i < 10 && i >= usize::from(actor.view.inventory.visible))
        {
            return Err("Inventory slot hidden".into());
        }
        let feeding = !split
            && from < 26
            && (crate::clothing::FIRST..crate::clothing::FIRST + 4).contains(&to)
            && crate::food::properties(source.value).is_some_and(|p| p.nutrition > 0.);
        if !feeding {
            return self
                .run_gear(crate::simulation::physiology::Request {
                    player: id,
                    operation: crate::simulation::physiology::Operation::Transfer(
                        crate::simulation::physiology::Transfer {
                            from,
                            to,
                            source,
                            target,
                            single,
                            split,
                        },
                    ),
                })
                .map(|_| {
                    self.save_requested = true;
                });
        }
        if source.count == 0
            || actor.view.inventory.slot(from) != source
            || actor
                .clothing
                .as_ref()
                .unwrap()
                .slot(to - crate::clothing::FIRST)
                != target
        {
            return Err("Food source or clothing slot changed".into());
        }
        let density = actor.clothing.as_ref().unwrap().density;
        let metabolism = actor.metabolism.get_or_insert_with(|| {
            crate::metabolism::State::new(
                actor.view.food,
                self.config.seed ^ id as u32 ^ 0x56495441,
                density,
            )
        });
        let disease = actor.sickness.get_or_insert_with(Default::default);
        let offered = if single {
            source.count.min(1)
        } else {
            source.count
        };
        let removed = actor.view.inventory.remove_slot(from, offered.min(1));
        let (returned, outcome) = crate::food::process(
            metabolism,
            &mut actor.view.food,
            source.value,
            offered,
            removed,
            disease.sick(),
        );
        if returned.count > 0 {
            let n = returned
                .count
                .min(actor.view.inventory.capacity(from, returned.value));
            actor.view.inventory.add_slot(from, returned.value, n);
        }
        if outcome.accepted {
            actor.food_statistics.eaten = actor.food_statistics.eaten.wrapping_add(1);
        }
        let context = sickness::Context {
            time: self.calendar.game_time,
            clock: self.tick as f64 / HZ,
            dt,
            mode,
            mechanics,
            health: actor.view.health,
            sleeping: actor.sleep.as_ref().is_some_and(|s| s.sleeping()),
            pitch: actor.view.pitch,
        };
        let mut effects = Vec::new();
        if outcome.nausea {
            effects.extend(disease.nausea(&context, &mut actor.food_statistics));
        }
        if outcome.start_sickness {
            disease.start(&mut actor.food_statistics);
        }
        let position = actor.body.as_ref().map_or(
            (Vec3::from_array(actor.view.position) - Vec3::Y * crate::locomotion::EYE).to_array(),
            |b| b.position,
        );
        if let Some(pitch) = outcome.pitch {
            self.physiology_sound("Audio/Creatures/HumanEat", pitch, position, 2.);
        }
        if let Some(reason) = outcome.notice {
            self.events.push((
                id,
                ServerMessage::PhysiologyNotice(sickness::Notice::Food(reason)),
            ));
        }
        self.sickness_effects(id, effects);
        self.save_requested = true;
        Ok(())
    }
    fn sickness_effects(&mut self, id: u64, effects: Vec<Effect>) {
        let actor = self.players.get_mut(&id).unwrap();
        let position = actor.body.as_ref().map_or(
            (Vec3::from_array(actor.view.position) - Vec3::Y * crate::locomotion::EYE).to_array(),
            |b| b.position,
        );
        let mut sounds = Vec::new();
        let mut noise = false;
        for e in effects {
            match e {
                Effect::Moan | Effect::PukeSound => {
                    let voice = actor
                        .vital_sounds
                        .get_or_insert_with(|| (-1000., crate::noise::Random::new(id as u32)));
                    if let Some(pitch) = actor.sickness.as_mut().unwrap().voice_pitch(
                        e,
                        self.calendar.game_time,
                        voice,
                    ) {
                        sounds.push((
                            if e == Effect::Moan {
                                "Audio/Creatures/MaleMoan"
                            } else {
                                "Audio/Creatures/MalePuke"
                            },
                            pitch,
                        ));
                    }
                }
                Effect::Noise => noise = true,
                Effect::Injury(amount) => actor.life.get_or_insert_with(Default::default).injure(
                    &mut actor.view.health,
                    amount,
                    !self.config.survival,
                    false,
                    "Sickness",
                ),
                Effect::Notice => self.events.push((
                    id,
                    ServerMessage::PhysiologyNotice(sickness::Notice::Nausea),
                )),
            }
        }
        for (directory, pitch) in sounds {
            self.physiology_sound(directory, pitch, position, 4.);
        }
        if noise {
            self.make_noise(
                Some(crate::locomotion::BodyId::Player(id)),
                Vec3::from_array(position),
                0.25,
                10.,
            );
        }
    }
    pub(crate) fn update_sickness(&mut self) {
        let dt = self.sim_dt;
        let time = self.calendar.game_time;
        let clock = self.tick as f64 / HZ;
        let mode = self.mode() as u8;
        let mechanics = self.mechanics();
        let ids: Vec<_> = self.connected.iter().copied().collect();
        for id in ids {
            let actor = self.players.get_mut(&id).unwrap();
            let Some(disease) = actor.sickness.as_mut() else {
                continue;
            };
            let delayed = disease.delayed(time);
            self.sickness_effects(id, delayed);
            let actor = self.players.get_mut(&id).unwrap();
            let context = sickness::Context {
                time,
                clock,
                dt,
                mode,
                mechanics,
                health: actor.view.health,
                sleeping: actor.sleep.as_ref().is_some_and(|s| s.sleeping()),
                pitch: actor.view.pitch,
            };
            let disease = actor.sickness.as_mut().unwrap();
            let effects = disease.update(&context, &mut actor.food_statistics);
            disease.simulate_puke(dt);
            actor.view.sickness = Some(disease.view());
            self.sickness_effects(id, effects);
        }
    }
}
