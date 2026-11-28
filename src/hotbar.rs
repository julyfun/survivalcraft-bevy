//! Source inventory visibility/selection rules. No window, input device or renderer dependency.
use crate::inventory::{Inventory, Slot};
pub const MIN_VISIBLE: u8 = 7;
pub fn selected(index: i32, visible: u8) -> i32 {
    // MathUtils.Clamp also defines the source visible=0 edge (min exceeds max).
    if index < 0 {
        0
    } else if index > i32::from(visible) - 1 {
        i32::from(visible) - 1
    } else {
        index
    }
}
pub fn forward(yaw: f32) -> [f32; 3] {
    let half = yaw / 2.;
    let y = f64::from(half).sin() as f32;
    let w = f64::from(half).cos() as f32;
    [-2. * (y * w), 0., 2. * (y * y) - 1.]
}
impl Inventory {
    /// Original setters return immediately when unchanged; a Frame enables fixed-velocity drops.
    pub fn set_visible(&mut self, requested: i32, active: &mut i32, frame: bool) -> Vec<Slot> {
        let count = requested.clamp(0, 10) as u8;
        if count == self.visible {
            return Vec::new();
        }
        self.visible = count;
        *active = selected(*active, count);
        let mut drops = Vec::new();
        if frame {
            for index in usize::from(count)..10 {
                let slot = self.slot(index);
                if slot.count > 0 {
                    let count = self.remove_slot(index, slot.count);
                    if count > 0 {
                        drops.push(Slot { count, ..slot });
                    }
                }
            }
        }
        drops
    }
}
