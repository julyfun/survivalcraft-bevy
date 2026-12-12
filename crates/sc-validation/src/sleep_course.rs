//! Explicit private acceptance scene. Initial state is prepared before Runtime;
//! all later sleep/wake/movement/container actions use ordinary authority commands.
use sc_sim::authority::Core;
use sc_world::{
    locomotion::{Body, EYE},
    sleep::{Fatigue, State},
};
use bevy::math::{IVec3, Vec3};
#[derive(Clone, Copy)]
pub enum Kind {
    Manual,
    Forced,
    Open,
    Night,
    Multiplayer,
}
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Forced => "forced",
            Self::Open => "open",
            Self::Night => "night",
            Self::Multiplayer => "multiplayer",
        }
    }
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "manual" => Ok(Self::Manual),
            "forced" => Ok(Self::Forced),
            "open" => Ok(Self::Open),
            "night" => Ok(Self::Night),
            "multiplayer" => Ok(Self::Multiplayer),
            _ => Err("Unknown sleep course kind".into()),
        }
    }
}
pub fn prepare(core: &mut Core, kind: Kind) -> Result<(), String> {
    if !core.simulation.flat() {
        return Err("Sleep course requires its private flat world".into());
    }
    if core.simulation.player_count() == 0 {
        let (id, _) = core.join("Player".into(), None)?;
        core.disconnect(id);
        core.local_owner = Some(id);
    }
    if matches!(kind, Kind::Multiplayer) && core.simulation.player_count() == 1 {
        let (other, _) = core.join("Sleep companion".into(), None)?;
        core.disconnect(other);
    }
    core.simulation.time_mut().elapsed = 100.;
    core.simulation.time_mut().calendar = Default::default();
    if matches!(kind, Kind::Night) {
        // Source midnight -> its cached DayStart; never a fixed sleep duration.
        core.simulation.time_mut().calendar.offset = -core.simulation.time().elapsed / 1200.
            - f64::from(core.simulation.time().calendar.starts[1]);
    }
    core.simulation.time_mut().policy = sc_world::sleep::TimePolicy::new();
    core.simulation.clear_creatures();
    *core.simulation.body_space_mut() = Default::default();
    core.simulation.set_spawn_point([0.5, 65. + EYE, 0.5]);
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
    let mut furnace = sc_world::furnace::Furnace::new(2, core.revision(), 42);
    assert!(furnace.add(0, 249, 40));
    assert!(furnace.add(furnace.fuel_index(), 22, 2));
    core.simulation
        .set_furnace([3, 65, 0], furnace)
        .unwrap_or_else(|error| core.simulation_error = Some(error));
    let course_age = core.simulation.time().elapsed;
    let course_survival = core.simulation.survival();
    let course_spawn = core.simulation.spawn_point();
    for (index, player_id) in core
        .simulation
        .player_ids()
        .collect::<Vec<_>>()
        .into_iter()
        .enumerate()
    {
        core.simulation.configure_player(player_id, |actor| {
            actor.view.inventory = sc_world::inventory::Inventory::default();
            assert!(actor.view.inventory.add_slot(1, 162, 3));
            if !course_survival {
                actor.view.inventory.enable_creative();
            }
            actor.view.position = [
                course_spawn[0] + 2. * index as f32,
                course_spawn[1],
                course_spawn[2],
            ];
            actor.view.yaw = 0.;
            actor.view.pitch = 0.;
            actor.view.health = 0.6;
            actor.view.food = 0.9;
            let mut body = Body::from_eye(Vec3::from_array(actor.view.position));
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
            actor.view.sleep = actor.sleep_view(course_age);
        })?;
    }
    core.save()
}
