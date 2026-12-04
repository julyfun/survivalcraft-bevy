//! Original delay packing, connectors and bounded transient signal history.
//! No window, transport, language or renderer dependencies.
use std::collections::BTreeMap;
pub const IDS: [u16; 2] = [145, 224];
pub fn supported(value: u32) -> bool {
    IDS.contains(&((value & 1023) as u16))
}
pub fn parameter(value: u32) -> u8 {
    ((value >> 19) & 255) as u8
}
pub fn set_parameter(value: u32, delay: u32) -> u32 {
    crate::electricity::set_data(value, ((value >> 14) & !8160) | ((delay & 255) << 5))
}
pub fn connector(value: u32, mount: u8, face: u8) -> Option<u8> {
    if mount != crate::logic_gates::mounted_face(value) {
        return None;
    }
    match crate::electricity::connector_direction(mount, (value >> 14 & 3) as u8, face) {
        Some(2) => Some(0),
        Some(0 | 4) => Some(1),
        _ => None,
    }
}
#[derive(Clone, Debug)]
pub struct Timing {
    configured: Option<u8>,
    cached: Option<i32>,
    last_calculation: i32,
    pub output: f32,
    last_stored: f32,
    history: BTreeMap<i32, f32>,
}
impl Timing {
    pub fn new(value: u32) -> Self {
        Self {
            configured: (value & 1023 == 224).then(|| parameter(value)),
            cached: None,
            last_calculation: 0,
            output: 0.,
            last_stored: 0.,
            history: BTreeMap::new(),
        }
    }
    pub fn requires_predecessors(&self, step: i32) -> bool {
        self.configured.is_none()
            && (self.cached.is_none() || step.saturating_sub(self.last_calculation) > 50)
    }
    pub fn delay(&mut self, step: i32, predecessors: usize) -> i32 {
        if let Some(delay) = self.configured {
            return i32::from(delay);
        }
        if let Some(delay) = self.cached
            && !self.requires_predecessors(step)
        {
            return delay;
        }
        let delay = [20, 80, 400][predecessors.min(2)];
        self.cached = Some(delay);
        self.last_calculation = step;
        delay
    }
    /// Return the one future step that must be queued. A full history drops the
    /// edge while remembering its input, exactly like the original element.
    pub fn advance(&mut self, step: i32, input: f32, delay: i32) -> Option<i32> {
        if delay <= 0 {
            self.output = input;
            return None;
        }
        if let Some(value) = self.history.remove(&step) {
            self.output = value;
        }
        if input != self.last_stored {
            self.last_stored = input;
            if self.history.len() < 300 {
                let due = step + delay;
                self.history.insert(due, input);
                return Some(due);
            }
        }
        None
    }
    #[cfg(test)]
    pub fn pending(&self) -> usize {
        self.history.len()
    }
}
#[cfg(test)]
#[path = "delay_gates_tests.rs"]
mod tests;
