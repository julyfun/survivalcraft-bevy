//! Original four-particle precipitation shafts and queued triangle/quad geometry.
use sc_core::noise::Random;
use sc_world::weather::Shaft;
use bevy::math::{IVec2, Vec2, Vec3};
use serde::{Deserialize, Serialize};
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Particle {
    pub active: bool,
    pub splash: bool,
    pub slot: u8,
    pub position: [f32; 3],
    pub speed: f32,
    pub limit: f32,
    pub uv: [[f32; 2]; 4],
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vertex {
    pub p: [f32; 3],
    pub uv: [f32; 2],
    pub color: [u8; 4],
}
pub trait World {
    fn shaft(&self, point: IVec2) -> Shaft;
    fn value(&self, point: bevy::math::IVec3) -> u32;
    fn sky(&self) -> f32;
}
impl World for sc_world::terrain::Terrain {
    fn shaft(&self, p: IVec2) -> Shaft {
        sc_world::weather::column(self, p.x, p.y)
    }
    fn value(&self, p: bevy::math::IVec3) -> u32 {
        self.value(p)
    }
    fn sky(&self) -> f32 {
        self.environment.sky
    }
}
pub struct Pool {
    pub point: IVec2,
    pub kind: u8,
    pub particles: [Particle; 4],
    pub random: Random,
    pub visible: bool,
    pub empty: bool,
    pub last_y: Option<f32>,
    pub to_create: f32,
    pub last_update: f64,
    pub last_sky: f32,
    pub needs_init: bool,
    size: Vec2,
    average: f32,
    intensity: f32,
    y_limit: i32,
    top_value: u32,
    below_value: u32,
}
#[derive(Clone, Debug)]
pub struct Splash {
    pub kind: u8,
    pub value: u32,
    pub position: Vec3,
    pub size: Vec2,
    pub slot: u8,
}
impl Pool {
    pub fn new(world: &impl World, point: IVec2, seed: u32) -> Self {
        Self::with_random(world, point, Random::new(seed))
    }
    pub fn with_random(world: &impl World, point: IVec2, random: Random) -> Self {
        let mut s = Self {
            point,
            kind: 0,
            particles: Default::default(),
            random,
            visible: false,
            empty: false,
            last_y: None,
            to_create: 0.,
            last_update: f64::MIN,
            last_sky: f32::MIN,
            needs_init: false,
            size: Vec2::ZERO,
            average: 0.,
            intensity: 0.,
            y_limit: 0,
            top_value: 0,
            below_value: 0,
        };
        s.initialize(world);
        s
    }
    fn float(&mut self, min: f32, max: f32) -> f32 {
        min + self.random.unit() * (max - min)
    }
    fn initialize(&mut self, world: &impl World) {
        self.kind = world.shaft(self.point).kind;
        self.last_y = None;
        self.to_create = self.float(0., 0.9);
        self.last_sky = f32::MIN;
        let (min, max) = if self.kind == 0 {
            self.average = 10.;
            self.size = Vec2::new(0.02, 0.15);
            (8., 12.)
        } else {
            self.average = 1.75;
            self.size = Vec2::splat(0.07);
            (0.5, 3.)
        };
        for i in 0..4 {
            self.particles[i].active = false;
            if self.kind == 0 {
                self.particles[i].uv[0] = [0., 1.];
                self.particles[i].uv[1] = [1., 1.];
                self.particles[i].uv[2] = [0.5, 0.];
            } else {
                let slot = self.random.range(0, 15) as u8;
                let uv = Vec2::new(f32::from(slot % 4), f32::from(slot / 4)) * 0.25;
                self.particles[i].slot = slot;
                self.particles[i].uv = [
                    uv.to_array(),
                    (uv + Vec2::new(0.25, 0.)).to_array(),
                    (uv + Vec2::splat(0.25)).to_array(),
                    (uv + Vec2::new(0., 0.25)).to_array(),
                ];
            }
            self.particles[i].speed = self.float(min, max);
        }
    }
    fn raycast(&mut self, i: usize) {
        let p = &mut self.particles[i];
        p.limit = self.y_limit as f32;
        p.splash = true;
        if !sc_world::thermal::properties(self.top_value).transparent {
            return;
        }
        let start = Vec3::new(
            p.position[0] - self.point.x as f32,
            1.,
            p.position[2] - self.point.y as f32,
        );
        let hit = sc_world::shapes::boxes(self.top_value)
            .iter()
            .filter_map(|b| {
                sc_world::raycast::ray_box(
                    start,
                    Vec3::NEG_Y,
                    Vec3::new(b[0], b[1], b[2]),
                    Vec3::new(b[3], b[4], b[5]),
                )
            })
            .min_by(f32::total_cmp);
        if let Some(d) = hit {
            p.limit -= d;
        } else {
            p.limit -= 1.;
            if sc_world::shapes::variant(self.below_value).map_or_else(
                || sc_world::thermal::properties(self.below_value).transparent,
                |shape| shape.transparent_faces[4],
            ) {
                p.splash = false;
            }
        }
    }
    pub fn simulate(
        &mut self,
        world: &impl World,
        time: f64,
        dt: f32,
        camera: Vec3,
        forward: Vec3,
    ) -> Vec<Splash> {
        let mut splashes = Vec::new();
        if time - self.last_update > 1. || (self.last_sky - world.sky()).abs() > 0.1 {
            self.last_update = time;
            self.last_sky = world.sky();
            let shaft = world.shaft(self.point);
            self.intensity = shaft.intensity;
            self.y_limit = shaft.y_limit;
            self.top_value = world.value(bevy::math::IVec3::new(
                self.point.x,
                shaft.y_limit - 1,
                self.point.y,
            ));
            self.below_value = world.value(bevy::math::IVec3::new(
                self.point.x,
                shaft.y_limit - 2,
                self.point.y,
            ));
            if self.kind != shaft.kind {
                self.needs_init = true;
            }
        }
        if !self.empty || (self.intensity > 0. && (self.y_limit as f32) < camera.y + 5.) {
            let v = Vec2::new(forward.x, forward.z).normalize();
            let v2 = Vec2::new(
                self.point.x as f32 + 0.5 - camera.x + 0.7 * v.x,
                self.point.y as f32 + 0.5 - camera.z + 0.7 * v.y,
            )
            .normalize();
            self.visible = v.dot(v2) > 0.5;
            if self.visible {
                if self.needs_init {
                    self.needs_init = false;
                    self.initialize(world);
                }
                let bottom = camera.y - 5.;
                let top = camera.y + 5.;
                let (from, to) = if let Some(last) = self.last_y {
                    if camera.y < last {
                        (bottom, last - 5.)
                    } else {
                        (last + 5., top)
                    }
                } else {
                    (bottom, top)
                };
                let count = (to - from) / 10. * 4. * self.intensity;
                let mut create =
                    count as i32 + i32::from(self.random.unit() < count - count as i32 as f32);
                self.last_y = Some(camera.y);
                self.to_create += 4. * self.intensity / 10. * self.average * dt;
                self.empty = true;
                let offset = if self.kind == 0 { 0. } else { 0.03 };
                for i in 0..4 {
                    if self.particles[i].active {
                        if self.particles[i].limit == 0.
                            && self.particles[i].position[1] <= self.y_limit as f32 + offset
                        {
                            self.raycast(i);
                        }
                        let p = &mut self.particles[i];
                        let hit = p.limit != 0. && p.position[1] <= p.limit + offset;
                        if !hit && p.position[1] >= bottom && p.position[1] <= top {
                            p.position[1] -= p.speed * dt;
                            self.empty = false;
                            continue;
                        }
                        p.active = false;
                        if p.splash && hit && (self.kind != 0 || self.random.unit() < 0.5) {
                            splashes.push(Splash {
                                kind: self.kind,
                                value: self.top_value,
                                position: Vec3::new(p.position[0], p.limit + offset, p.position[2]),
                                size: self.size,
                                slot: p.slot,
                            });
                        }
                    } else if create > 0 {
                        let pos = [
                            self.point.x as f32 + self.float(0., 1.),
                            self.float(from, to),
                            self.point.y as f32 + self.float(0., 1.),
                        ];
                        let p = &mut self.particles[i];
                        p.position = pos;
                        p.active = pos[1] >= self.y_limit as f32;
                        p.limit = 0.;
                        create -= 1;
                    } else if self.to_create >= 1. {
                        let pos = [
                            self.point.x as f32 + self.float(0., 1.),
                            self.float(top - self.average * dt, top),
                            self.point.y as f32 + self.float(0., 1.),
                        ];
                        let p = &mut self.particles[i];
                        p.position = pos;
                        p.active = pos[1] >= self.y_limit as f32;
                        p.limit = 0.;
                        self.to_create -= 1.;
                    }
                }
                self.to_create -= self.to_create.floor();
            } else {
                self.needs_init = true;
            }
        }
        splashes
    }
    pub fn vertices(&self, camera: Vec3, forward: Vec3, color: [u8; 4]) -> Vec<Vertex> {
        let mut vertices = Vec::new();
        if !self.visible || self.empty {
            return vertices;
        }
        let right = forward.cross(Vec3::Y).normalize();
        let up = if self.kind == 0 {
            Vec3::Y
        } else {
            forward.cross(right).normalize()
        };
        let dx = right * self.size.x;
        let dy = up * self.size.y;
        let offsets = if self.kind == 0 {
            vec![-dx - dy, dx - dy, dy]
        } else {
            vec![-dx - dy, dx - dy, dx + dy, -dx + dy]
        };
        for p in &self.particles {
            if p.active {
                let fade = (0.6 * (camera.y + 5. - p.position[1])).min(1.);
                let tint = color.map(|c| (f32::from(c) * fade).clamp(0., 255.) as u8);
                for (i, offset) in offsets.iter().enumerate() {
                    vertices.push(Vertex {
                        p: (Vec3::from_array(p.position) + offset).to_array(),
                        uv: p.uv[i],
                        color: tint,
                    });
                }
            }
        }
        vertices
    }
}
pub fn verify() -> Result<serde_json::Value, String> {
    #[derive(Deserialize, Debug, PartialEq)]
    struct Snapshot {
        kind: u8,
        particles: [Particle; 4],
        visible: bool,
        empty: bool,
        last_y: Option<f32>,
        to_create: f32,
        last_update: f64,
        last_sky: f32,
        needs_init: bool,
        random: u64,
        vertices: Vec<Vertex>,
    }
    #[derive(Deserialize)]
    struct Frame {
        time: f64,
        camera: [f32; 3],
        forward: [f32; 3],
        intensity: f32,
        season_temperature: i32,
        #[serde(flatten)]
        state: Snapshot,
    }
    #[derive(Deserialize)]
    struct Case {
        name: String,
        initial_kind: u8,
        seed: u32,
        dt: f32,
        top: i32,
        top_value: u32,
        below_value: u32,
        sky: f32,
        color: [u8; 4],
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Reference {
        cases: Vec<Case>,
    }
    struct Scene {
        kind: u8,
        intensity: f32,
        top: i32,
        value: u32,
        below_value: u32,
        sky: f32,
    }
    impl World for Scene {
        fn shaft(&self, _: IVec2) -> Shaft {
            Shaft {
                kind: self.kind,
                intensity: self.intensity,
                y_limit: self.top + 1,
            }
        }
        fn value(&self, p: bevy::math::IVec3) -> u32 {
            if p.x == 0 && p.z == 0 && p.y == self.top {
                self.value
            } else if p.x == 0 && p.z == 0 && p.y == self.top - 1 {
                self.below_value
            } else {
                0
            }
        }
        fn sky(&self) -> f32 {
            self.sky
        }
    }
    let data: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        &sc_core::test_fixtures::include_fixture_bytes!("precipitation24/reference.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut frames = 0;
    let mut vertices = 0;
    for case in &data.cases {
        let mut world = Scene {
            kind: case.initial_kind,
            intensity: 1.,
            top: case.top,
            value: case.top_value,
            below_value: case.below_value,
            sky: case.sky,
        };
        let mut pool = Pool::new(&world, IVec2::ZERO, case.seed);
        for (i, f) in case.frames.iter().enumerate() {
            world.intensity = f.intensity;
            world.kind = u8::from(f.season_temperature == -24);
            let camera = Vec3::from_array(f.camera);
            let forward = Vec3::from_array(f.forward);
            let _ = pool.simulate(&world, f.time, case.dt, camera, forward);
            let actual = Snapshot {
                kind: pool.kind,
                particles: pool.particles.clone(),
                visible: pool.visible,
                empty: pool.empty,
                last_y: pool.last_y,
                to_create: pool.to_create,
                last_update: pool.last_update,
                last_sky: pool.last_sky,
                needs_init: pool.needs_init,
                random: pool.random.state(),
                vertices: pool.vertices(camera, forward, case.color),
            };
            frames += 1;
            vertices += actual.vertices.len();
            if actual != f.state && differences.len() < 12 {
                differences.push(format!("{} {i}: {actual:?} != {:?}", case.name, f.state));
            }
        }
    }
    Ok(
        serde_json::json!({"cases":data.cases.len(),"frames":frames,"vertices":vertices,"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_rain_snow_shaft_state_and_vertices() {
        let report = super::verify().unwrap();
        assert_eq!(report["differences"], serde_json::json!([]), "{report}");
    }
}
