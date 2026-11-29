//! Explicit private acceptance scene. Initial state is prepared before Runtime;
//! all later sleep/wake/movement/container actions use ordinary authority commands.
use crate::{
    authority::Core,
    locomotion::{Body, EYE},
    sleep::{Fatigue, State},
};
use bevy::math::{IVec3, Vec3};
#[derive(Clone, Copy)]
pub enum Kind {
    Manual,
    Forced,
    Open,
}
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Forced => "forced",
            Self::Open => "open",
        }
    }
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "manual" => Ok(Self::Manual),
            "forced" => Ok(Self::Forced),
            "open" => Ok(Self::Open),
            _ => Err("Unknown sleep course kind".into()),
        }
    }
}
pub fn prepare(core: &mut Core, kind: Kind) -> Result<(), String> {
    if !core.config.flat {
        return Err("Sleep course requires its private flat world".into());
    }
    if core.players.is_empty() {
        let (id, _) = core.join("Player".into(), None)?;
        core.disconnect(id);
        core.local_owner = Some(id);
    }
    core.elapsed = 100.;
    core.calendar = Default::default();
    core.clock = crate::sleep::TimePolicy::new();
    core.creatures.clear();
    core.body_space = Default::default();
    core.spawn = [0.5, 65. + EYE, 0.5];
    for x in -9..=9 {
        for z in -9..=9 {
            core.edit(IVec3::new(x, 64, z), 2);
            for y in 65..=70 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    for x in -4..=4 {
        for z in -4..=4 {
            core.edit(IVec3::new(x, 68, z), 3);
        }
    }
    if matches!(kind, Kind::Open) {
        core.edit(IVec3::new(0, 68, 0), 0);
    }
    core.edit(IVec3::new(4, 65, 0), 209 | (3 << 14));
    core.edit(IVec3::new(3, 65, 0), 64);
    let mut furnace = crate::furnace::Furnace::new(2, core.revision, 42);
    assert!(furnace.add(0, 249, 40));
    assert!(furnace.add(furnace.fuel_index(), 22, 2));
    core.furnaces.insert([3, 65, 0], furnace);
    for actor in core.players.values_mut() {
        actor.view.inventory = crate::inventory::Inventory::default();
        assert!(actor.view.inventory.add_slot(1, 162, 3));
        if !core.config.survival {
            actor.view.inventory.enable_creative();
        }
        actor.view.position = core.spawn;
        actor.view.yaw = 0.;
        actor.view.pitch = 0.;
        actor.view.health = 0.6;
        actor.view.food = 0.9;
        let mut body = Body::from_eye(Vec3::from_array(core.spawn));
        body.standing = Some(2);
        actor.body = Some(body);
        actor.sleep = Some(State::default());
        actor.fatigue = Some(Fatigue::new(if matches!(kind, Kind::Forced) {
            0.00001
        } else {
            0.3
        }));
        actor.sleep_statistics = Default::default();
        actor.personal_spawn = None;
        actor.sleep_overlay = Default::default();
        actor.view.sleep = actor.sleep_view(core.elapsed);
    }
    core.save()
}
