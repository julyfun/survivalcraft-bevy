//! Entity model profiles loaded from the original database XML.
use bevy::prelude::Resource;
use std::sync::Arc;

#[derive(Resource, Clone)]
pub struct Profiles {
    pub quadrupeds: Arc<crate::quadruped::Data>,
    pub flightless: Arc<crate::flightless::Data>,
    pub birds: Arc<crate::bird_profile::Profiles>,
    pub fish: Arc<crate::fish_profile::Profiles>,
}

impl Profiles {
    pub fn load() -> Result<Self, String> {
        static DATA: std::sync::OnceLock<Result<Profiles, String>> = std::sync::OnceLock::new();
        DATA.get_or_init(|| Self::from_database(crate::body_profile::original_database()?))
            .clone()
    }

    pub fn from_database(doc: &roxmltree::Document<'_>) -> Result<Self, String> {
        Ok(Self {
            quadrupeds: Arc::new(crate::quadruped::data().clone()),
            flightless: Arc::new(crate::flightless::data().clone()),
            birds: Arc::new(crate::bird_profile::from_database(
                doc,
                include_str!("../../../data/bird_bones24.json"),
            )?),
            fish: Arc::new(crate::fish_profile::from_database(doc)?),
        })
    }
}
