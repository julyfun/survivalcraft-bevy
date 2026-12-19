//! Shared player sex, skin catalog, and asset path helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Skin {
    pub id: &'static str,
    pub name: &'static str,
    pub female: bool,
}

pub const SKINS: [Skin; 16] = [
    Skin { id: "HumanMale1", name: "Walter", female: false },
    Skin { id: "HumanMale2", name: "Basil", female: false },
    Skin { id: "HumanMale3", name: "Geoffrey", female: false },
    Skin { id: "HumanMale4", name: "Zachary", female: false },
    Skin { id: "HumanMale5", name: "Narayan", female: false },
    Skin { id: "HumanMale6", name: "Arthur", female: false },
    Skin { id: "HumanMale7", name: "Samuel", female: false },
    Skin { id: "HumanMale8", name: "Jin", female: false },
    Skin { id: "HumanFemale1", name: "Doris", female: true },
    Skin { id: "HumanFemale2", name: "Mabel", female: true },
    Skin { id: "HumanFemale3", name: "Ada", female: true },
    Skin { id: "HumanFemale4", name: "Shirley", female: true },
    Skin { id: "HumanFemale5", name: "Solveig", female: true },
    Skin { id: "HumanFemale6", name: "Parvati", female: true },
    Skin { id: "HumanFemale7", name: "Fatimah", female: true },
    Skin { id: "HumanFemale8", name: "Jacinta", female: true },
];

pub fn default_skin(female: bool) -> &'static str {
    if female { "HumanFemale1" } else { "HumanMale1" }
}

pub fn default_name(female: bool) -> &'static str {
    if female { "Doris" } else { "Walter" }
}

pub fn normalize_skin(skin: &str, female: bool) -> &'static str {
    SKINS
        .iter()
        .find(|entry| entry.female == female && entry.id.eq_ignore_ascii_case(skin))
        .map_or_else(|| default_skin(female), |entry| entry.id)
}

pub fn skin_name(skin: &str, female: bool) -> &'static str {
    let id = normalize_skin(skin, female);
    SKINS
        .iter()
        .find(|entry| entry.id == id)
        .map_or_else(|| default_name(female), |entry| entry.name)
}

pub fn skin_texture_by_id(id: &str) -> String {
    let valid = SKINS
        .iter()
        .find(|entry| entry.id.eq_ignore_ascii_case(id))
        .map_or("HumanMale1", |entry| entry.id);
    format!("Textures/Creatures/{valid}.png")
}

pub fn texture_path(skin: &str, female: bool) -> String {
    skin_texture_by_id(normalize_skin(skin, female))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Voice {
    pub pain: &'static str,
    pub moan: &'static str,
    pub puke: &'static str,
}

pub const fn voice(female: bool) -> Voice {
    if female {
        Voice {
            pain: "Audio/Creatures/FemalePain",
            moan: "Audio/Creatures/FemaleMoan",
            puke: "Audio/Creatures/FemalePuke",
        }
    } else {
        Voice {
            pain: "Audio/Creatures/MalePain",
            moan: "Audio/Creatures/MaleMoan",
            puke: "Audio/Creatures/MalePuke",
        }
    }
}
