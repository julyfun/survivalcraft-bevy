//! Creature template aliases and chase profiles.
use crate::creature_chase;

pub fn template(name: &str) -> &str {
    // Legacy residents used the baked model's default skin as their identity.
    // Convert those explicit aliases only when simulation resumes.
    match name {
        "Cow" => "Cow_Brown",
        "Bull" => "Bull_Brown",
        "Horse" => "Horse_Bay",
        "Wolf" => "Wolf_Gray",
        _ => name,
    }
}

pub fn chase_profile(name: &str) -> Option<&'static creature_chase::Profile> {
    creature_chase::profiles().get(name).filter(|p| p.chase)
}
