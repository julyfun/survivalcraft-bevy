//! Dedicated world discovery and authenticated administration.
use crate::{
    protocol::{PlayerId, VERSION},
    world_browser::Settings,
    world_rules::Rules,
};
use serde::{Deserialize, Serialize};
use std::time::SystemTime;

pub const DEFAULT_MAX_ONLINE_PLAYERS: u16 = 16;
pub const MAX_ONLINE_PLAYERS_LIMIT: u16 = 2048;
pub const MAX_PLAYER_NAME_LEN: usize = crate::world_browser::TEXT_LIMIT;
pub const MIN_PASSWORD_LEN: usize = 6;
pub const MAX_PASSWORD_LEN: usize = 128;

pub fn valid_max_players(value: u16) -> bool {
    (1..=MAX_ONLINE_PLAYERS_LIMIT).contains(&value)
}
pub fn default_max_players() -> u16 {
    DEFAULT_MAX_ONLINE_PLAYERS
}
#[allow(clippy::trivially_copy_pass_by_ref)]
pub(crate) fn is_default_max_players(value: &u16) -> bool {
    *value == DEFAULT_MAX_ONLINE_PLAYERS
}

pub fn valid_password(password: &str) -> bool {
    password.chars().count() >= MIN_PASSWORD_LEN && password.len() <= MAX_PASSWORD_LEN
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum JoinAccess {
    NotAllowed,
    #[default]
    Allowed,
    PasswordRequired,
}

impl JoinAccess {
    pub const ALL: [Self; 3] = [Self::Allowed, Self::PasswordRequired, Self::NotAllowed];

    pub fn is_allowed(&self) -> bool {
        *self == Self::Allowed
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum JoinPolicy {
    NotAllowed,
    #[default]
    Allowed,
    PasswordRequired { hash: String },
}

impl JoinPolicy {
    pub fn access(&self) -> JoinAccess {
        match self {
            Self::NotAllowed => JoinAccess::NotAllowed,
            Self::Allowed => JoinAccess::Allowed,
            Self::PasswordRequired { .. } => JoinAccess::PasswordRequired,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_update(
        current: &Self,
        access: JoinAccess,
        password: Option<&str>,
    ) -> Result<Self, String> {
        match access {
            JoinAccess::NotAllowed => Ok(Self::NotAllowed),
            JoinAccess::Allowed => Ok(Self::Allowed),
            JoinAccess::PasswordRequired => match password.filter(|p| !p.is_empty()) {
                Some(password) => Ok(Self::PasswordRequired {
                    hash: hash_password(password, "ui-server-join-password-length")?,
                }),
                None => match current {
                    Self::PasswordRequired { hash } => {
                        Ok(Self::PasswordRequired { hash: hash.clone() })
                    }
                    _ => Err("ui-server-join-password-required".into()),
                },
            },
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn verify(&self, password: Option<&str>) -> Result<(), String> {
        match self {
            Self::NotAllowed => Err("ui-server-join-not-allowed".into()),
            Self::Allowed => Ok(()),
            Self::PasswordRequired { hash } => {
                let password = password.ok_or("ui-server-join-password-required")?;
                verify_hash(hash, password, "ui-server-join-password-invalid")
            }
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Status {
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub capabilities: crate::extensions::Capabilities,
    pub version: u32,
    pub world: Option<WorldInfo>,
    pub challenge: Option<Challenge>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct WorldInfo {
    pub id: [u8; 16],
    pub rules: Rules,
    #[serde(default)]
    pub seed: String,
    pub save: Option<SaveSummary>,
    pub players: usize,
    pub character: Option<CharacterSummary>,
    pub managed: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mods: Vec<crate::mods::ModSummary>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SaveSummary {
    pub bytes: u64,
    pub saved_unix_seconds: i64,
}

impl SaveSummary {
    pub fn new(bytes: u64, saved: SystemTime) -> Self {
        let nanos = match saved.duration_since(SystemTime::UNIX_EPOCH) {
            Ok(after) => after.as_nanos() as i128,
            Err(before) => -(before.duration().as_nanos() as i128),
        };
        Self {
            bytes,
            saved_unix_seconds: nanos.div_euclid(1_000_000_000) as i64,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct CharacterSummary {
    pub id: PlayerId,
    pub name: String,
    pub female: bool,
    pub skin: String,
    pub level: f32,
    pub respawns: u64,
    pub online: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Challenge {
    pub key: [u8; 32],
    pub nonce: [u8; 32],
}

impl Status {
    pub fn new(world: Option<WorldInfo>, challenge: Option<Challenge>) -> Self {
        Self {
            version: VERSION,
            capabilities: crate::extensions::capabilities(),
            world,
            challenge,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub enum ManagementReply {
    Authenticated(Box<Status>),
    Created,
    Updated,
    Deleted,
    CharacterUpdated,
    Character(Option<CharacterSummary>),
    Characters(Vec<CharacterSummary>),
}

#[derive(Deserialize, Serialize)]
pub enum Action {
    Authenticate {
        world: Option<[u8; 16]>,
        password: String,
    },
    ListCharacters {
        world: [u8; 16],
        password: String,
    },
    DeleteSavedCharacter {
        world: [u8; 16],
        password: String,
        id: PlayerId,
    },
    Create {
        settings: Box<Settings>,
        password: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        join_password: Option<String>,
    },
    Edit {
        world: [u8; 16],
        rules: Rules,
        set_year: bool,
        password: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        join_password: Option<String>,
    },
    DeleteWorld {
        world: [u8; 16],
        password: String,
    },
    InspectCharacter {
        world: [u8; 16],
        token: String,
    },
    DeleteCharacter {
        world: [u8; 16],
        token: String,
    },
    EditCharacter {
        world: [u8; 16],
        token: String,
        name: String,
        female: bool,
        skin: String,
    },
}

#[derive(Deserialize, Serialize)]
struct Sealed<T> {
    nonce: [u8; 32],
    payload: T,
}

pub fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
    Ok(bytes)
}

fn seal_payload<T: Serialize>(challenge: Challenge, payload: T) -> Result<Vec<u8>, String> {
    use rand_chacha::rand_core::SeedableRng;
    let envelope = Sealed {
        nonce: challenge.nonce,
        payload,
    };
    let bytes = serde_json::to_vec(&envelope).map_err(|error| error.to_string())?;
    crypto_box::PublicKey::from(challenge.key)
        .seal(&mut rand_chacha::ChaCha20Rng::from_seed(random()?), &bytes)
        .map_err(|_| "Cannot protect management request".into())
}

pub fn seal(challenge: Challenge, action: Action) -> Result<Vec<u8>, String> {
    seal_payload(challenge, action)
}

pub fn seal_join_password(challenge: Challenge, password: &str) -> Result<Vec<u8>, String> {
    seal_payload(challenge, password)
}

#[cfg(not(target_arch = "wasm32"))]
pub struct ServerKey(crypto_box::SecretKey);

#[cfg(not(target_arch = "wasm32"))]
impl ServerKey {
    pub fn open(save: &std::path::Path) -> Result<Self, String> {
        let path = save.with_extension("server-key");
        let key = match std::fs::read(&path) {
            Ok(bytes) => bytes.try_into().map_err(|_| "Invalid server key")?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let key = random()?;
                sc_core::save::write_bytes_atomic(&path, &key)?;
                key
            }
            Err(error) => return Err(error.to_string()),
        };
        Ok(Self(crypto_box::SecretKey::from(key)))
    }

    pub fn challenge(&self) -> Result<Challenge, String> {
        Ok(Challenge {
            key: self.0.public_key().to_bytes(),
            nonce: random()?,
        })
    }

    fn open_payload<T: serde::de::DeserializeOwned>(
        &self,
        challenge: Option<Challenge>,
        bytes: &[u8],
    ) -> Result<T, String> {
        let challenge = challenge.ok_or("Request a management challenge first")?;
        if bytes.len() > 8192 {
            return Err("Management request too large".into());
        }
        let bytes = self
            .0
            .unseal(bytes)
            .map_err(|_| "Invalid management request")?;
        let envelope =
            serde_json::from_slice::<Sealed<T>>(&bytes).map_err(|_| "Invalid management request")?;
        if envelope.nonce != challenge.nonce {
            return Err("Expired management challenge".into());
        }
        Ok(envelope.payload)
    }

    pub fn open_request(
        &self,
        challenge: Option<Challenge>,
        bytes: &[u8],
    ) -> Result<Action, String> {
        self.open_payload(challenge, bytes)
    }

    pub fn open_join_password(
        &self,
        challenge: Option<Challenge>,
        bytes: &[u8],
    ) -> Result<String, String> {
        self.open_payload(challenge, bytes)
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Identity {
    pub id: [u8; 16],
    #[serde(default)]
    pub join_policy: JoinPolicy,
    pub next_player: u64,
}

impl Identity {
    pub fn create(next_player: u64) -> Result<Self, String> {
        Self::with_id(random()?, next_player)
    }

    pub fn with_id(id: [u8; 16], next_player: u64) -> Result<Self, String> {
        Ok(Self {
            id,
            join_policy: JoinPolicy::Allowed,
            next_player,
        })
    }

    pub fn check(&self, id: [u8; 16]) -> Result<(), String> {
        if id == self.id {
            Ok(())
        } else {
            Err("ui-server-world-changed".into())
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn hash_password(password: &str, length_error: &'static str) -> Result<String, String> {
    use argon2::{Argon2, PasswordHasher, password_hash::SaltString};
    if !valid_password(password) {
        return Err(length_error.into());
    }
    let salt = SaltString::encode_b64(&random::<16>()?).map_err(|error| error.to_string())?;
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|error| error.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn verify_hash(hash: &str, password: &str, invalid_error: &'static str) -> Result<(), String> {
    use argon2::{Argon2, PasswordHash, PasswordVerifier};
    let hash = PasswordHash::new(hash).map_err(|_| "Invalid password hash")?;
    if password.len() <= MAX_PASSWORD_LEN
        && Argon2::default()
            .verify_password(password.as_bytes(), &hash)
            .is_ok()
    {
        Ok(())
    } else {
        Err(invalid_error.into())
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone)]
pub struct AdminPassword {
    hash: String,
    last_failure: Option<std::time::Instant>,
}

#[cfg(not(target_arch = "wasm32"))]
impl AdminPassword {
    pub fn new(password: &str) -> Result<Self, String> {
        Ok(Self {
            hash: hash_password(
                password,
                "Invalid admin password: expected at least 6 characters and at most 128 bytes",
            )?,
            last_failure: None,
        })
    }

    pub fn authorize_management(&mut self, password: &str) -> Result<(), String> {
        if self
            .last_failure
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(1))
        {
            return Err("ui-server-management-retry".into());
        }
        verify_hash(&self.hash, password, "ui-server-password-invalid")
            .inspect_err(|_| self.last_failure = Some(std::time::Instant::now()))
    }
}

pub fn valid_name(value: &str) -> bool {
    let name = value.trim();
    !name.is_empty()
        && name.chars().count() <= MAX_PLAYER_NAME_LEN
        && value.chars().all(crate::world_rules::valid_name_char)
}

pub fn normalize_token(value: &str) -> Option<String> {
    let token = value.trim();
    (token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| token.to_ascii_lowercase())
}

pub fn mask_token(token: &str) -> String {
    match normalize_token(token) {
        Some(t) => format!("{}****{}", &t[..4], &t[t.len() - 4..]),
        None => "****".into(),
    }
}

pub fn world_id_hex(id: [u8; 16]) -> String {
    let mut hex = String::with_capacity(32);
    for byte in id {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn save_summary_preserves_bytes_and_floors_unix_seconds() {
        use std::time::Duration;

        for (time, seconds) in [
            (SystemTime::UNIX_EPOCH - Duration::from_millis(1), -1),
            (SystemTime::UNIX_EPOCH + Duration::from_millis(1999), 1),
        ] {
            let summary = SaveSummary::new(u64::MAX, time);
            assert_eq!(summary.saved_unix_seconds, seconds);
            assert_eq!(summary.bytes, u64::MAX);
        }
    }

    #[test]
    fn unicode_names_are_single_line() {
        use crate::world_rules::valid_name as world_name;
        let name = "世界🌍!".repeat(8);
        assert!(valid_name(&format!(" {name} ")));
        assert!(world_name(&name));
        assert!(!world_name("\u{3000}世界"));
        assert!(!world_name("世界 "));
        let long = format!("{name}!");
        for invalid in ["", " ", "a\tb", "a\0b", "a\u{2028}b", "a\u{2029}b", &long] {
            assert!(!valid_name(invalid));
            assert!(!world_name(invalid));
        }
    }

    #[test]
    fn password_length_limit_is_six_to_128() {
        assert!(!valid_password("12345"));
        assert!(!valid_password("密码"));
        assert!(valid_password("密码一二三四"));
        assert!(valid_password("123456"));
        assert!(valid_password(&"a".repeat(128)));
        assert!(!valid_password(&"a".repeat(129)));
        assert!(AdminPassword::new("12345").is_err());
        assert!(AdminPassword::new("123456").is_ok());
    }

    #[test]
    fn join_policy_transitions_and_verification() {
        let mut policy = JoinPolicy::Allowed;
        assert_eq!(policy.verify(None), Ok(()));

        assert_eq!(
            JoinPolicy::from_update(&policy, JoinAccess::PasswordRequired, None).unwrap_err(),
            "ui-server-join-password-required"
        );
        assert_eq!(
            JoinPolicy::from_update(&policy, JoinAccess::PasswordRequired, Some("12345"))
                .unwrap_err(),
            "ui-server-join-password-length"
        );

        policy = JoinPolicy::from_update(&policy, JoinAccess::PasswordRequired, Some("secret"))
            .unwrap();
        assert_eq!(policy.access(), JoinAccess::PasswordRequired);
        assert_eq!(
            policy.verify(None).unwrap_err(),
            "ui-server-join-password-required"
        );
        assert_eq!(
            policy.verify(Some("wrong1")).unwrap_err(),
            "ui-server-join-password-invalid"
        );
        assert_eq!(policy.verify(Some("secret")), Ok(()));

        // Empty password preserves existing hash when staying PasswordRequired.
        let kept = JoinPolicy::from_update(&policy, JoinAccess::PasswordRequired, Some("")).unwrap();
        assert_eq!(kept, policy);

        // Switching away clears the hash.
        let open = JoinPolicy::from_update(&policy, JoinAccess::NotAllowed, None).unwrap();
        assert_eq!(open, JoinPolicy::NotAllowed);
        assert_eq!(
            open.verify(Some("secret")).unwrap_err(),
            "ui-server-join-not-allowed"
        );
    }

    #[test]
    fn sealed_join_password_round_trips_and_checks_nonce() {
        let dir = tempfile::tempdir().unwrap();
        let key = ServerKey::open(&dir.path().join("world.server.json")).unwrap();
        let challenge = key.challenge().unwrap();
        let sealed = seal_join_password(challenge.clone(), "abc123").unwrap();
        assert_eq!(
            key.open_join_password(Some(challenge), &sealed).unwrap(),
            "abc123"
        );
        let other_challenge = key.challenge().unwrap();
        assert!(key.open_join_password(Some(other_challenge), &sealed).is_err());
    }
}
