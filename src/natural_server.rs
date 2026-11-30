//! Authority adapter. Cameras are authenticated player views; all entities use Core's allocator.
use crate::{
    authority::Core,
    natural_groups,
    natural_population::{self, Descriptor, Spawn},
    natural_spawn::{self, Habitat, Terrain},
    noise::Random,
};
use bevy::math::{IVec2, IVec3, Vec3};
struct World<'a> {
    core: &'a mut Core,
    sky: u8,
    intensity: f32,
}
impl Terrain for World<'_> {
    fn ready(&self, k: [i32; 2]) -> bool {
        self.core.lighting_ready(k)
    }
    fn cell(&self, p: [i32; 3]) -> u32 {
        self.core.world.value(IVec3::from_array(p))
    }
    fn light(&self, p: [i32; 3]) -> u8 {
        self.core.lighting.level(p)
    }
    fn sky_value(&self) -> u8 {
        self.sky
    }
    fn habitat(&self, p: [i32; 3]) -> Habitat {
        let k = IVec2::new(p[0] >> 4, p[2] >> 4);
        let i = ((p[0] & 15) + 16 * (p[2] & 15)) as usize;
        let (temperature, humidity) = self
            .core
            .world
            .chunks
            .get(&k)
            .map_or((0, 0), |c| c.climate[i]);
        let top = self
            .core
            .lighting
            .chunks
            .get(&k.to_array())
            .map_or(0, |c| (c.shafts[i] & 255) as i32);
        Habitat {
            shore: self.core.world.shore_distance(p[0], p[2]),
            sky: self.intensity,
            temperature: i32::from(temperature),
            humidity: i32::from(humidity),
            y: p[1],
            top,
            under: (self.cell([p[0], p[1] - 1, p[2]]) & 1023) as u16,
            light: self.light([p[0], p[1] + 1, p[2]]),
        }
    }
}
impl natural_groups::World for World<'_> {
    fn count_template(&self, name: &str) -> usize {
        self.core
            .creatures
            .iter()
            .filter(|c| c.body.is_some() && crate::chase_server::template(&c.view.model) == name)
            .count()
    }
    fn create(
        &mut self,
        template: &str,
        position: [f32; 3],
        constant: bool,
        random: &mut Random,
    ) -> bool {
        if !self.core.catalog.bodies.contains_key(template) {
            return false;
        }
        let yaw = random.unit() * std::f32::consts::TAU;
        match self
            .core
            .spawn_creature(template, Vec3::from_array(position), yaw, 2.)
        {
            Ok(id) => {
                self.core
                    .creatures
                    .iter_mut()
                    .find(|c| c.view.id == id)
                    .unwrap()
                    .constant_spawn = constant;
                true
            }
            Err(_) => false,
        }
    }
}
impl natural_population::World for World<'_> {
    fn age(&self) -> f64 {
        self.core.elapsed
    }
    fn cameras(&self) -> Vec<[f32; 3]> {
        self.core
            .connected
            .iter()
            .map(|id| self.core.players[id].view.position)
            .collect()
    }
    fn players(&self) -> Vec<[f32; 3]> {
        self.core
            .connected
            .iter()
            .filter_map(|id| self.core.players[id].body.as_ref().map(|b| b.position))
            .collect()
    }
    fn count(&self, constant: bool, area: Option<([f32; 2], [f32; 2])>) -> usize {
        let inside = |p: [f32; 3]| {
            area.is_none_or(|(a, b)| p[0] >= a[0] && p[0] <= b[0] && p[2] >= a[1] && p[2] <= b[1])
        };
        self.core
            .creatures
            .iter()
            .filter(|c| {
                c.constant_spawn == constant && c.body.as_ref().is_some_and(|b| inside(b.position))
            })
            .count()
            + if constant {
                0
            } else {
                self.core
                    .connected
                    .iter()
                    .filter(|id| {
                        self.core.players[id]
                            .body
                            .as_ref()
                            .is_some_and(|b| inside(b.position))
                    })
                    .count()
            }
    }
    fn spawns(&self) -> Vec<Spawn> {
        self.core
            .creatures
            .iter()
            .filter(|c| {
                c.life
                    .as_ref()
                    .is_none_or(|life| life.despawn_time.is_none())
            })
            .filter_map(|c| {
                let name = crate::chase_server::template(&c.view.model);
                let profile = natural_spawn::data().defaults.get(name)?;
                if !profile.auto_despawn {
                    return None;
                }
                let body = c.body.as_ref()?;
                Some(Spawn {
                    id: c.view.id,
                    descriptor: Descriptor {
                        template: name.into(),
                        position: body.position,
                        constant: c.constant_spawn,
                    },
                })
            })
            .collect()
    }
    fn despawn(&mut self, id: u64) {
        if let Some(c) = self.core.creatures.iter_mut().find(|c| c.view.id == id) {
            c.life
                .get_or_insert_with(Default::default)
                .despawn_time
                .get_or_insert(self.core.elapsed);
            self.core.save_requested = true;
        }
    }
}
impl Core {
    pub(crate) fn update_natural_population(&mut self) {
        if !self.config.natural_spawning || (self.natural.is_none() && self.calendar.game_time < 1.)
        {
            return;
        }
        // Reserve legacy resident identities before the manager can fade/remove them.
        // Otherwise a world with no successful natural spawn yet could reuse one.
        if self.next_creature.is_none() {
            self.next_creature = Some(
                self.creatures
                    .iter()
                    .map(|c| c.view.id)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1),
            );
        }
        let mut state = self.natural.take().unwrap_or_else(|| {
            let state = natural_population::State::new(self.config.seed);
            if let Some(source) = &self.world.source {
                let mut saved = state.save();
                saved.chunks = source.spawn_chunks.clone();
                natural_population::State::load(saved)
                    .expect("Source spawn chunks validated at open")
            } else {
                state
            }
        });
        let view = self.calendar.view(self.elapsed);
        let time = self.calendar.game_time;
        let dt = self.sim_dt;
        let mode = self.mode() as u8;
        let living = self
            .world_settings
            .as_ref()
            .is_none_or(|s| s.environment == 0);
        let mut world = World {
            sky: crate::lighting::sky(view.sky, view.moon),
            intensity: view.sky,
            core: self,
        };
        state.update(&mut world, time, dt, view.season, mode, living);
        self.natural = Some(state);
    }
}
