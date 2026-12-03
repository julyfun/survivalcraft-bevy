//! Changed-cell reactions, independent of rendering and input. Work is queued
//! only by actual writes, so quiet terrain never needs a support/heat scan.
use bevy::math::IVec3;
pub fn unsupported(world: &crate::terrain::Terrain, p: IVec3, value: u32) -> Option<bool> {
    match value & 1023 {
        127 if !matches!(world.get(p - IVec3::Y), 7 | 127) => Some(false),
        197 => {
            let face = (value >> 14 & 3) as usize;
            let above = world.value(p + IVec3::Y);
            if above & 1023 == 197 && (above >> 14 & 3) as usize == face {
                return None;
            }
            let d = [IVec3::Z, IVec3::X, IVec3::NEG_Z, IVec3::NEG_X][face];
            (!world.collidable[world.get(p + d) as usize]).then_some(true)
        }
        _ => None,
    }
}
impl crate::authority::Core {
    pub(crate) fn process_block_updates(&mut self) {
        use crate::simulation::support::Reaction;
        if !self.simulation.begin_block_updates() {
            return;
        }
        loop {
            match self.simulation.next_block_reaction(&mut self.world) {
                Ok(Reaction::Support(cell)) => self.update_shapes(cell),
                Ok(Reaction::Magma(cells)) => {
                    for cell in cells {
                        self.magma_effect(cell);
                    }
                }
                Ok(Reaction::Complete) => return,
                Err(error) => {
                    self.simulation.abort_block_updates();
                    self.simulation_error = Some(error);
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn core(path: &std::path::Path) -> crate::authority::Core {
        crate::authority::Core::open(
            crate::authority::Config {
                natural_spawning: false,
                seed: 42,
                flat: true,
                survival: true,
                save: path.join("support.server.json"),
                legacy: None,
                source: None,
            },
            crate::catalog::Catalog::load(std::path::Path::new("assets")).unwrap(),
        )
        .unwrap()
    }
    #[test]
    fn cactus_and_ivy_support_cascades_include_blast_and_wash_change_paths() {
        for destroy in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let mut c = core(dir.path());
            let p = IVec3::new(0, 90, 0);
            c.edit(p, 7);
            for y in 1..=3 {
                c.edit(p + IVec3::Y * y, 127);
            }
            if destroy {
                c.destroy(p, 0);
            } else {
                c.simulation.spread_state_mut().change(&mut c.world, p, 0);
                c.flush_spread_writes();
                c.process_block_updates();
            }
            for y in 1..=3 {
                assert_eq!(c.world.get(p + IVec3::Y * y), 0);
            }
            assert_eq!(
                c.simulation
                    .pickables()
                    .filter(|d| d.value & 1023 == 127)
                    .map(|d| d.count)
                    .sum::<u32>(),
                3
            );
            let support = IVec3::new(3, 93, 1);
            c.edit(support, 3);
            for y in (90..=93).rev() {
                c.edit(IVec3::new(3, y, 0), 197);
            }
            let drops = c.simulation.pickable_count();
            c.destroy(support, 0);
            for y in 90..=93 {
                assert_eq!(c.world.get(IVec3::new(3, y, 0)), 0);
            }
            assert!(
                c.simulation
                    .pickables()
                    .skip(drops)
                    .all(|d| d.value & 1023 != 197)
            );
            assert!(c.simulation.block_updates().is_empty());
        }
    }
    #[test]
    fn magma_addition_and_later_neighbor_wood_ignite_and_save_authoritatively() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = core(dir.path());
        let p = IVec3::new(0, 90, 0);
        c.edit(p + IVec3::X, 9);
        c.edit(p, 92);
        assert!(
            [IVec3::X + IVec3::Y, IVec3::X + IVec3::Z]
                .iter()
                .any(|d| c.world.get(p + *d) == 104)
        );
        c.edit(p - IVec3::X, 9);
        assert_eq!(c.world.get(p - IVec3::X + IVec3::Y), 104);
        c.save().unwrap();
        let loaded = core(dir.path());
        assert_eq!(loaded.world.get(p - IVec3::X + IVec3::Y), 104);
        assert!(
            loaded
                .simulation
                .terrain_fire()
                .state
                .as_ref()
                .unwrap()
                .cells()
                .count()
                > 0
        );
    }
    #[test]
    fn explosion_support_loss_reaches_plants_far_beyond_the_blast() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = core(dir.path());
        let p = IVec3::new(0, 90, 0);
        c.edit(p, 7);
        for y in 1..=30 {
            c.edit(p + IVec3::Y * y, 127);
        }
        c.queue_explosion(crate::explosions::Request {
            cell: p.to_array(),
            pressure: 30.,
            incendiary: false,
            silent: true,
        });
        c.update_blasts();
        c.process_block_updates();
        assert_eq!(c.world.get(p), 0);
        assert_eq!(
            c.world.get(p + IVec3::Y * 30),
            0,
            "top is far outside this explosion; its support chain must notify it"
        );
    }
}
