//! Unified client message log, toast projection, overhead bubbles, and throttled persistence.
use bevy::prelude::*;
use sc_world::{
    chat::HISTORY_CAP,
    protocol::{ChatScope, PlayerId},
};
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, collections::HashMap, path::PathBuf};

pub const FLUSH_INTERVAL_SECS: f64 = 15.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageStyle {
    Transient,
    Blinking,
    Chat,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChatKind {
    System,
    Chat {
        sender: PlayerId,
        sender_name: String,
        skin: String,
        scope: ChatScope,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatEntry {
    pub kind: ChatKind,
    pub text: String,
}

impl ChatEntry {
    pub fn display_text(&self) -> Cow<'_, str> {
        match &self.kind {
            ChatKind::System => Cow::Borrowed(&self.text),
            ChatKind::Chat {
                sender_name, scope, ..
            } => Cow::Owned(sc_world::chat::format_message(
                sender_name,
                scope,
                &self.text,
            )),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Toast {
    pub id: u64,
    pub style: MessageStyle,
    pub start: f64,
    pub duration: f32,
    pub shade: u8,
}

#[derive(Resource, Default)]
pub struct ChatLog {
    storage_root: Option<PathBuf>,
    scope: Option<String>,
    pub entries: Vec<ChatEntry>,
    pub toasts: Vec<Toast>,
    pub epoch: u64,
    pub total_pushed: u64,
    pub bubbles: HashMap<PlayerId, (String, f64)>,
    dirty: bool,
    last_flush: Option<f64>,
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
        self.flush();
        self.bubbles.clear();
        self.toasts.clear();
        self.entries = self.load(&next);
        trim_fifo(&mut self.entries);
        self.scope = Some(next);
        self.epoch = self.epoch.wrapping_add(1);
        self.total_pushed = self.entries.len() as u64;
        self.dirty = false;
        self.last_flush = None;
    }

    pub fn clear_session(&mut self) {
        self.flush();
        self.scope = None;
        self.entries.clear();
        self.toasts.clear();
        self.bubbles.clear();
        self.epoch = self.epoch.wrapping_add(1);
        self.total_pushed = 0;
        self.dirty = false;
        self.last_flush = None;
    }

    pub fn entry(&self, id: u64) -> Option<&ChatEntry> {
        let base = self.total_pushed.checked_sub(self.entries.len() as u64)?;
        let index = usize::try_from(id.checked_sub(base)?).ok()?;
        self.entries.get(index)
    }

    pub fn push_system(&mut self, now: f64, text: String, blinking: bool) {
        let style = if blinking {
            MessageStyle::Blinking
        } else {
            MessageStyle::Transient
        };
        self.push_entry(
            now,
            ChatEntry {
                kind: ChatKind::System,
                text,
            },
            style,
        );
    }

    pub fn push_chat(
        &mut self,
        now: f64,
        sender: PlayerId,
        sender_name: String,
        skin: String,
        scope: ChatScope,
        text: String,
    ) {
        self.push_entry(
            now,
            ChatEntry {
                kind: ChatKind::Chat {
                    sender,
                    sender_name,
                    skin,
                    scope,
                },
                text,
            },
            MessageStyle::Chat,
        );
    }

    fn push_entry(&mut self, now: f64, entry: ChatEntry, style: MessageStyle) {
        if entry.text.is_empty() {
            return;
        }
        if let ChatKind::Chat {
            sender,
            scope: ChatScope::Global,
            ..
        } = &entry.kind
        {
            let expire_before = now - f64::from(sc_world::chat::DISPLAY_DURATION);
            self.bubbles.retain(|_, (_, start)| *start >= expire_before);
            self.bubbles.insert(
                *sender,
                (sc_world::chat::truncate_bubble(&entry.text), now),
            );
        }
        let duration = match style {
            MessageStyle::Blinking | MessageStyle::Chat => 6.,
            MessageStyle::Transient => {
                4. + (entry.text.chars().filter(|c| *c == '\n').count() as f32).min(4.)
            }
        };
        let id = self.total_pushed;
        self.entries.push(entry);
        trim_fifo(&mut self.entries);
        self.total_pushed = self.total_pushed.wrapping_add(1);
        self.toasts.push(Toast {
            id,
            style,
            start: now,
            duration,
            shade: 255,
        });
        self.prune_toasts(now);
        if self.scope.is_some() {
            self.dirty = true;
            if self.last_flush.is_none() {
                self.last_flush = Some(now);
                if cfg!(target_arch = "wasm32") {
                    self.flush();
                }
            }
        }
    }

    pub fn prune_toasts(&mut self, now: f64) {
        let base = self.total_pushed.saturating_sub(self.entries.len() as u64);
        for i in (0..self.toasts.len()).rev() {
            let toast = &self.toasts[i];
            let newer = self.toasts.len() - i - 1;
            if toast.id < base
                || now >= toast.start + f64::from(toast.duration)
                || newer >= 3
                || (newer > 0 && toast.style == MessageStyle::Transient)
            {
                self.toasts.remove(i);
            }
        }
    }

    pub fn update_toasts(&mut self, now: f64) {
        for toast in &mut self.toasts {
            let remain = (toast.start + f64::from(toast.duration) - now) as f32;
            let elapsed = (now - toast.start) as f32;
            let mut factor = match toast.style {
                MessageStyle::Blinking | MessageStyle::Chat => remain.clamp(0., 1.),
                MessageStyle::Transient => (3. * elapsed).min(remain).clamp(0., 1.),
            };
            if toast.style == MessageStyle::Blinking && now - toast.start < 0.417 {
                let angle = std::f32::consts::PI * 12. * elapsed;
                let cosine = f64::from(angle).cos() as f32;
                factor *= 0.25 + (1. - 0.25) * (0.5 * (1. - cosine));
            }
            toast.shade = (255. * factor).clamp(0., 255.) as u8;
        }
        self.prune_toasts(now);
    }

    pub fn tick_flush(&mut self, now: f64) {
        if self.dirty
            && self
                .last_flush
                .is_some_and(|started| now - started >= FLUSH_INTERVAL_SECS)
            && !self.flush()
        {
            self.last_flush = Some(now);
        }
    }

    pub fn flush(&mut self) -> bool {
        if !self.dirty {
            return true;
        }
        let ok = match self.scope.clone() {
            Some(scope) => self.save(&scope),
            None => true,
        };
        if ok {
            self.dirty = false;
            self.last_flush = None;
        }
        ok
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
    fn save(&self, scope: &str) -> bool {
        let Some(root) = &self.storage_root else {
            return true;
        };
        let path = root.join(format!("{scope}.json"));
        if let Err(error) = sc_core::save::write_atomic(&path, &self.entries) {
            warn!("Cannot persist chat history: {error}");
            false
        } else {
            true
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn load(&self, scope: &str) -> Vec<ChatEntry> {
        web::load(scope)
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    #[cfg(target_arch = "wasm32")]
    fn save(&self, scope: &str) -> bool {
        let Ok(json) = serde_json::to_string(&self.entries) else {
            return false;
        };
        web::save(scope, &json)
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

    pub fn save(scope: &str, json: &str) -> bool {
        let key = format!("sc_chat_{scope}");
        let Ok(window) = js_sys::global().dyn_into::<js_sys::Object>() else {
            return false;
        };
        let Ok(storage) = js_sys::Reflect::get(&window, &JsValue::from_str("localStorage")) else {
            return false;
        };
        let Ok(set) = js_sys::Reflect::get(&storage, &JsValue::from_str("setItem"))
            .and_then(|f| f.dyn_into::<js_sys::Function>())
        else {
            return false;
        };
        // Quota or private-browsing errors must not interrupt gameplay.
        set.call2(&storage, &JsValue::from_str(&key), &JsValue::from_str(json))
            .is_ok()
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
            log.push_chat(
                i as f64 * 0.01,
                1,
                "Alice".into(),
                "HumanFemale1".into(),
                ChatScope::Global,
                format!("msg {i}"),
            );
        }
        assert_eq!(log.entries.len(), HISTORY_CAP);
        assert_eq!(log.entries.first().unwrap().text, "msg 5");
        assert_eq!(
            log.entries.last().unwrap().text,
            format!("msg {}", HISTORY_CAP + 4)
        );
        // Throttled: nothing persisted yet inside the 15s window.
        let path = dir.path().join(format!("{}.json", scope_key(world, &tok)));
        assert!(!path.exists());
        log.tick_flush(FLUSH_INTERVAL_SECS - 0.1);
        assert!(!path.exists());
        log.tick_flush(FLUSH_INTERVAL_SECS);
        assert!(path.exists());
        let mut reloaded = ChatLog::with_storage(dir.path().to_path_buf());
        reloaded.bind(world, &tok);
        assert_eq!(reloaded.entries, log.entries);
        assert!(reloaded.toasts.is_empty());
        // System notice marks dirty and persists via explicit flush (e.g. session end).
        reloaded.push_system(100.0, "cold".into(), true);
        reloaded.clear_session();
        let mut after_clear = ChatLog::with_storage(dir.path().to_path_buf());
        after_clear.bind(world, &tok);
        assert_eq!(after_clear.entries.len(), HISTORY_CAP);
        assert_eq!(after_clear.entries.last().unwrap().text, "cold");
        assert_eq!(after_clear.entries.last().unwrap().kind, ChatKind::System);
    }
}
