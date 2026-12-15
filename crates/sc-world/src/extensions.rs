//! An enabled boolean option requires its registered capability version.
//! Absence means off. Never derive saved state from the installed plugins.
use std::{collections::BTreeMap, sync::OnceLock};

pub type Capabilities = BTreeMap<String, u32>;
pub const INCOMPATIBLE: &str = "ui-server-extension-required";

#[derive(Debug, PartialEq, Eq)]
pub struct WorldOption {
    pub id: &'static str,
    pub version: u32,
    pub default_on: bool,
    pub label: &'static str,
    pub description: &'static str,
}

impl WorldOption {
    pub fn enabled(&self, options: &Capabilities) -> bool {
        options.get(self.id) == Some(&self.version)
    }

    pub fn toggle(&self, options: &mut Capabilities) {
        if self.enabled(options) {
            options.remove(self.id);
        } else if !options.contains_key(self.id) {
            options.insert(self.id.into(), self.version);
        }
    }
}

static OPTIONS: OnceLock<&[WorldOption]> = OnceLock::new();

pub fn register(options: &'static [WorldOption]) {
    let registered = OPTIONS.get_or_init(|| {
        for (i, option) in options.iter().enumerate() {
            assert!(!option.id.is_empty() && option.version > 0);
            assert!(!options[..i].iter().any(|other| other.id == option.id));
        }
        options
    });
    assert_eq!(*registered, options);
}

pub fn options() -> &'static [WorldOption] {
    OPTIONS.get().copied().unwrap_or_default()
}

fn collect(options: impl Iterator<Item = &'static WorldOption>) -> Capabilities {
    options.map(|o| (o.id.to_owned(), o.version)).collect()
}

pub fn capabilities() -> Capabilities {
    collect(options().iter())
}

pub fn defaults() -> Capabilities {
    collect(options().iter().filter(|o| o.default_on))
}

fn installed(id: &str, version: u32) -> bool {
    options().iter().any(|o| o.id == id && o.version == version)
}

pub fn require_installed(required: &Capabilities) -> Result<(), &'static str> {
    if required.iter().all(|(id, v)| installed(id, *v)) {
        Ok(())
    } else {
        Err(INCOMPATIBLE)
    }
}

pub fn require(required: &Capabilities, offered: &Capabilities) -> Result<(), &'static str> {
    if required
        .iter()
        .all(|(id, version)| offered.get(id) == Some(version))
    {
        Ok(())
    } else {
        Err(INCOMPATIBLE)
    }
}

/// Unknown entries may round-trip, but edits may only change installed options.
pub fn validate_edit(before: &Capabilities, after: &Capabilities) -> Result<(), &'static str> {
    for (id, version) in before.iter().chain(after) {
        if before.get(id) != after.get(id) && !installed(id, *version) {
            return Err(INCOMPATIBLE);
        }
    }
    Ok(())
}
