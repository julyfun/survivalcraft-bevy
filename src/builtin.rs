//! Fallible, cached loading of the original game's embedded data.
use serde::de::DeserializeOwned;
use std::sync::OnceLock;

type Validator<T> = fn(&T) -> Result<(), &'static str>;

pub(crate) struct Json<T> {
    name: &'static str,
    source: &'static [u8],
    check: Option<Validator<T>>,
    data: OnceLock<Result<T, String>>,
}

impl<T: DeserializeOwned> Json<T> {
    pub(crate) const fn new(name: &'static str, source: &'static [u8]) -> Self {
        Self {
            name,
            source,
            check: None,
            data: OnceLock::new(),
        }
    }

    pub(crate) const fn checked(mut self, check: Validator<T>) -> Self {
        self.check = Some(check);
        self
    }

    pub(crate) fn get(&self) -> Result<&T, &str> {
        self.data
            .get_or_init(|| {
                let data = serde_json::from_slice(self.source)
                    .map_err(|error| format!("Cannot decode {}: {error}", self.name))?;
                if let Some(check) = self.check {
                    check(&data).map_err(|error| format!("Invalid {}: {error}", self.name))?;
                }
                Ok(data)
            })
            .as_ref()
            .map_err(String::as_str)
    }

    pub(crate) fn validate(&self) -> Result<(), &str> {
        self.get().map(|_| ())
    }
}

pub(crate) fn validate_authority() -> Result<(), &'static str> {
    static VALID: OnceLock<Result<(), &'static str>> = OnceLock::new();
    *VALID.get_or_init(|| {
        crate::animal_eating::validate_metadata()?;
        crate::block_drops::validate_metadata()?;
        crate::creative::validate_metadata()?;
        crate::creature_behavior::validate_metadata()?;
        crate::creature_chase::validate_metadata()?;
        crate::creature_escape::validate_metadata()?;
        crate::creature_fear::validate_metadata()?;
        crate::creature_roaming::validate_metadata()?;
        crate::decoration::validate_metadata()?;
        crate::eggs::validate_metadata()?;
        crate::electricity::validate_metadata()?;
        crate::explosions::validate_metadata()?;
        crate::flightless::validate_metadata()?;
        crate::furnace::validate_metadata()?;
        crate::item_damage::validate_metadata()?;
        crate::lighting::validate_metadata()?;
        crate::locomotion::validate_metadata()?;
        crate::material_audio::validate_metadata()?;
        crate::milking::validate_metadata()?;
        crate::natural_spawn::validate_metadata()?;
        crate::navigation::validate_metadata()?;
        crate::pathfinding::validate_metadata()?;
        crate::pickables::validate_metadata()?;
        crate::quadruped::validate_metadata()?;
        crate::random_feed::validate_metadata()?;
        crate::thermal::validate_metadata()?;
        crate::underground::validate_metadata()
    })
}

#[cfg(feature = "client")]
pub(crate) fn validate_presentation() -> Result<(), &'static str> {
    crate::crafting_ui::validate_metadata()?;
    crate::item_lighting::validate_metadata()?;
    crate::item_models::validate_metadata()?;
    crate::vertex_light::validate_metadata()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_embedded_metadata_validates() {
        validate_authority().unwrap();
        #[cfg(feature = "client")]
        validate_presentation().unwrap();
    }

    #[test]
    fn metadata_reports_decode_and_validation_errors_with_the_table_name() {
        let malformed: Json<Vec<u32>> = Json::new("test numbers", b"false");
        assert!(
            malformed
                .validate()
                .unwrap_err()
                .starts_with("Cannot decode test numbers:")
        );
        let invalid: Json<Vec<u32>> = Json::new("test numbers", b"[0]").checked(|data| {
            if data.contains(&0) {
                Err("zero is reserved")
            } else {
                Ok(())
            }
        });
        assert_eq!(
            invalid.validate(),
            Err("Invalid test numbers: zero is reserved")
        );
        assert_eq!(
            invalid.validate(),
            Err("Invalid test numbers: zero is reserved")
        );
    }
}
