//! Fallible, cached loading of the original game's embedded data.
use serde::de::DeserializeOwned;
use std::sync::OnceLock;

type Validator<T> = fn(&T) -> Result<(), &'static str>;

pub struct Json<T> {
    name: &'static str,
    source: &'static [u8],
    check: Option<Validator<T>>,
    data: OnceLock<Result<T, String>>,
}

impl<T: DeserializeOwned> Json<T> {
    pub const fn new(name: &'static str, source: &'static [u8]) -> Self {
        Self {
            name,
            source,
            check: None,
            data: OnceLock::new(),
        }
    }

    pub const fn checked(mut self, check: Validator<T>) -> Self {
        self.check = Some(check);
        self
    }

    pub fn get(&self) -> Result<&T, &str> {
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

    pub fn validate(&self) -> Result<(), &str> {
        self.get().map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
