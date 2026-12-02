//! Server-owned late corpse loot, before the corpse entity is removed.
use crate::authority::Core;
impl Core {
    pub(crate) fn update_loot(&mut self) {
        for a in &mut self.creatures {
            let Some(profile) = crate::loot::profiles().get(&a.view.model) else {
                continue;
            };
            let Some(life) = a.life.as_ref() else {
                continue;
            };
            if life.death_time.is_none() {
                continue;
            }
            let Some(body) = a.body.as_ref() else {
                continue;
            };
            let state = a.loot.get_or_insert_with(|| {
                crate::loot::State::new(self.config.seed ^ a.view.id as u32 ^ 0x4c4f4f54)
            });
            let burning = self
                .blast
                .on_fire
                .get(&((a.view.id << 1) | 1))
                .is_some_and(|s| s.duration > 0.);
            let items = state.update(
                profile,
                self.elapsed,
                life.death_time,
                self.simulation.health_profile(&a.view.model).corpse,
                burning,
            );
            let (min, max) = body.bounds();
            let position = ((min + max) / 2.).to_array();
            for value in items {
                self.pickables
                    .add(value, 1, position, None, None, self.elapsed);
            }
        }
    }
}
