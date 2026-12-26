//! Thin guest SDK for WASM creature-brain mods.
//!
//! Ordinary functions handle linear-memory allocation, JSON `sc_init`, `bin-v1`
//! tick encoding, terrain queries, rate-limited logging, and per-creature state
//! reclamation. [`export_brain_mod!`] generates only the four `extern "C"` ABI exports.
pub use sc_mod_api::{
    API_LEVEL, BodyId, BrainInput, BrainTickOutput, BrainTickRequest, ENCODING_BIN_V1,
    InitRequest, InitResponse, MoveIntent, MoveOrder, PerceivedBody, Pilot, bin_v1, host_op,
    pack_slice,
};
use std::{collections::BTreeMap, mem::ManuallyDrop};

/// Per-creature brain state owned by a runtime mod.
pub trait CreatureBrain: Sized {
    /// Creates initial state for a newly seen creature.
    fn new(seed: u32) -> Self;
    /// Evaluates one creature for `input`, returning next frame's selection importance.
    fn tick(&mut self, input: &BrainInput, pilot: &mut Pilot) -> f32;
}

/// Read-only terrain queries backed by `"sc"."sc_host_call"`.
pub mod world {
    use sc_mod_api::host_op;

    #[cfg(target_arch = "wasm32")]
    #[link(wasm_import_module = "sc")]
    unsafe extern "C" {
        fn sc_host_call(op: i32, a: i32, b: i32, c: i32) -> i32;
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn call(op: i32, a: i32, b: i32, c: i32) -> i32 {
        unsafe { sc_host_call(op, a, b, c) }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn call(_op: i32, _a: i32, _b: i32, _c: i32) -> i32 {
        0
    }

    pub fn block(x: i32, y: i32, z: i32) -> u32 {
        call(host_op::BLOCK, x, y, z) as u32
    }

    pub fn top_height(x: i32, z: i32) -> i32 {
        call(host_op::TOP_HEIGHT, x, z, 0)
    }

    pub fn is_log(x: i32, y: i32, z: i32) -> bool {
        call(host_op::IS_LOG, x, y, z) != 0
    }

    pub fn is_leaf(x: i32, y: i32, z: i32) -> bool {
        call(host_op::IS_LEAF, x, y, z) != 0
    }

    pub fn is_collidable(x: i32, y: i32, z: i32) -> bool {
        call(host_op::IS_COLLIDABLE, x, y, z) != 0
    }
}

/// Rate-limited logging forwarded to the host via `host_op::LOG`.
pub mod log {
    use sc_mod_api::{MAX_LOG_BYTES, host_op};

    fn emit(level: i32, msg: &str) {
        let mut len = msg.len().min(MAX_LOG_BYTES);
        while !msg.is_char_boundary(len) {
            len -= 1;
        }
        let slice = &msg.as_bytes()[..len];
        super::world::call(host_op::LOG, level, slice.as_ptr() as i32, slice.len() as i32);
    }

    pub fn debug(msg: &str) {
        emit(0, msg);
    }

    pub fn info(msg: &str) {
        emit(1, msg);
    }

    pub fn warn(msg: &str) {
        emit(2, msg);
    }

    pub fn error(msg: &str) {
        emit(3, msg);
    }
}

/// Guest-side runtime holding per-creature state map across `bin-v1` ticks.
pub struct BrainRuntime<S> {
    states: BTreeMap<u64, S>,
}

impl<S: CreatureBrain> Default for BrainRuntime<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: CreatureBrain> BrainRuntime<S> {
    pub const fn new() -> Self {
        Self {
            states: BTreeMap::new(),
        }
    }

    pub fn state_count(&self) -> usize {
        self.states.len()
    }

    pub fn init(&mut self, req: &InitRequest, brains: &[&str]) -> InitResponse {
        let encoding = if req.encodings.iter().any(|e| e == ENCODING_BIN_V1) {
            ENCODING_BIN_V1
        } else {
            ""
        };
        self.states.clear();
        InitResponse {
            min_api: API_LEVEL,
            encoding: encoding.to_owned(),
            brains: brains.iter().map(|&s| s.to_owned()).collect(),
        }
    }

    pub fn tick_request(&mut self, req: &BrainTickRequest) -> Vec<BrainTickOutput> {
        for &id in &req.removed {
            self.states.remove(&id);
        }
        let mut outputs = Vec::with_capacity(req.inputs.len());
        for input in &req.inputs {
            let state = self
                .states
                .entry(input.id)
                .or_insert_with(|| S::new(input.seed));
            let mut pilot = Pilot::default();
            let importance = state.tick(input, &mut pilot);
            outputs.push(BrainTickOutput {
                id: input.id,
                importance,
                pilot,
            });
        }
        outputs
    }

    pub fn handle_init_bytes(&mut self, bytes: &[u8], brains: &[&str]) -> Vec<u8> {
        let req: InitRequest = serde_json::from_slice(bytes).unwrap_or_default();
        let resp = self.init(&req, brains);
        serde_json::to_vec(&resp).unwrap_or_default()
    }

    pub fn handle_tick_bytes(&mut self, bytes: &[u8]) -> Vec<u8> {
        let Ok(req) = bin_v1::decode::<BrainTickRequest>(bytes) else {
            return Vec::new();
        };
        let outputs = self.tick_request(&req);
        bin_v1::encode(&outputs).unwrap_or_default()
    }
}

/// Allocates a guest buffer for the host to write request bytes into.
pub fn alloc_buffer(len: i32) -> i32 {
    if len <= 0 {
        return 0;
    }
    let mut buf = ManuallyDrop::new(vec![0u8; len as usize].into_boxed_slice());
    buf.as_mut_ptr() as i32
}

/// Releases a buffer previously handed to the host via [`alloc_buffer`] or [`return_bytes`].
///
/// # Safety
/// `(ptr, len)` must match an active allocation created by this module.
pub unsafe fn free_buffer(ptr: i32, len: i32) {
    if ptr == 0 || len <= 0 {
        return;
    }
    unsafe {
        let slice = std::ptr::slice_from_raw_parts_mut(ptr as *mut u8, len as usize);
        drop(Box::from_raw(slice));
    }
}

/// Reads an input byte slice supplied by the host.
///
/// # Safety
/// `(ptr, len)` must be a valid readable slice in guest linear memory.
pub unsafe fn read_input<'a>(ptr: i32, len: i32) -> &'a [u8] {
    if ptr == 0 || len <= 0 {
        return &[];
    }
    unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) }
}

