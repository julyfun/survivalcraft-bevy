//! Persistent blast and projectile-impact streams. The save format projects these
//! fields alongside the independently resident explosions, fuses and projectiles.
use super::*;
use sc_world::eggs;
use sc_core::noise::Random;

#[derive(Resource)]
pub struct Runtime {
    pub grass_random: Random,
    pub arrow_random: Random,
    pub egg_random: Option<Random>,
    pub bullet_random: Random,
    pub attack_random: Random,
    pub unsupported: BTreeSet<String>,
}

impl Runtime {
    pub fn new(seed: u32) -> Self {
        Self {
            grass_random: Random::new(seed ^ 0x475241),
            arrow_random: Random::new(seed ^ 0x415252),
            egg_random: None,
            bullet_random: Random::new(seed ^ 0x42554c),
            attack_random: Random::new(seed ^ 0x415454),
            unsupported: BTreeSet::new(),
        }
    }
}

impl Default for Runtime {
    fn default() -> Self {
        Self::new(0)
    }
}

pub(super) fn configure(app: &mut App) {
    app.init_resource::<Runtime>();
}

impl AuthorityWorld {
    pub fn blast_runtime(&self) -> &Runtime {
        self.world.resource::<Runtime>()
    }

    pub fn blast_runtime_mut(&mut self) -> Mut<'_, Runtime> {
        self.world.resource_mut::<Runtime>()
    }
}

pub(super) fn roll_egg_impact(
    world: &mut World,
    seed: u32,
    value: u32,
    creative: bool,
) -> (Result<eggs::Impact, &'static str>, bool) {
    let population = world.resource::<residents::Registry>().0.len()
        + world.resource::<ConnectedPlayers>().0.len();
    let egg_count = world.resource::<Catalog>().creatures.egg_types.len();
    let mut runtime = world.resource_mut::<Runtime>();
    let started = runtime.egg_random.is_some();
    let random = runtime
        .egg_random
        .get_or_insert_with(|| Random::new(seed ^ 0x45474753));
    let before = random.state();
    let impact = eggs::impact(random, value, creative, population, egg_count);
    let save = started || random.state() != before;
    if !save {
        runtime.egg_random = None;
    }
    (impact, save)
}
