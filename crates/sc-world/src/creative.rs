//! Original registered creative values in stable DisplayOrder, including variant categories.
use crate::inventory::{HOT_SLOTS, SLOTS};
use sc_core::builtin::Json;
use serde::Deserialize;
use std::sync::LazyLock;

pub const COUNT: u32 = 9999;
pub const CAPACITY: u32 = 99980001;
const PAGE_SIZE: usize = 32;
#[derive(Clone, Deserialize)]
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
static DATA: Json<Catalog> = Json::new("creative metadata", include_bytes!("../../../data/creative24.json"));

pub fn validate_metadata() -> Result<(), &'static str> {
    DATA.validate()
}

pub fn catalog() -> &'static Catalog {
    static EMPTY: Catalog = Catalog {
        categories: Vec::new(),
        non_duplicable: Vec::new(),
        entries: Vec::new(),
    };
    static MERGED: LazyLock<Catalog> = LazyLock::new(|| {
        let base = DATA.get().unwrap_or(&EMPTY);
        let mut entries = base.entries.clone();
        entries.extend(crate::plugin_items::creative_entries());
        Catalog {
            categories: base.categories.clone(),
            non_duplicable: base.non_duplicable.clone(),
            entries,
        }
    });
    if crate::plugin_items::items().is_empty() {
        DATA.get().unwrap_or(&EMPTY)
    } else {
        &MERGED
    }
}
pub fn non_duplicable(value: u32) -> bool {
    catalog().non_duplicable.contains(&(value & 1023))
}
pub fn indices(category: usize) -> &'static [usize] {
    static BY_CATEGORY: LazyLock<Vec<Vec<usize>>> = LazyLock::new(|| {
        let data = catalog();
        let index = |name: &str| data.categories.iter().position(|c| c == name);
        let mut groups = vec![Vec::new(); data.categories.len()];
        for (i, entry) in data.entries.iter().enumerate() {
            if let Some(c) = index(&entry.category) {
                groups[c].push(SLOTS + i);
            }
        }
        if let Some(c) = index("User") {
            groups[c] = (HOT_SLOTS..SLOTS).collect();
        }
        groups
    });
    BY_CATEGORY.get(category).map_or(&[], Vec::as_slice)
}
pub fn pages(category: usize) -> usize {
    indices(category).len().div_ceil(PAGE_SIZE)
}
pub fn page_slots(category: usize, page: usize) -> &'static [usize] {
    indices(category).chunks(PAGE_SIZE).nth(page).unwrap_or(&[])
}
