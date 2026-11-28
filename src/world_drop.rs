//! Source ViewWidget.DragDrop: request one or all; IInventory decides actual removal.
pub fn count(available: u32, single: bool, split: bool) -> u32 {
    if split {
        1
    } else if single {
        available.min(1)
    } else {
        available
    }
}
pub fn velocity(direction: [f32; 3]) -> [f32; 3] {
    direction.map(|v| v * 12.)
}