/// Transfers ownership of `bytes` to the host and packs `(ptr, len)` into `i64`.
pub fn return_bytes(bytes: Vec<u8>) -> i64 {
    if bytes.is_empty() {
        return 0;
    }
    let boxed = bytes.into_boxed_slice();
    let len = boxed.len() as u32;
    let mut leaked = ManuallyDrop::new(boxed);
    pack_slice(leaked.as_mut_ptr() as u32, len)
}

/// Generates the four frozen `extern "C"` ABI exports for a single brain type.
#[macro_export]
macro_rules! export_brain_mod {
    ($state:ty, brains: [$($template:expr),+ $(,)?] $(, on_init: $on_init:expr)? $(,)?) => {
        static __SC_MOD_RUNTIME: ::std::sync::Mutex<$crate::BrainRuntime<$state>> =
            ::std::sync::Mutex::new($crate::BrainRuntime::new());

        #[unsafe(no_mangle)]
        pub extern "C" fn sc_alloc(len: i32) -> i32 {
            $crate::alloc_buffer(len)
        }

        /// # Safety
        /// `(ptr, len)` must match an active allocation returned by `sc_alloc` or an ABI call.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn sc_free(ptr: i32, len: i32) {
            unsafe { $crate::free_buffer(ptr, len) }
        }

        /// # Safety
        /// `(ptr, len)` must be a valid readable UTF-8 slice in guest linear memory.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn sc_init(ptr: i32, len: i32) -> i64 {
            let input = unsafe { $crate::read_input(ptr, len) };
            let mut rt = __SC_MOD_RUNTIME
                .lock()
                .unwrap_or_else(::std::sync::PoisonError::into_inner);
            let out = rt.handle_init_bytes(input, &[$($template),+]);
            $( ($on_init)(); )?
            $crate::return_bytes(out)
        }

        /// # Safety
        /// `(ptr, len)` must be a valid readable `bin-v1` slice in guest linear memory.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn sc_brain_tick(ptr: i32, len: i32) -> i64 {
            let input = unsafe { $crate::read_input(ptr, len) };
            let mut rt = __SC_MOD_RUNTIME
                .lock()
                .unwrap_or_else(::std::sync::PoisonError::into_inner);
            let out = rt.handle_tick_bytes(input);
            $crate::return_bytes(out)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DummyState(u32);
    impl CreatureBrain for DummyState {
        fn new(seed: u32) -> Self {
            Self(seed)
        }
        fn tick(&mut self, input: &BrainInput, pilot: &mut Pilot) -> f32 {
            self.0 = self.0.wrapping_add(1);
            if input.active {
                pilot.stop();
            }
            self.0 as f32
        }
    }

    #[test]
    fn runtime_negotiates_bin_v1_and_reclaims_removed_states() {
        let mut rt = BrainRuntime::<DummyState>::new();
        let init_req = serde_json::to_vec(&InitRequest {
            host_api_level: API_LEVEL,
            mod_id: "test".into(),
            encodings: vec![ENCODING_BIN_V1.into()],
        })
        .unwrap();
        let init_resp: InitResponse =
            serde_json::from_slice(&rt.handle_init_bytes(&init_req, &["test:Mob"])).unwrap();
        assert_eq!(init_resp.encoding, ENCODING_BIN_V1);
        assert_eq!(init_resp.min_api, API_LEVEL);

        let tick1 = BrainTickRequest {
            inputs: (1..=64)
                .map(|id| BrainInput {
                    id,
                    active: true,
                    ..Default::default()
                })
                .collect(),
            removed: Vec::new(),
        };
        let out1: Vec<BrainTickOutput> =
            bin_v1::decode(&rt.handle_tick_bytes(&bin_v1::encode(&tick1).unwrap())).unwrap();
        assert_eq!(out1.len(), 64);
        assert_eq!(rt.state_count(), 64);

        // Decimated creatures absent from `inputs` keep their state until listed in `removed`.
        let tick2 = BrainTickRequest {
            inputs: Vec::new(),
            removed: (1..=64).collect(),
        };
        let out2: Vec<BrainTickOutput> =
            bin_v1::decode(&rt.handle_tick_bytes(&bin_v1::encode(&tick2).unwrap())).unwrap();
        assert!(out2.is_empty());
        assert_eq!(rt.state_count(), 0);
    }
}
