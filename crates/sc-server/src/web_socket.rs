//! Browser WebSocket / local worker transport primitives for `web-preview`.
use crate::server::Echo;
use bevy::platform::time::Instant;
use sc_world::protocol::{ClientMessage, ServerMessage};
use serde::Deserialize;
use std::{cell::RefCell, collections::HashMap, time::Duration};
use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = window)]
    fn openGameSocket(server: &str) -> u32;
    #[wasm_bindgen(js_namespace = window)]
    fn gameSocketState(id: u32) -> u8;
    #[wasm_bindgen(js_namespace = window)]
    fn gameSocketNext(id: u32) -> Option<String>;
    #[wasm_bindgen(js_namespace = window)]
    fn gameSocketSend(id: u32, message: &str) -> bool;
    #[wasm_bindgen(js_namespace = window)]
    fn gameSocketProbe(id: u32, nonce: u32) -> bool;
    #[wasm_bindgen(js_namespace = window)]
    fn closeGameSocket(id: u32);
    #[wasm_bindgen(js_namespace = window)]
    pub fn gameCredentials(server: &str) -> String;
    #[wasm_bindgen(js_namespace = window)]
    pub fn saveGameCredentials(server: &str, name: &str, token: &str);
    #[wasm_bindgen(js_namespace = window)]
    pub fn clearGameCredential(server: &str, rejected: &str);
    #[wasm_bindgen(js_namespace = window)]
    fn trustGameServerKey(server: &str, public_key: &str) -> bool;
    #[wasm_bindgen(js_namespace = window, js_name = requestGamePointerCapture)]
    pub fn request_pointer_capture(wanted: bool);
    #[wasm_bindgen(js_namespace = window, js_name = gameCanvasFocused)]
    pub fn canvas_focused() -> bool;
}

pub const RECEIVE_BUDGET: Duration = Duration::from_millis(3);

thread_local! {
    static ECHOES: RefCell<HashMap<u32, Echo>> = RefCell::new(HashMap::new());
}

pub fn receive_pong(socket: u32, nonce: u32, milliseconds: f64) {
    let Ok(elapsed) = Duration::try_from_secs_f64(milliseconds / 1000.) else {
        return;
    };
    ECHOES.with_borrow_mut(|echoes| {
        echoes.insert(
            socket,
            Echo {
                nonce: u64::from(nonce),
                arrived: Instant::now(),
                elapsed: Some(elapsed),
            },
        );
    });
}

pub struct Socket(u32, bool);
impl Socket {
    pub fn open(server: &str) -> Self {
        Self(openGameSocket(server), false)
    }

    pub fn from_local(id: u32) -> Self {
        Self(id, true)
    }

    pub fn state(&self) -> u8 {
        gameSocketState(self.0)
    }

    pub fn is_local(&self) -> bool {
        self.1
    }

    pub fn is_closed(&self) -> bool {
        gameSocketState(self.0) >= 2
    }

    pub fn probe(&self, nonce: u32) -> Result<(), String> {
        gameSocketProbe(self.0, nonce)
            .then_some(())
            .ok_or_else(|| "连接已关闭或发送超时".to_owned())
    }

    pub fn take_echo(&self) -> Option<Echo> {
        ECHOES.with_borrow_mut(|echoes| echoes.remove(&self.0))
    }

    pub fn send(&self, message: &ClientMessage) -> Result<(), String> {
        let packet = serde_json::to_string(message).map_err(|error| error.to_string())?;
        gameSocketSend(self.0, &packet)
            .then_some(())
            .ok_or_else(|| "连接已关闭或发送超时".to_owned())
    }

    pub fn receive(&self) -> Result<Vec<ServerMessage>, String> {
        let started = Instant::now();
        let mut messages = Vec::new();
        for packet in (0..64).map_while(|_| gameSocketNext(self.0)) {
            let message = serde_json::from_str(&packet).map_err(|error| error.to_string())?;
            messages.push(message);
            if started.elapsed() >= RECEIVE_BUDGET {
                break;
            }
        }
        if messages.is_empty() && self.is_closed() {
            return Err("与服务器的连接已断开".into());
        }
        Ok(messages)
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        closeGameSocket(self.0);
        self.take_echo();
    }
}

#[derive(Clone, Deserialize)]
pub struct Credentials {
    pub name: String,
    pub token: Option<String>,
}

pub fn stored_token(server: &str) -> Option<String> {
    serde_json::from_str::<Credentials>(&gameCredentials(server))
        .ok()?
        .token
}

pub fn clear_token(server: &str, rejected: &str) {
    clearGameCredential(server, rejected);
}

pub fn protect(
    server: &str,
    challenge: crate::server_management::Challenge,
    action: crate::server_management::Action,
) -> Result<Vec<u8>, String> {
    let key = serde_json::to_string(&challenge.key).map_err(|error| error.to_string())?;
    if !trustGameServerKey(server, &key) {
        return Err("ui-server-key-changed".into());
    }
    crate::server_management::seal(challenge, action)
}
