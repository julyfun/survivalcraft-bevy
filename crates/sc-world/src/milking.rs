//! Original udder clock and herd recruitment rules, independent of UI/transport.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    #[serde(default)]
    pub udder: Option<Udder>,
    #[serde(default)]
    pub herd: Option<Herd>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Udder {
    pub regeneration: f32,
    pub last: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Herd {
    pub name: String,
    pub auto_help: bool,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct State {
    pub last: f64,
}
impl State {
    pub fn ready(&self, udder: &Udder, elapsed: f64) -> bool {
        self.last < 0. || elapsed - self.last >= f64::from(udder.regeneration)
    }
    pub fn milk(&mut self, udder: &Udder, elapsed: f64) -> bool {
        if self.ready(udder, elapsed) {
            self.last = elapsed;
            true
        } else {
            false
        }
    }
}
pub fn recruit(group: &str, herd: &Herd, has_chase: bool, busy: bool, delta: [f32; 3]) -> bool {
    // The original search is centered on the attacker/milker, not the caller;
    // it uses a strict 16m sphere even though Attack receives a 20m range.
    herd.name == group
        && herd.auto_help
        && has_chase
        && !busy
        && delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2] < 256.
}

#[cfg(test)]
#[path = "milking_tests.rs"]
mod tests;
