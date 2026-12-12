//! Fresh private acceptance scenes, built before Runtime takes ownership.
use sc_sim::authority::Core;
use sc_world::inventory::Inventory;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Cooked,
    Milk,
    Soup,
    Full,
    Creative,
    Sick,
    Rejection,
}
impl Kind {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "cooked" => Ok(Self::Cooked),
            "milk" => Ok(Self::Milk),
            "soup" => Ok(Self::Soup),
            "full" => Ok(Self::Full),
            "creative" => Ok(Self::Creative),
            "sick" => Ok(Self::Sick),
            "rejection" => Ok(Self::Rejection),
            _ => Err("Expected cooked|milk|soup|full|creative|sick|rejection".into()),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Cooked => "cooked",
            Self::Milk => "milk",
            Self::Soup => "soup",
            Self::Full => "full",
            Self::Creative => "creative",
            Self::Sick => "sick",
            Self::Rejection => "rejection",
        }
    }
    pub fn value(self) -> u32 {
        match self {
            Self::Milk | Self::Creative => 110,
            Self::Soup => 251,
            Self::Rejection => 88,
            _ => 89,
        }
    }
    pub fn cell(self) -> usize {
        if self == Self::Creative { 0 } else { 10 }
    }
}
pub fn prepare(core: &mut Core, kind: Kind) -> Result<(), String> {
    if !(core.simulation.player_count() == 0) || core.storage.save.exists() {
        return Err("Feeding acceptance requires a fresh private save".into());
    }
    if core.simulation.survival() == (kind == Kind::Creative) {
        return Err("Feeding scene mode mismatch".into());
    }
    crate::world_drop_capture::prepare(
        core,
        if kind == Kind::Creative {
            crate::world_drop_capture::Kind::Creative
        } else {
            crate::world_drop_capture::Kind::Bag
        },
    )?;
    let owner = core.local_owner.ok_or("Missing course owner")?;
    core.simulation.configure_player(owner, |a| {
        a.view.inventory = if kind == Kind::Creative {
            Inventory::creative()
        } else {
            Inventory::default()
        };
        a.view.inventory.add_slot(
            kind.cell(),
            kind.value(),
            if matches!(kind, Kind::Milk | Kind::Soup | Kind::Creative) {
                1
            } else {
                2
            },
        );
        a.view
            .inventory
            .add_slot(0, if kind == Kind::Creative { 110 } else { 89 }, 2);
        a.view.food = if kind == Kind::Full { 1. } else { 0.1 };
        a.view.health = if kind == Kind::Sick { 0.6 } else { 1. };
        let density = a
            .clothing
            .as_ref()
            .ok_or("Course player clothing is missing")?
            .density;
        let mut state = sc_world::metabolism::State::new(a.view.food, 42, density);
        if kind == Kind::Sick {
            state.satiation.insert(89, 3.);
        }
        a.metabolism = Some(state);
        a.food_statistics = Default::default();
        a.sickness = if kind == Kind::Rejection {
            Some(sc_world::sickness::State {
                duration: 900.,
                ..Default::default()
            })
        } else {
            None
        };
        a.view.sickness = a.sickness.as_ref().map(sc_world::sickness::State::view);
        Ok::<(), String>(())
    })??;
    core.save()
}
