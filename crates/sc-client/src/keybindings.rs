//! Physical keyboard bindings. Gameplay systems own availability and dispatch.
use crate::options::Options;
use bevy_input::{ButtonInput, keyboard::KeyCode};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Context {
    Gameplay,
    Creative,
    Pause,
}

pub struct ActionSpec {
    pub id: &'static str,
    pub label_key: &'static str,
    pub context: Context,
    pub default_keys: &'static [KeyCode],
}

impl Context {
    pub const fn action(
        self,
        id: &'static str,
        label_key: &'static str,
        default_keys: &'static [KeyCode],
    ) -> ActionSpec {
        ActionSpec {
            id,
            label_key,
            context: self,
            default_keys,
        }
    }
}

use Context::{Creative, Gameplay};
use KeyCode::*;

pub const FORWARD: &ActionSpec = &Gameplay.action("move.forward", "ui-key-forward", &[KeyW]);
pub const BACK: &ActionSpec = &Gameplay.action("move.back", "ui-key-back", &[KeyS]);
pub const LEFT: &ActionSpec = &Gameplay.action("move.left", "ui-key-left", &[KeyA]);
pub const RIGHT: &ActionSpec = &Gameplay.action("move.right", "ui-key-right", &[KeyD]);
pub const JUMP: &ActionSpec = &Gameplay.action("player.jump", "ui-key-jump", &[Space]);
pub const CROUCH: &ActionSpec =
    &Gameplay.action("player.crouch", "ui-key-crouch", &[ShiftLeft, ShiftRight]);
pub const CAMERA: &ActionSpec = &Gameplay.action("player.camera", "ui-help-desc-camera", &[KeyV]);
pub const MOUNT: &ActionSpec = &Gameplay.action("player.mount", "ui-help-desc-mount", &[KeyR]);
pub const EDIT: &ActionSpec = &Gameplay.action("player.edit", "ui-help-desc-edit", &[KeyG]);
pub const DROP: &ActionSpec = &Gameplay.action("inventory.drop", "ui-key-drop", &[KeyQ]);
pub const INVENTORY: &ActionSpec =
    &Gameplay.action("inventory.open", "ui-help-desc-inventory", &[KeyE]);
pub const MAP: &ActionSpec = &Gameplay.action("map.open", "ui-key-map", &[KeyM]);
pub const EQUIPMENT: &ActionSpec =
    &Gameplay.action("inventory.equipment", "ui-help-desc-body", &[KeyC]);
pub const FLIGHT: &ActionSpec = &Creative.action("creative.flight", "ui-help-desc-fly", &[KeyF]);
pub const PRECIPITATION: &ActionSpec =
    &Creative.action("creative.precipitation", "ui-precipitation-button", &[KeyK]);
pub const FOG: &ActionSpec = &Creative.action("creative.fog", "ui-fog-button", &[]);
pub const LIGHTNING: &ActionSpec =
    &Creative.action("creative.lightning", "ui-lightning-button", &[KeyL]);
pub const TIME: &ActionSpec = &Creative.action("creative.time", "ui-touch-time-button", &[KeyT]);
pub const CHAT: &ActionSpec =
    &Gameplay.action("chat.open", "ui-chat-button", &[Enter, NumpadEnter]);
pub const RESUME: &ActionSpec = &Context::Pause.action("pause.resume", "ui-menu-resume", &[Enter]);
pub const HOTBAR: [&ActionSpec; 10] = [
    &Gameplay.action("hotbar.1", "ui-key-slot-1", &[Digit1]),
    &Gameplay.action("hotbar.2", "ui-key-slot-2", &[Digit2]),
    &Gameplay.action("hotbar.3", "ui-key-slot-3", &[Digit3]),
    &Gameplay.action("hotbar.4", "ui-key-slot-4", &[Digit4]),
    &Gameplay.action("hotbar.5", "ui-key-slot-5", &[Digit5]),
    &Gameplay.action("hotbar.6", "ui-key-slot-6", &[Digit6]),
    &Gameplay.action("hotbar.7", "ui-key-slot-7", &[Digit7]),
    &Gameplay.action("hotbar.8", "ui-key-slot-8", &[Digit8]),
    &Gameplay.action("hotbar.9", "ui-key-slot-9", &[Digit9]),
    &Gameplay.action("hotbar.10", "ui-key-slot-10", &[Digit0]),
];

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Keybindings {
    overrides: BTreeMap<String, Vec<KeyCode>>,
    #[serde(skip)]
    extensions: Vec<&'static ActionSpec>,
}

impl Keybindings {
    pub fn register(&mut self, action: &'static ActionSpec) {
        assert!(!action.id.is_empty() && !action.label_key.is_empty());
        assert!(
            !self.actions().any(|a| a.id == action.id),
            "duplicate action {}",
            action.id
        );
        self.extensions.push(action);
    }

