//! Original registered creative values in stable DisplayOrder, including variant categories.
use serde::Deserialize;
use std::sync::OnceLock;

pub const COUNT: u32 = 9999;
pub const CAPACITY: u32 = 99980001;
#[derive(Deserialize)]
pub struct Entry {
    pub value: u32,
    pub category: String,
    pub name: String,
    pub texture_slot: u32,
    pub tint: [u8; 4],
}
#[derive(Deserialize)]
pub struct Catalog {
    pub categories: Vec<String>,
    pub non_duplicable: Vec<u32>,
    pub entries: Vec<Entry>,
}
pub fn catalog() -> &'static Catalog {
    static DATA: OnceLock<Catalog> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(include_str!("data/creative24.json")).unwrap())
}
pub fn non_duplicable(value: u32) -> bool {
    catalog().non_duplicable.contains(&(value & 1023))
}
pub fn indices(category: usize) -> Vec<usize> {
    let data = catalog();
    let Some(name) = data.categories.get(category) else {
        return Vec::new();
    };
    if name == "User" {
        return (10..26).collect();
    }
    data.entries
        .iter()
        .enumerate()
        .filter(|(_, e)| &e.category == name)
        .map(|(i, _)| 26 + i)
        .collect()
}
pub fn pages(category: usize) -> usize {
    indices(category).len().div_ceil(32)
}
pub fn page_slots(category: usize, page: usize) -> Vec<usize> {
    indices(category)
        .into_iter()
        .skip(page.saturating_mul(32))
        .take(32)
        .collect()
}
