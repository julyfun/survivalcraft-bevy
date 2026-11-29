//! Original udder clock and herd recruitment rules, independent of UI/transport.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Deserialize)]
pub struct Profile {
    pub udder: Option<Udder>,
    pub herd: Option<Herd>,
}
#[derive(Deserialize)]
pub struct Udder {
    pub regeneration: f32,
    pub last: f64,
}
#[derive(Deserialize)]
pub struct Herd {
    pub name: String,
    pub auto_help: bool,
}
pub fn profiles() -> &'static BTreeMap<String, Profile> {
    static DATA: OnceLock<BTreeMap<String, Profile>> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(include_str!("data/milking24.json")).unwrap())
}
pub fn profile(template: &str) -> Option<&'static Profile> {
    profiles().get(crate::chase_server::template(template))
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
