pub use crate::inventory::Inventory;

#[derive(Default)]
pub struct Bench {
    pub position: Option<[i32; 3]>,
    pub target: Option<crate::protocol::BenchTarget>,
    pub furnace: bool,
    pub chest: bool,
}
