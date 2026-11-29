//! Player physiology is owned by the same fixed-step authority as clothing and bodies.
use crate::{
    authority::Core,
    protocol::{HZ, ServerMessage},
    thermal,
    vitals::{self, Effect},
};
use bevy::math::Vec3;
pub fn prepare_course(core: &mut Core) -> Result<(), String> {
    crate::fluid_parity::prepare_course(core);
    if core.players.is_empty() {
        let (id, _) = core.join("Player".into(), None)?;
        core.disconnect(id);
        core.local_owner = Some(id);
    }
    core.naked_spawn = false;
    core.edit(bevy::math::IVec3::new(-5, 69, -2), 209 | (15 << 14));
    for a in core.players.values_mut() {
        let mut clothes = crate::clothing::State::starter(a.view.id as u32);
        clothes.set(0, vec![203 | (18 << 14)]);
        let mut torso = clothes.layers[1].clone();
        torso.push(203 | (6 << 14));
        clothes.set(1, torso);
        let mut legs = clothes.layers[2].clone();
        legs.push(203 | (7 << 14));
        clothes.set(2, legs);
        let mut feet = clothes.layers[3].clone();
        feet.pop();
        feet.push(203 | (8 << 14));
        clothes.set(3, feet);
        a.view.clothes = (&clothes).into();
        a.clothing = Some(clothes);
        a.vitals = Default::default();
        a.view.vitals = (&a.vitals).into();
        a.vital_sounds = None;
        a.view.inventory = crate::inventory::Inventory::default();
        a.view.inventory.add_slot(0, 9, 10);
        a.view.yaw = -std::f32::consts::FRAC_PI_2;
        a.view.pitch = -0.15;
    }
    core.save()
}
impl Core {
    pub(crate) fn update_vital_notices(&mut self) {
        for id in self.connected.iter().copied() {
            for effect in self
                .players
                .get_mut(&id)
                .unwrap()
                .vitals
                .delayed(self.tick as f64 / HZ)
            {
                if let Effect::Message {
                    text,
                    blinking,
                    notify,
                } = effect
                {
                    self.events.push((
                        id,
                        ServerMessage::VitalNotice {
                            text,
                            blinking,
                            notify,
                        },
                    ));
                }
            }
        }
    }
    pub(crate) fn update_vitals(&mut self) {
        let dt = self.sim_dt;
        let ids: Vec<_> = self.connected.iter().copied().collect();
        let mode = self.mode() as u8;
        let mechanics = self.mechanics();
        let real_time = self.tick as f64 / HZ;
        for id in ids {
            let a = self.players.get_mut(&id).unwrap();
            let mut effects = Vec::new();
            if a.view.health > 0. {
                let position = a.body.as_ref().map_or(
                    Vec3::from_array(a.view.position) - Vec3::Y * crate::locomotion::EYE,
                    |b| Vec3::from_array(b.position),
                );
                let point = (position + 0.1 * Vec3::Y).floor().as_ivec3();
                let world = crate::meters_server::LiveWorld {
                    world: &self.world,
                    time: self.elapsed,
                };
                let query = vitals::periodic(self.elapsed, dt, 1., (id % 1000) as f64 / 1000.)
                    .then(|| {
                        thermal::calculate(
                            &world,
                            point,
                            12.,
                            a.vitals.insulation(&a.view.clothes, mode),
                        )
                    });
                effects.extend(a.vitals.update_temperature(
                    vitals::Temperature {
                        time: self.elapsed,
                        dt,
                        mode,
                        mechanics,
                    },
                    &a.view.clothes,
                    query.as_ref(),
                ));
                let (kind, rain, limit) = vitals::precipitation(&world, point);
                let immersion = a.body.as_ref().map_or(0., |b| b.immersion_factor);
                let water = a
                    .body
                    .as_ref()
                    .and_then(|b| b.immersion_fluid)
                    .is_some_and(|v| thermal::properties(u32::from(v)).water);
                a.vitals.update_wetness(vitals::Wetness {
                    time: real_time,
                    dt,
                    immersion,
                    water,
                    rain: if kind == 0 { rain } else { 0. },
                    exposed: point.y >= limit,
                    mode,
                    mechanics,
                });
            }
            let position = a.body.as_ref().map_or(
                Vec3::from_array(a.view.position) - Vec3::Y * crate::locomotion::EYE,
                |b| Vec3::from_array(b.position),
            );
            let mut sounds = Vec::new();
            for e in effects {
                match e {
                    Effect::Message {
                        text,
                        blinking,
                        notify,
                    } => self.events.push((
                        id,
                        ServerMessage::VitalNotice {
                            text,
                            blinking,
                            notify,
                        },
                    )),
                    Effect::Injury { amount, cause } => {
                        a.life.get_or_insert_with(Default::default).injure(
                            &mut a.view.health,
                            amount,
                            !self.config.survival,
                            false,
                            cause,
                        );
                    }
                    Effect::Flash => a.vitals.flash_serial = a.vitals.flash_serial.wrapping_add(1),
                    Effect::Moan => {
                        let (last, random) = a
                            .vital_sounds
                            .get_or_insert_with(|| (-1000., crate::noise::Random::new(id as u32)));
                        if self.elapsed > *last + 1. {
                            *last = self.elapsed;
                            sounds.push(crate::blast::Effect::Sound {
                                directory: "Audio/Creatures/MaleMoan".into(),
                                pitch: -0.1 + 0.2 * random.unit(),
                                position: position.to_array(),
                                minimum: 4.,
                            });
                        }
                    }
                }
            }
            a.view.vitals = (&a.vitals).into();
            for sound in sounds {
                self.emit_blast(sound);
            }
        }
    }
}
