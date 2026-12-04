//! Original ordered multiplier rows. Reasons remain identities and parameters;
//! presentation owns language and number formatting.
use crate::{
    clothing,
    level::{self, Inputs},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    Strength,
    Resilience,
    Speed,
    Hunger,
}
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Reason {
    Class(bool),
    Level(f32),
    Stamina(f32),
    Sickness(bool),
    Vomiting(bool),
    Flu(bool),
    Coughing(bool),
    Mode(u8),
    Clothing(u32),
}
#[derive(Clone, Debug)]
pub struct Row {
    pub reason: Reason,
    pub value: f32,
}
pub struct Details {
    pub rows: Vec<Row>,
    pub total: f32,
}
pub fn calculate(i: Inputs, clothes: &[u32], kind: Kind) -> Details {
    let mut rows = Vec::new();
    let mut add = |reason, value| rows.push(Row { reason, value });
    let class = match kind {
        Kind::Strength | Kind::Resilience => {
            if i.female {
                0.8
            } else {
                1.
            }
        }
        Kind::Speed => {
            if i.female {
                1.03
            } else {
                1.
            }
        }
        Kind::Hunger => {
            if i.female {
                0.7
            } else {
                1.
            }
        }
    };
    add(Reason::Class(i.female), class);
    let steps = (i.level.clamp(1., 21.) - 1.).floor();
    add(
        Reason::Level(i.level.floor()),
        match kind {
            Kind::Strength | Kind::Resilience => 1. + 0.05 * steps,
            Kind::Speed => 1. + 0.02 * steps,
            Kind::Hunger => 1. - 0.01 * steps,
        },
    );
    let mut movement = 1.;
    if kind == Kind::Speed {
        for &value in clothes {
            let Some(garment) = clothing::garment(value) else {
                continue;
            };
            if garment.movement != 1. {
                movement *= garment.movement;
                add(Reason::Clothing(value), garment.movement);
            }
        }
    }
    if matches!(kind, Kind::Strength | Kind::Speed) {
        add(
            Reason::Stamina(i.stamina * 100.),
            (0.5 + (1. - 0.5) * (4. * i.stamina).clamp(0., 1.))
                * (0.9 + (1. - 0.9) * i.stamina.clamp(0., 1.)),
        );
    }
    if kind != Kind::Hunger {
        add(Reason::Sickness(i.sick), if i.sick { 0.75 } else { 1. });
        if kind != Kind::Resilience {
            add(Reason::Vomiting(i.puking), if i.puking { 0. } else { 1. });
        }
        add(Reason::Flu(i.flu), if i.flu { 0.75 } else { 1. });
        if kind != Kind::Resilience {
            add(
                Reason::Coughing(i.coughing),
                if i.coughing { 0. } else { 1. },
            );
        }
    }
    if kind != Kind::Speed {
        add(
            Reason::Mode(i.mode),
            match kind {
                Kind::Strength => {
                    if i.mode == 1 {
                        1.25
                    } else {
                        1.
                    }
                }
                Kind::Resilience => match i.mode {
                    0 => f32::INFINITY,
                    1 => 1.5,
                    2 => 1.25,
                    _ => 1.,
                },
                Kind::Hunger => match i.mode {
                    0 => 0.,
                    1 => 0.66,
                    2 => 0.75,
                    _ => 1.,
                },
                Kind::Speed => unreachable!(),
            },
        );
    }
    // Original groups all clothing multipliers before multiplying the running
    // speed. Folding displayed rows would change single-precision rounding.
    let total = level::calculate(Inputs {
        clothing: movement,
        ..i
    });
    Details {
        rows,
        total: match kind {
            Kind::Strength => total.strength,
            Kind::Resilience => total.resilience,
            Kind::Speed => total.speed,
            Kind::Hunger => total.hunger,
        },
    }
}
