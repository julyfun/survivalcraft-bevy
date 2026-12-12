//! Bounded, revisioned light replica codec; no simulation decisions or device input.
use serde::{Deserialize, Serialize};
/// Independent light revisions never invalidate observed block targets.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Packet {
    pub key: [i32; 2],
    pub revision: u64,
    pub terrain_revision: u64,
    pub data: String,
}
impl Packet {
    pub fn decode(&self) -> Result<crate::sections::LightSections, String> {
        if self.revision == 0 {
            return Err("Invalid authoritative chunk lighting".into());
        }
        crate::terrain_wire::decode_light(&self.data)
    }
}
impl crate::lighting::State {
    pub fn packet(&self, key: [i32; 2], terrain_revision: u64) -> Option<Packet> {
        if !self.ready(key) {
            return None;
        }
        let c = &self.chunks[&key];
        Some(Packet {
            key,
            revision: c.revision,
            terrain_revision,
            data: crate::terrain_wire::encode_light(&c.light.to_runs()),
        })
    }
}