    pub fn actions(&self) -> impl Iterator<Item = &'static ActionSpec> + '_ {
        [
            FORWARD, BACK, LEFT, RIGHT, JUMP, CROUCH, CAMERA, MOUNT, EDIT, DROP, INVENTORY,
            EQUIPMENT, MAP, FLIGHT, PRECIPITATION, FOG, LIGHTNING, TIME, CHAT, RESUME,
        ]
        .into_iter()
        .chain(HOTBAR)
        .chain(self.extensions.iter().copied())
    }

    pub(crate) fn has_no_overrides(&self) -> bool {
        self.overrides.is_empty()
    }

    pub fn keys(&self, action: &ActionSpec) -> &[KeyCode] {
        self.overrides
            .get(action.id)
            .map_or(action.default_keys, Vec::as_slice)
    }

    pub fn is_default(&self, action: &ActionSpec) -> bool {
        self.keys(action) == action.default_keys
    }

    pub fn pressed(&self, action: &ActionSpec, keys: &ButtonInput<KeyCode>) -> bool {
        keys.any_pressed(self.keys(action).iter().copied())
    }

    pub fn just_pressed(&self, action: &ActionSpec, keys: &ButtonInput<KeyCode>) -> bool {
        keys.any_just_pressed(self.keys(action).iter().copied())
    }

    pub fn consume(&self, action: &ActionSpec, keys: &mut ButtonInput<KeyCode>) -> bool {
        let mut handled = false;
        for &key in self.keys(action) {
            handled |= keys.clear_just_pressed(key);
        }
        handled
    }
}

impl Options {
    /// An empty slice explicitly unbinds an action. A missing entry follows its defaults.
    pub fn set_keys(&mut self, action: &ActionSpec, keys: &[KeyCode]) -> Result<(), String> {
        if self.keybindings.keys(action) == keys {
            return Ok(());
        }
        let mut updated = self.clone();
        if keys == action.default_keys {
            updated.keybindings.overrides.remove(action.id);
        } else {
            updated
                .keybindings
                .overrides
                .insert(action.id.into(), keys.to_vec());
        }
        updated.save()?;
        *self = updated;
        Ok(())
    }

    pub fn reset_keys(&mut self, action: &ActionSpec) -> Result<(), String> {
        self.set_keys(action, action.default_keys)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXTRA: &ActionSpec = &Gameplay.action("example.trigger", "example-trigger", &[KeyX]);

    #[test]
    fn overrides_survive_a_missing_plugin_and_reset_to_sparse_json()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("options.json");
        std::fs::write(&path, r#"{"vsync":false}"#)?;
        let mut options = Options::load(&path)?;
        options.keybindings.register(EXTRA);
        assert!(options.keybindings.actions().any(|a| a.id == EXTRA.id));
        assert!(options.keybindings.is_default(EXTRA));
        assert!(serde_json::to_value(&options)?.get("keybindings").is_none());
        options.set_keys(EXTRA, &[KeyZ])?;

        let mut without_plugin = Options::load(&path)?;
        assert!(
            !without_plugin
                .keybindings
                .actions()
                .any(|a| a.id == EXTRA.id)
        );
        without_plugin.set_keys(JUMP, &[])?;
        let mut loaded = Options::load(&path)?;
        assert!(!loaded.vsync);
        assert_eq!(
            serde_json::to_value(&loaded)?["keybindings"],
            serde_json::json!({"example.trigger": ["KeyZ"], "player.jump": []})
        );
        loaded.keybindings.register(EXTRA);
        assert_eq!(loaded.keybindings.keys(EXTRA), &[KeyZ]);
        assert!(!loaded.keybindings.is_default(JUMP));
        loaded.reset_keys(EXTRA)?;
        loaded.set_keys(JUMP, &[Space])?;
        let saved = std::fs::read_to_string(path)?;
        assert!(!saved.contains("keybindings"));
        Ok(())
    }

    #[test]
    fn alternate_keys_share_edges_and_held_state() -> Result<(), String> {
        let mut options = Options::default();
        let mut keys = ButtonInput::default();
        keys.press(ShiftRight);
        keys.press(ShiftLeft);
        assert!(options.keybindings.consume(CROUCH, &mut keys));
        assert!(!options.keybindings.just_pressed(CROUCH, &keys));
        assert!(options.keybindings.pressed(CROUCH, &keys));
        options.set_keys(CROUCH, &[ControlLeft])?;
        assert!(!options.keybindings.pressed(CROUCH, &keys));
        keys.press(ControlLeft);
        assert!(options.keybindings.just_pressed(CROUCH, &keys));
        Ok(())
    }

    #[test]
    #[should_panic(expected = "duplicate action")]
    fn plugin_cannot_shadow_a_builtin() {
        Keybindings::default().register(JUMP);
    }
}
