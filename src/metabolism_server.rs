//! Level factors → food/stamina → temperature/wetness, before locomotion/body phases.
use crate::{
    authority::Core,
    metabolism::{self, Effect},
    protocol::{HZ, ServerMessage},
};
impl Core {
    pub(crate) fn update_metabolism(&mut self) {
        let dt = self.sim_dt;
        let mode = self.mode() as u8;
        let mechanics = self.mechanics();
        for id in self.connected.iter().copied() {
            let a = self.players.get_mut(&id).unwrap();
            if a.view.health <= 0. {
                if let Some(state) = a.metabolism.as_mut() {
                    state.breath.playing = false;
                    a.view.metabolism = Some(
                        state.view(
                            state
                                .factors
                                .unwrap_or_else(|| crate::level::calculate(Default::default())),
                        ),
                    );
                }
                continue;
            }
            let factors = a.calculate_level_factors(mode);
            let density = a.clothing.as_ref().expect("clothing initialized").density;
            let (eye_height, depth, immersion, standing) =
                a.body
                    .as_ref()
                    .map_or((crate::locomotion::EYE, 0., 0., false), |body| {
                        (
                            body.eye_with_yaw(a.view.yaw).y - body.position[1],
                            body.immersion_depth,
                            body.immersion_factor,
                            body.standing.is_some(),
                        )
                    });
            let context = metabolism::Context {
                time: self.calendar.game_time,
                clock: self.tick as f64 / HZ,
                dt,
                mode,
                mechanics,
                eye_height,
                immersion_depth: depth,
                immersion_factor: immersion,
                standing,
                digging: a.view.mining.is_some(),
                sleeping: a.sleep.as_ref().is_some_and(|s| s.sleeping()),
                sick: a.sickness.as_ref().is_some_and(|s| s.sick()),
                ..Default::default()
            };
            let state = a.metabolism.get_or_insert_with(|| {
                metabolism::State::new(
                    a.view.food,
                    self.config.seed ^ id as u32 ^ 0x56495441,
                    density,
                )
            });
            state.sync_clothing(density);
            state.factors = Some(factors);
            let effects = state.update(&mut a.view.food, &context, factors);
            a.view.metabolism = Some(state.view(factors));
            for effect in effects {
                match effect {
                    Effect::Notice { text, notify } => self.events.push((
                        id,
                        ServerMessage::VitalNotice {
                            text: text.into(),
                            blinking: true,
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
                    Effect::FoodFlash => {}
                }
            }
        }
    }
}
