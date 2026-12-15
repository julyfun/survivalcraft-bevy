use bevy::app::App;

pub fn authority(_app: &mut App) {}

#[cfg(feature = "client")]
pub fn client(_app: &mut App) {}
