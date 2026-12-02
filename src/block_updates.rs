//! Changed-cell reactions, independent of rendering and input. Work is queued
//! only by actual writes, so quiet terrain never needs a support/heat scan.
use bevy::math::IVec3;
use std::collections::{BTreeSet, VecDeque};
#[derive(Default)]
pub struct Pending {
    cells: VecDeque<[i32; 3]>,
    known: BTreeSet<[i32; 3]>,
    pub magma: VecDeque<[i32; 3]>,
    running: bool,
}
impl Pending {
    pub fn changed(&mut self, p: [i32; 3]) {
        if self.known.insert(p) {
            self.cells.push_back(p);
        }
    }
}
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
        if self.block_updates.running {
            return;
        }
        self.block_updates.running = true;
        loop {
            while let Some(p) = self.block_updates.magma.pop_front() {
                let p = IVec3::from_array(p);
                if self.world.get(p) != 92 {
                    continue;
                }
                for x in -1..=1 {
                    for y in -1..=1 {
                        for z in -1..=1 {
                            self.magma_effect(p + IVec3::new(x, y, z));
                        }
                    }
                }
            }
            let Some(p) = self.block_updates.cells.pop_front() else {
                break;
            };
            self.block_updates.known.remove(&p);
            let p = IVec3::from_array(p);
            self.update_shapes(p);
            for d in [
                IVec3::ZERO,
                IVec3::NEG_X,
                IVec3::X,
                IVec3::NEG_Y,
                IVec3::Y,
                IVec3::NEG_Z,
                IVec3::Z,
            ] {
                if self.world.get(p + d) == 92 {
                    self.magma_effect(p);
                }
            }
        }
        self.block_updates.running = false;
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
                c.spread.change(&mut c.world, p, 0);
                c.flush_spread_writes();
                c.process_block_updates();
            }
            for y in 1..=3 {
                assert_eq!(c.world.get(p + IVec3::Y * y), 0);
            }
            assert_eq!(
                c.pickables
                    .items
                    .iter()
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
            let drops = c.pickables.items.len();
            c.destroy(support, 0);
            for y in 90..=93 {
                assert_eq!(c.world.get(IVec3::new(3, y, 0)), 0);
            }
            assert!(
                c.pickables
                    .items
                    .iter()
                    .skip(drops)
                    .all(|d| d.value & 1023 != 197)
            );
            assert!(c.block_updates.cells.is_empty());
            assert!(c.block_updates.magma.is_empty());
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
        assert!(loaded.blast.fire.as_ref().unwrap().cells().count() > 0);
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
