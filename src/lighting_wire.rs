//! Bounded, revisioned light replica codec; no simulation decisions or device input.
use serde::{Deserialize, Serialize};
/// Independent light revisions never invalidate observed block targets.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Packet {
    pub key: [i32; 2],
    pub revision: u64,
    pub terrain_revision: u64,
    pub runs: Vec<(u32, u8)>,
    pub shafts: Vec<u32>,
}
impl Packet {
    pub fn validate(&self) -> Result<(), String> {
        let n = self.runs.iter().try_fold(0u32, |sum, (n, light)| {
            if *n == 0 || *light > 15 {
                None
            } else {
                sum.checked_add(*n)
            }
        });
        if self.revision == 0 || self.shafts.len() != 256 || n != Some(65536) {
            return Err("Invalid authoritative chunk lighting".into());
        }
        Ok(())
    }
}
impl crate::lighting::State {
    pub fn packet(&self, key: [i32; 2], terrain_revision: u64) -> Option<Packet> {
        if !self.ready(key) {
            return None;
        }
        let c = &self.chunks[&key];
        let mut runs: Vec<(u32, u8)> = Vec::new();
        for &v in &c.light {
            if let Some((n, _)) = runs.last_mut().filter(|(_, old)| *old == v) {
                *n += 1;
            } else {
                runs.push((1, v));
            }
        }
        Some(Packet {
            key,
            revision: c.revision,
            terrain_revision,
            runs,
            shafts: c.shafts.to_vec(),
        })
    }
}
