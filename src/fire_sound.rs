//! Original FireBlockBehavior's copy/cursor/remainder sound scan, per listening client.
use bevy::math::{IVec3, Vec3};
#[derive(Default)]
pub struct Scan {
    slots: Vec<Option<[i32; 3]>>,
    free: Vec<usize>,
    pub copy: Vec<[i32; 3]>,
    pub index: usize,
    pub remainder: f32,
    pub intensity: f32,
    pub volume: f32,
}
impl Scan {
    pub fn points(&self) -> impl Iterator<Item = &[i32; 3]> {
        self.slots.iter().flatten()
    }
    pub fn set(&mut self, p: [i32; 3], enabled: bool) {
        let found = self.slots.iter().position(|v| *v == Some(p));
        match (found, enabled) {
            (Some(i), false) => {
                self.slots[i] = None;
                self.free.push(i);
            }
            (None, true) => {
                if let Some(i) = self.free.pop() {
                    self.slots[i] = Some(p);
                } else {
                    self.slots.push(Some(p));
                }
            }
            _ => {}
        }
    }
    pub fn reconcile(&mut self, points: &std::collections::BTreeSet<[i32; 3]>) {
        let gone: Vec<_> = self
            .points()
            .filter(|p| !points.contains(*p))
            .copied()
            .collect();
        for p in gone {
            self.set(p, false);
        }
        for &p in points {
            self.set(p, true);
        }
    }
    pub fn update(&mut self, dt: f32, listener: Vec3) {
        if self.copy.is_empty() {
            self.copy = self.points().copied().collect();
            self.index = 0;
            if self.copy.is_empty() {
                self.volume = 0.;
            }
        }
        if !self.copy.is_empty() {
            let scan = (dt * self.copy.len() as f32 + self.remainder).min(50.);
            let count = scan as usize;
            self.remainder = scan - count as f32;
            let end = (self.index + count).min(self.copy.len());
            while self.index < end {
                let p = self.copy[self.index];
                if self.points().any(|q| *q == p) {
                    let d = IVec3::from_array(p).as_vec3() - listener;
                    self.intensity += 1. / (d.x * d.x + d.y * d.y + d.z * d.z + 0.01);
                }
                self.index += 1;
            }
            if self.index >= self.copy.len() {
                self.volume = 0.75 * self.intensity;
                self.copy.clear();
                self.intensity = 0.;
            }
        }
    }
}
/// AmbientSounds.Update's real-time lerp, BaseSound's saturation and audible threshold.
pub fn mix(old: f32, target: f32, dt: f32, settings: f32) -> (f32, bool) {
    let volume = (old + (settings * target - old) * (3. * dt).clamp(0., 1.)).clamp(0., 1.);
    (volume, volume > 0.5 * (0.05 * settings))
}
