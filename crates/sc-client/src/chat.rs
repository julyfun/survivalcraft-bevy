//! Client-side chat history, overhead bubble state, and cross-platform scoped persistence.
use bevy::prelude::*;
use sc_world::{
    chat::HISTORY_CAP,
    protocol::{ChatScope, PlayerId},
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatEntry {
    pub sender: PlayerId,
    pub sender_name: String,
    pub scope: ChatScope,
    pub text: String,
}

#[derive(Resource, Default)]
pub struct ChatLog {
    storage_root: Option<PathBuf>,
    scope: Option<String>,
    pub entries: Vec<ChatEntry>,
    pub version: u64,
    pub epoch: u64,
    pub total_pushed: u64,
    pub bubbles: HashMap<PlayerId, (String, f64)>,
}

/// Non-reversible scope index derived from `(world_id, character_key)`.
/// Raw character keys never appear in file paths or storage keys.
pub fn scope_key(world_id: [u8; 16], token: &str) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&world_id);
    hasher.update(b":");
    hasher.update(token.to_ascii_lowercase().as_bytes());
    hasher.finalize().to_hex().to_string()
}

impl ChatLog {
    pub fn with_storage(root: PathBuf) -> Self {
        Self {
            storage_root: Some(root),
            ..Default::default()
        }
    }

    pub fn bind(&mut self, world_id: [u8; 16], token: &str) {
        if world_id == [0; 16] || token.is_empty() {
            self.clear_session();
            return;
        }
        let next = scope_key(world_id, token);
        if self.scope.as_deref() == Some(next.as_str()) {
            return;
        }
        self.bubbles.clear();
        self.entries = self.load(&next);
        trim_fifo(&mut self.entries);
        self.scope = Some(next);
        self.epoch = self.epoch.wrapping_add(1);
        self.total_pushed = self.entries.len() as u64;
        self.version = self.version.wrapping_add(1);
    }

    pub fn clear_session(&mut self) {
        self.scope = None;
        self.entries.clear();
        self.bubbles.clear();
        self.epoch = self.epoch.wrapping_add(1);
        self.total_pushed = 0;
        self.version = self.version.wrapping_add(1);
    }

    pub fn push(&mut self, now: f64, entry: ChatEntry) {
        let expire_before = now - f64::from(sc_world::chat::DISPLAY_DURATION);
        self.bubbles.retain(|_, (_, start)| *start >= expire_before);
        if matches!(entry.scope, ChatScope::Global) {
            self.bubbles.insert(
                entry.sender,
                (sc_world::chat::truncate_bubble(&entry.text), now),
            );
        }
        self.entries.push(entry);
        trim_fifo(&mut self.entries);
        self.total_pushed = self.total_pushed.wrapping_add(1);
        self.version = self.version.wrapping_add(1);
        if let Some(scope) = self.scope.clone() {
            self.save(&scope);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn load(&self, scope: &str) -> Vec<ChatEntry> {
        let Some(root) = &self.storage_root else {
            return Vec::new();
        };
        std::fs::read(root.join(format!("{scope}.json")))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn save(&self, scope: &str) {
        let Some(root) = &self.storage_root else {
            return;
        };
        let path = root.join(format!("{scope}.json"));
        if let Err(error) = sc_core::save::write_atomic(&path, &self.entries) {
            warn!("Cannot persist chat history: {error}");
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn load(&self, scope: &str) -> Vec<ChatEntry> {
        web::load(scope)
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    #[cfg(target_arch = "wasm32")]
    fn save(&self, scope: &str) {
        if let Ok(json) = serde_json::to_string(&self.entries) {
            web::save(scope, &json);
        }
    }
}

fn trim_fifo(entries: &mut Vec<ChatEntry>) {
    if entries.len() > HISTORY_CAP {
        let drop_count = entries.len() - HISTORY_CAP;
        entries.drain(0..drop_count);
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;

    pub fn load(scope: &str) -> Option<String> {
        let key = format!("sc_chat_{scope}");
        let window = js_sys::global().dyn_into::<js_sys::Object>().ok()?;
        let storage = js_sys::Reflect::get(&window, &JsValue::from_str("localStorage")).ok()?;
        let get = js_sys::Reflect::get(&storage, &JsValue::from_str("getItem"))
            .ok()?
            .dyn_into::<js_sys::Function>()
            .ok()?;
        get.call1(&storage, &JsValue::from_str(&key))
            .ok()?
            .as_string()
    }

    pub fn save(scope: &str, json: &str) {
        let key = format!("sc_chat_{scope}");
        let Ok(window) = js_sys::global().dyn_into::<js_sys::Object>() else {
            return;
        };
        let Ok(storage) = js_sys::Reflect::get(&window, &JsValue::from_str("localStorage")) else {
            return;
        };
        let Ok(set) = js_sys::Reflect::get(&storage, &JsValue::from_str("setItem"))
            .and_then(|f| f.dyn_into::<js_sys::Function>())
        else {
            return;
        };
        // Quota or private-browsing errors must not interrupt gameplay.
        let _ = set.call2(&storage, &JsValue::from_str(&key), &JsValue::from_str(json));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_isolates_world_and_character_without_exposing_raw_token() {
        let world_a = [1u8; 16];
        let world_b = [2u8; 16];
        let tok_a = "a".repeat(64);
        let tok_b = "b".repeat(64);
        let key_aa = scope_key(world_a, &tok_a);
        let key_aa_upper = scope_key(world_a, &tok_a.to_ascii_uppercase());
        let key_ab = scope_key(world_a, &tok_b);
        let key_ba = scope_key(world_b, &tok_a);
        assert_eq!(key_aa, key_aa_upper);
        assert_ne!(key_aa, key_ab);
        assert_ne!(key_aa, key_ba);
        assert!(!key_aa.contains(&tok_a[..16]));
    }

    #[test]
    fn history_caps_fifo_and_persists_per_scope() {
        let dir = tempfile::tempdir().unwrap();
        let world = [7u8; 16];
        let tok = "c".repeat(64);
        let mut log = ChatLog::with_storage(dir.path().to_path_buf());
        log.bind(world, &tok);
        for i in 0..(HISTORY_CAP + 5) {
            log.push(
                i as f64,
                ChatEntry {
                    sender: 1,
                    sender_name: "Alice".into(),
                    scope: ChatScope::Global,
                    text: format!("msg {i}"),
                },
            );
        }
        assert_eq!(log.entries.len(), HISTORY_CAP);
        assert_eq!(log.entries.first().unwrap().text, "msg 5");
        assert_eq!(
            log.entries.last().unwrap().text,
            format!("msg {}", HISTORY_CAP + 4)
        );
        let mut reloaded = ChatLog::with_storage(dir.path().to_path_buf());
        reloaded.bind(world, &tok);
        assert_eq!(reloaded.entries, log.entries);
    }
}
