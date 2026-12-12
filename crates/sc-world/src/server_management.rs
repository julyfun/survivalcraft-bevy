//! Dedicated world discovery and authenticated administration.
use crate::{
    protocol::VERSION,
    world_browser::Settings,
    world_rules::Rules,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Status {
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
    pub players: usize,
    pub joined: bool,
    #[serde(default)]
    pub character_name: Option<String>,
    #[serde(default)]
    pub character_female: bool,
    #[serde(default)]
    pub character_skin: String,
    pub managed: bool,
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
            world,
            challenge,
        }
    }
}

#[derive(Deserialize, Serialize)]
pub enum Action {
    Create {
        settings: Box<Settings>,
        password: String,
    },
    Edit {
        world: [u8; 16],
        rules: Option<Rules>,
        password: Option<String>,
        #[serde(default)]
        character: Option<CharacterRename>,
    },
    DeleteWorld {
        world: [u8; 16],
        password: String,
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
pub struct CharacterRename {
    pub token: String,
    pub name: String,
}

#[derive(Deserialize, Serialize)]
struct Request {
    nonce: [u8; 32],
    action: Action,
}

pub fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
    Ok(bytes)
}

pub fn seal(challenge: Challenge, action: Action) -> Result<Vec<u8>, String> {
    use rand_chacha::rand_core::SeedableRng;
    let request = Request {
        nonce: challenge.nonce,
        action,
    };
    let bytes = serde_json::to_vec(&request).map_err(|error| error.to_string())?;
    crypto_box::PublicKey::from(challenge.key)
        .seal(&mut rand_chacha::ChaCha20Rng::from_seed(random()?), &bytes)
        .map_err(|_| "Cannot protect management request".into())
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

    pub fn open_request(
        &self,
        challenge: Option<Challenge>,
        bytes: &[u8],
    ) -> Result<Action, String> {
        let challenge = challenge.ok_or("Request a management challenge first")?;
        if bytes.len() > 8192 {
            return Err("Management request too large".into());
        }
        let bytes = self
            .0
            .unseal(bytes)
            .map_err(|_| "Invalid management request")?;
        let request =
            serde_json::from_slice::<Request>(&bytes).map_err(|_| "Invalid management request")?;
        if request.nonce != challenge.nonce {
            return Err("Expired management challenge".into());
        }
        Ok(request.action)
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Identity {
    pub id: [u8; 16],
    pub admin_hash: Option<String>,
    pub next_player: u64,
}

#[cfg(not(target_arch = "wasm32"))]
impl Identity {
    pub fn create(password: Option<&str>, next_player: u64) -> Result<Self, String> {
        let admin_hash = password.map(Self::hash_password).transpose()?;
        Ok(Self {
            id: random()?,
            admin_hash,
            next_player,
        })
    }

    pub fn hash_password(password: &str) -> Result<String, String> {
        use argon2::{Argon2, PasswordHasher, password_hash::SaltString};
        if !(8..=128).contains(&password.len()) {
            return Err("ui-server-password-length".into());
        }
        let salt = SaltString::encode_b64(&random::<16>()?).map_err(|error| error.to_string())?;
        Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map(|hash| hash.to_string())
            .map_err(|error| error.to_string())
    }

    pub fn authorize(&self, id: [u8; 16], password: &str) -> Result<(), String> {
        use argon2::{Argon2, PasswordHash, PasswordVerifier};
        self.check(id)?;
        let hash = self
            .admin_hash
            .as_ref()
            .ok_or("ui-server-password-unconfigured")?;
        let hash = PasswordHash::new(hash).map_err(|_| "Invalid password hash")?;
        if password.len() <= 128
            && Argon2::default()
                .verify_password(password.as_bytes(), &hash)
                .is_ok()
        {
            Ok(())
        } else {
            Err("ui-server-password-invalid".into())
        }
    }

    pub fn check(&self, id: [u8; 16]) -> Result<(), String> {
        if id == self.id {
            Ok(())
        } else {
            Err("ui-server-world-changed".into())
        }
    }
}

pub fn valid_name(value: &str) -> bool {
    let name = value.trim();
    !name.is_empty() && name.chars().count() <= 32 && !name.chars().any(char::is_control)
}
