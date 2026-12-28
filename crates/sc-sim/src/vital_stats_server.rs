//! On-demand inspection snapshots: all multiplier inputs and values are authority-owned.
use crate::authority::Core;
use sc_world::{
    level_details::{self, Kind},
    vital_stats::{FactorView, RowView, View},
};
impl Core {
    pub fn stats_view(&self, id: u64) -> Option<View> {
        let a = self.player(id)?;
        if !a.inspecting_stats || a.view.health <= 0. || a.sleep_blocked() {
            return None;
        }
        let input = sc_world::level::Inputs {
            female: a.view.female,
            level: a.view.level,
            stamina: a.metabolism.as_ref().map_or(1., |s| s.stamina),
            clothing: a
                .clothing
                .as_ref()
                .map_or(1., sc_world::clothing::State::movement_factor),
            sick: a
                .sickness
                .as_ref()
                .is_some_and(sc_world::sickness::State::sick),
            puking: a.sickness.as_ref().is_some_and(|s| s.puke.is_some()),
            mode: self.mode() as u8,
            ..Default::default()
        };
        let clothes: Vec<_> = a
            .clothing
            .as_ref()
            .map_or(&a.view.clothes.layers, |c| &c.layers)
            .iter()
            .flatten()
            .copied()
            .collect();
        let factor = a.level_factors(self.mode() as u8);
        let finite = |f: f32| f.is_finite().then_some(f);
        Some(View {
            name: a.view.name.clone(),
            female: input.female,
            level: input.level,
            bars: sc_world::vital_stats::values([
                a.view.health,
                input.stamina,
                a.view.food,
                a.fatigue.as_ref().map_or(1., |s| s.rest),
                a.vitals.temperature,
                a.vitals.wetness,
                input.level,
            ]),
            insulation: a
                .clothing
                .as_ref()
                .map_or(a.view.clothes.insulation, |c| c.insulation),
            headline: [
                factor.strength,
                factor.resilience,
                factor.speed,
                factor.hunger,
            ]
            .map(finite),
            details: [Kind::Strength, Kind::Resilience, Kind::Speed, Kind::Hunger].map(|kind| {
                let d = level_details::calculate(input, &clothes, kind);
                FactorView {
                    kind,
                    total: finite(d.total),
                    rows: d
                        .rows
                        .into_iter()
                        .map(|r| RowView {
                            reason: r.reason,
                            value: finite(r.value),
                        })
                        .collect(),
                }
            }),
        })
    }
}
