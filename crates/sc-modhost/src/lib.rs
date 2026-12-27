//! Pure-Rust WASM runtime mod host backed by `wasmi`.
//!
//! Each `server_client` mod containing `server.wasm` gets its own bounded
//! `wasmi::Store` and instance. Only `"sc"."sc_host_call"` (read-only terrain
//! queries and rate-limited logging) is exposed to guest code. `sc_init` uses
//! JSON and high-frequency tick batches use frozen `bin-v1`. Any runtime trap,
//! fuel exhaustion, memory-limit breach, host-call overflow, or malformed ABI
//! message disables only that mod's brain host.
use bevy::log::{debug, error, info, warn};
use sc_mod_api::{
    API_FLOOR, API_LEVEL, BrainInput, BrainTickOutput, BrainTickRequestRef, BrainWorld,
    ENCODING_BIN_V1, InitRequest, InitResponse, MAX_LOG_BYTES, MAX_MESSAGE_BYTES, bin_v1, host_op,
    unpack_slice,
};
use sc_sim::simulation::mod_brains::{BrainBatch, BrainRegistry};
use sc_world::{creatures::CreatureDefs, mods::LoadedMod};
use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex},
    time::Instant,
};
use wasmi::{
    Caller, Config, Engine, Error as WasmError, Extern, ExternType, Linker, Memory, Module, Store,
    StoreLimits, StoreLimitsBuilder, TypedFunc, ValType,
};

const MAX_MEMORY_BYTES: usize = 4 * 1024 * 1024;
const MAX_TABLE_ELEMENTS: usize = 4096;
const INIT_FUEL: u64 = 4_000_000;
const INIT_HOST_CALLS: u32 = 64;
const TICK_BASE_FUEL: u64 = 2_000_000;
const TICK_PER_CREATURE_FUEL: u64 = 2_000_000;
const TICK_MAX_FUEL: u64 = 32_000_000;
const HOST_CALLS_PER_CREATURE: u32 = 256;
const HOST_CALLS_MAX: u32 = 16_384;
const LOG_BURST: f64 = 16.0;
const LOG_PER_SEC: f64 = 16.0;

/// Minimal per-mod batch stats stored inline on [`Runtime`] (no extra lock or ring buffer).
#[derive(Clone, Copy, Debug, Default)]
pub struct BatchStats {
    pub calls: u64,
    pub creatures: u64,
    pub removed_ids: u64,
    pub last_req_bytes: usize,
    pub last_resp_bytes: usize,
    pub guest_memory_bytes: usize,
    pub last_us: u64,
}

struct ActiveWorld(*const (dyn BrainWorld + 'static));

// SAFETY: `ActiveWorld` is only populated synchronously inside `update_batch`
// while holding the host's `Mutex`, and is cleared by `WorldGuard::drop` before
// returning to the caller.
unsafe impl Send for ActiveWorld {}

struct LogLimiter {
    tokens: f64,
    last: Instant,
}

impl LogLimiter {
    fn new() -> Self {
        Self {
            tokens: LOG_BURST,
            last: Instant::now(),
        }
    }

    fn allow(&mut self) -> bool {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last).as_secs_f64();
        self.last = now;
        self.tokens = (self.tokens + elapsed * LOG_PER_SEC).min(LOG_BURST);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

struct HostState {
    mod_id: String,
    limits: StoreLimits,
    host_calls_remaining: u32,
    world: Option<ActiveWorld>,
    log_limiter: LogLimiter,
}

struct WorldGuard<'a> {
    store: &'a mut Store<HostState>,
}

impl Drop for WorldGuard<'_> {
    fn drop(&mut self) {
        self.store.data_mut().world = None;
        self.store.data_mut().host_calls_remaining = 0;
    }
}

struct Runtime {
    store: Store<HostState>,
    memory: Memory,
    alloc: TypedFunc<i32, i32>,
    free: TypedFunc<(i32, i32), ()>,
    brain_tick: Option<TypedFunc<(i32, i32), i64>>,
    req_buf: Vec<u8>,
    stats: BatchStats,
}

/// Isolated `wasmi` host for a single mod's `server.wasm`.
pub struct WasmBrainHost {
    mod_id: String,
    brains: Vec<String>,
    runtime: Mutex<Option<Runtime>>,
}

impl WasmBrainHost {
    /// Instantiates a mod WASM core module, enforces API/import/memory/fuel
    /// constraints, and negotiates capabilities via JSON `sc_init`.
    pub fn load(
        mod_id: &str,
        min_api: u32,
        wasm: &[u8],
        creatures: &CreatureDefs,
    ) -> Result<Arc<Self>, String> {
        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        Self::load_with_engine(&engine, mod_id, min_api, wasm, creatures)
    }

    fn load_with_engine(
        engine: &Engine,
        mod_id: &str,
        min_api: u32,
        wasm: &[u8],
        creatures: &CreatureDefs,
    ) -> Result<Arc<Self>, String> {
        if !(API_FLOOR..=API_LEVEL).contains(&min_api) {
            return Err(format!(
                "Mod '{mod_id}' requires API level {min_api}, supported range is {API_FLOOR}..={API_LEVEL}"
            ));
        }
        if !wasm.starts_with(b"\0asm\x01\x00\x00\x00") {
            return Err(format!(
                "Mod '{mod_id}': server.wasm is not a binary WebAssembly v1 module"
            ));
        }
        let module = Module::new(engine, wasm)
            .map_err(|e| format!("Mod '{mod_id}': invalid server.wasm: {e}"))?;
        validate_imports(mod_id, &module)?;

        let mut linker: Linker<HostState> = Linker::new(engine);
        linker
            .func_wrap(
                "sc",
                "sc_host_call",
                |mut caller: Caller<'_, HostState>,
                 op: i32,
                 a: i32,
                 b: i32,
                 c: i32|
                 -> Result<i32, WasmError> {
                    if caller.data().host_calls_remaining == 0 {
                        return Err(WasmError::new("host call budget exceeded"));
                    }
                    caller.data_mut().host_calls_remaining -= 1;
                    if op == host_op::LOG {
                        return Ok(handle_guest_log(&mut caller, a, b, c));
                    }
                    let Some(world_ptr) = caller.data().world.as_ref().map(|w| w.0) else {
                        return Err(WasmError::new("terrain queries unavailable"));
                    };
                    // SAFETY: `WorldGuard` guarantees `world_ptr` points to a
                    // live `&dyn BrainWorld` for the entire duration of the call.
                    let world = unsafe { &*world_ptr };
                    Ok(dispatch_host_call(world, op, a, b, c))
                },
            )
            .map_err(|e| format!("Mod '{mod_id}': failed to bind host call: {e}"))?;

        let limits = StoreLimitsBuilder::new()
            .memories(1)
            .memory_size(MAX_MEMORY_BYTES)
            .tables(2)
            .table_elements(MAX_TABLE_ELEMENTS)
            .trap_on_grow_failure(true)
            .build();
        let mut store = Store::new(
            engine,
            HostState {
                mod_id: mod_id.to_owned(),
                limits,
                host_calls_remaining: INIT_HOST_CALLS,
                world: None,
                log_limiter: LogLimiter::new(),
            },
        );
        store.limiter(|state| &mut state.limits);
        store
            .set_fuel(INIT_FUEL)
            .map_err(|e| format!("Mod '{mod_id}': failed to set init fuel: {e}"))?;

        let instance = linker
            .instantiate_and_start(&mut store, &module)
            .map_err(|e| format!("Mod '{mod_id}': instantiation failed: {e}"))?;
        let memory = instance
            .get_memory(&store, "memory")
            .ok_or_else(|| format!("Mod '{mod_id}': missing exported 'memory'"))?;
        if memory.data_size(&store) > MAX_MEMORY_BYTES {
            return Err(format!(
                "Mod '{mod_id}': initial memory exceeds {MAX_MEMORY_BYTES} bytes"
            ));
        }
        let alloc = instance
            .get_typed_func::<i32, i32>(&store, "sc_alloc")
            .map_err(|e| format!("Mod '{mod_id}': missing or invalid 'sc_alloc': {e}"))?;
        let free = instance
            .get_typed_func::<(i32, i32), ()>(&store, "sc_free")
            .map_err(|e| format!("Mod '{mod_id}': missing or invalid 'sc_free': {e}"))?;
        let init = instance
            .get_typed_func::<(i32, i32), i64>(&store, "sc_init")
            .map_err(|e| format!("Mod '{mod_id}': missing or invalid 'sc_init': {e}"))?;
        let brain_tick = match instance.get_export(&store, "sc_brain_tick") {
            Some(_) => Some(
                instance
                    .get_typed_func::<(i32, i32), i64>(&store, "sc_brain_tick")
                    .map_err(|e| {
                        format!("Mod '{mod_id}': invalid 'sc_brain_tick' signature: {e}")
                    })?,
            ),
            None => None,
        };

        let req = InitRequest {
            host_api_level: API_LEVEL,
            mod_id: mod_id.to_owned(),
            encodings: vec![ENCODING_BIN_V1.to_owned()],
        };
        let req_bytes = serde_json::to_vec(&req)
            .map_err(|e| format!("Mod '{mod_id}': sc_init encode error: {e}"))?;
        let (resp, _): (InitResponse, _) =
            call_raw_abi_parts(&mut store, memory, alloc, free, init, &req_bytes, |bytes| {
                serde_json::from_slice(bytes).map_err(|e| e.to_string())
            })
            .map_err(|e| format!("Mod '{mod_id}': sc_init failed: {e}"))?;
        store.data_mut().host_calls_remaining = 0;
        if !(API_FLOOR..=API_LEVEL).contains(&resp.min_api) || resp.min_api > min_api {
            return Err(format!(
                "Mod '{mod_id}' sc_init min_api {} incompatible with manifest min_api {min_api} and host range {API_FLOOR}..={API_LEVEL}",
                resp.min_api
            ));
        }
        if resp.encoding != ENCODING_BIN_V1 {
            return Err(format!(
                "Mod '{mod_id}': unsupported tick encoding '{}' (expected '{ENCODING_BIN_V1}')",
                resp.encoding
            ));
        }
        if !resp.brains.is_empty() && brain_tick.is_none() {
            return Err(format!(
                "Mod '{mod_id}': declares brains but does not export 'sc_brain_tick'"
            ));
        }
        let mut seen = BTreeSet::new();
        for template in &resp.brains {
            if !seen.insert(template.as_str()) {
                return Err(format!(
                    "Mod '{mod_id}': duplicate brain registration '{template}'"
                ));
            }
            if !creatures.bodies.contains_key(template) {
                return Err(format!(
                    "Mod '{mod_id}': unknown creature template '{template}'"
                ));
            }
        }
        let guest_memory_bytes = memory.data_size(&store);
        Ok(Arc::new(Self {
            mod_id: mod_id.to_owned(),
            brains: resp.brains,
            runtime: Mutex::new(Some(Runtime {
                store,
                memory,
                alloc,
                free,
                brain_tick,
                req_buf: Vec::new(),
                stats: BatchStats {
                    guest_memory_bytes,
                    ..Default::default()
                },
            })),
        }))
    }

    pub fn brains(&self) -> &[String] {
        &self.brains
    }

    pub fn stats(&self) -> Option<BatchStats> {
        self.runtime
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|rt| rt.stats))
    }

    pub fn is_disabled(&self) -> bool {
        match self.runtime.lock() {
            Ok(guard) => guard.is_none(),
            Err(_) => true,
        }
    }
}

impl BrainBatch for WasmBrainHost {
    fn mod_id(&self) -> &str {
        &self.mod_id
    }

    fn update_batch(
        &self,
        world: &dyn BrainWorld,
        inputs: &[BrainInput],
        removed: &[u64],
    ) -> Vec<BrainTickOutput> {
        if inputs.is_empty() && removed.is_empty() {
            return Vec::new();
        }
        let start = Instant::now();
        let Ok(mut guard) = self.runtime.lock() else {
            return Vec::new();
        };
        let Some(runtime) = guard.as_mut() else {
            return Vec::new();
        };
        let Some(brain_tick) = runtime.brain_tick else {
            return Vec::new();
        };
        let fuel = TICK_BASE_FUEL
            .saturating_add(TICK_PER_CREATURE_FUEL.saturating_mul(inputs.len() as u64))
            .min(TICK_MAX_FUEL);
        let host_calls = HOST_CALLS_PER_CREATURE
            .saturating_mul(u32::try_from(inputs.len()).unwrap_or(u32::MAX))
            .clamp(HOST_CALLS_PER_CREATURE, HOST_CALLS_MAX);
        if let Err(err) = runtime.store.set_fuel(fuel) {
            warn!(
                "Disabling mod '{}' brain host: failed to set fuel: {err}",
                self.mod_id
            );
            *guard = None;
            return Vec::new();
        }
        if let Err(err) = bin_v1::encode_into(
            &BrainTickRequestRef { inputs, removed },
            &mut runtime.req_buf,
        ) {
            warn!(
                "Disabling mod '{}' brain host: encode error: {err}",
                self.mod_id
            );
            *guard = None;
            return Vec::new();
        }
        // SAFETY: `world` outlives `world_guard`, which clears the pointer on drop
        // before `update_batch` returns.
        let erased: *const (dyn BrainWorld + 'static) = unsafe {
            std::mem::transmute::<*const dyn BrainWorld, *const (dyn BrainWorld + 'static)>(world)
        };
        let (result, mem_bytes) = {
            runtime.store.data_mut().host_calls_remaining = host_calls;
            runtime.store.data_mut().world = Some(ActiveWorld(erased));
            let world_guard = WorldGuard {
                store: &mut runtime.store,
            };
            let raw = call_raw_abi_parts(
                world_guard.store,
                runtime.memory,
                runtime.alloc,
                runtime.free,
                brain_tick,
                &runtime.req_buf,
                bin_v1::decode,
            );
            let mem = runtime.memory.data_size(&*world_guard.store);
            drop(world_guard);
            (raw, mem)
        };
        let (outputs, resp_len) = match result {
            Ok(response) => response,
            Err(err) => {
                warn!("Disabling mod '{}' brain host: {err}", self.mod_id);
                *guard = None;
                return Vec::new();
            }
        };
        let elapsed_us = start.elapsed().as_micros().min(u64::MAX as u128) as u64;
        runtime.stats.calls = runtime.stats.calls.saturating_add(1);
        runtime.stats.creatures = runtime.stats.creatures.saturating_add(inputs.len() as u64);
        runtime.stats.removed_ids = runtime
            .stats
            .removed_ids
            .saturating_add(removed.len() as u64);
        runtime.stats.last_req_bytes = runtime.req_buf.len();
        runtime.stats.last_resp_bytes = resp_len;
        runtime.stats.guest_memory_bytes = mem_bytes;
        runtime.stats.last_us = elapsed_us;
        outputs
    }
}

fn validate_imports(mod_id: &str, module: &Module) -> Result<(), String> {
    for import in module.imports() {
        if import.module() != "sc" || import.name() != "sc_host_call" {
            return Err(format!(
                "Mod '{mod_id}': disallowed import '{}'.'{}'",
                import.module(),
                import.name()
            ));
        }
        let ExternType::Func(func_ty) = import.ty() else {
            return Err(format!(
                "Mod '{mod_id}': 'sc'.'sc_host_call' must be a function import"
            ));
        };
        if func_ty.params() != [ValType::I32, ValType::I32, ValType::I32, ValType::I32]
            || func_ty.results() != [ValType::I32]
        {
            return Err(format!(
                "Mod '{mod_id}': 'sc'.'sc_host_call' has invalid signature"
            ));
        }
    }
    Ok(())
}

/// Logs UTF-8 text from guest linear memory.
/// Return codes: `0` logged, `1` logged truncated prefix, `2` rate-limited, `-1` invalid.
fn handle_guest_log(caller: &mut Caller<'_, HostState>, level: i32, ptr: i32, len: i32) -> i32 {
    let Some(Extern::Memory(memory)) = caller.get_export("memory") else {
        return -1;
    };
    let (Ok(start), Ok(raw_len)) = (usize::try_from(ptr), usize::try_from(len)) else {
        return -1;
    };
    let truncated = raw_len > MAX_LOG_BYTES;
    let byte_len = raw_len.min(MAX_LOG_BYTES);
    let end = match start.checked_add(byte_len) {
        Some(end) if end <= memory.data_size(&*caller) => end,
        _ => return -1,
    };
    let mut buf = vec![0u8; end - start];
    if !buf.is_empty() && memory.read(&*caller, start, &mut buf).is_err() {
        return -1;
    }
    let text = match std::str::from_utf8(&buf) {
        Ok(s) => s,
        Err(err) if truncated && err.error_len().is_none() => {
            match std::str::from_utf8(&buf[..err.valid_up_to()]) {
                Ok(s) => s,
                Err(_) => return -1,
            }
        }
        Err(_) => return -1,
    };
    if !caller.data_mut().log_limiter.allow() {
        return 2;
    }
    let sanitized: String = text
        .chars()
        .filter_map(|ch| match ch {
            '\n' | '\r' | '\t' => Some(' '),
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect();
    let mod_id = &caller.data().mod_id;
    match level {
        0 => debug!("[mod:{mod_id}] {sanitized}"),
        1 => info!("[mod:{mod_id}] {sanitized}"),
        2 => warn!("[mod:{mod_id}] {sanitized}"),
        _ => error!("[mod:{mod_id}] {sanitized}"),
    }
    i32::from(truncated)
}

fn dispatch_host_call(world: &dyn BrainWorld, op: i32, a: i32, b: i32, c: i32) -> i32 {
    match op {
        host_op::BLOCK => world.block(a, b, c) as i32,
        host_op::TOP_HEIGHT => world.top_height(a, b),
        host_op::IS_LOG => i32::from(world.is_log(a, b, c)),
        host_op::IS_LEAF => i32::from(world.is_leaf(a, b, c)),
        host_op::IS_COLLIDABLE => i32::from(world.is_collidable(a, b, c)),
        _ => -1,
    }
}

fn call_raw_abi_parts<T>(
    store: &mut Store<HostState>,
    memory: Memory,
    alloc: TypedFunc<i32, i32>,
    free: TypedFunc<(i32, i32), ()>,
    func: TypedFunc<(i32, i32), i64>,
    req_bytes: &[u8],
    decode: impl FnOnce(&[u8]) -> Result<T, String>,
) -> Result<(T, usize), String> {
    if req_bytes.len() > MAX_MESSAGE_BYTES {
        return Err(format!(
            "request exceeds {MAX_MESSAGE_BYTES} bytes ({})",
            req_bytes.len()
        ));
    }
    let in_len = req_bytes.len();
    let in_ptr = if in_len == 0 {
        0
    } else {
        let ptr = alloc
            .call(&mut *store, in_len as i32)
            .map_err(|e| format!("sc_alloc failed: {e}"))?;
        let start = usize::try_from(ptr).map_err(|_| "sc_alloc returned negative pointer")?;
        if start
            .checked_add(in_len)
            .is_none_or(|end| end > memory.data_size(&*store))
        {
            return Err("sc_alloc returned out-of-bounds slice".into());
        }
        memory
            .write(&mut *store, start, req_bytes)
            .map_err(|e| format!("memory write failed: {e}"))?;
        ptr
    };
    let packed = func
        .call(&mut *store, (in_ptr, in_len as i32))
        .map_err(|e| format!("guest trap: {e}"))?;
    if in_len > 0 {
        free.call(&mut *store, (in_ptr, in_len as i32))
            .map_err(|e| format!("sc_free failed: {e}"))?;
    }
    let (out_ptr, out_len) = unpack_slice(packed);
    let out_len_usize = out_len as usize;
    if out_len_usize > MAX_MESSAGE_BYTES {
        return Err(format!(
            "response exceeds {MAX_MESSAGE_BYTES} bytes ({out_len_usize})"
        ));
    }
    let out_start = out_ptr as usize;
    let out_end = out_start
        .checked_add(out_len_usize)
        .filter(|&end| end <= memory.data_size(&*store))
        .ok_or("guest returned out-of-bounds slice")?;
    let response = decode(&memory.data(&*store)[out_start..out_end]);
    if out_len != 0 {
        free.call(&mut *store, (out_ptr as i32, out_len as i32))
            .map_err(|e| format!("sc_free failed: {e}"))?;
    }
    Ok((response?, out_len_usize))
}

pub fn load_mods(
    mods: &[LoadedMod],
    creatures: &CreatureDefs,
    registry: &mut BrainRegistry,
) -> Result<(), String> {
    if !mods.iter().any(|m| m.wasm.is_some()) {
        return Ok(());
    }
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    for loaded in mods {
        let Some(wasm) = loaded.wasm.as_deref() else {
            continue;
        };
        let host = WasmBrainHost::load_with_engine(
            &engine,
            &loaded.manifest.id,
            loaded.manifest.min_api,
            wasm,
            creatures,
        )?;
        for template in host.brains() {
            registry.register_batch(template.clone(), host.clone())?;
        }
    }
    Ok(())
}

/// Registers the `wasmi` mod loader with the authority simulation.
pub fn register() {
    sc_sim::simulation::register_authority_mod_loader(load_mods);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_mod_api::MoveIntent;
    use sc_mod_api::Pilot;

    struct DummyWorld;
    impl BrainWorld for DummyWorld {
        fn block(&self, x: i32, y: i32, z: i32) -> u32 {
            if x == 3 && y == 65 && z == 4 { 9 } else { 0 }
        }
        fn top_height(&self, x: i32, z: i32) -> i32 {
            if x == 3 && z == 4 { 70 } else { 64 }
        }
        fn is_log(&self, x: i32, y: i32, z: i32) -> bool {
            x == 3 && (65..=69).contains(&y) && z == 4
        }
        fn is_leaf(&self, _x: i32, y: i32, _z: i32) -> bool {
            y == 70
        }
        fn is_collidable(&self, _x: i32, y: i32, _z: i32) -> bool {
            y <= 64
        }
    }

    fn base_defs() -> CreatureDefs {
        sc_world::creatures::test_defs().unwrap().clone()
    }

    fn healthy_wat(init_json: &str, tick_bytes: &[u8]) -> Vec<u8> {
        let init_esc = init_json.replace('"', "\\\"");
        let tick_esc: String = tick_bytes.iter().map(|b| format!("\\{b:02x}")).collect();
        let init_len = init_json.len();
        let tick_offset = 256usize;
        let tick_packed = sc_mod_api::pack_slice(tick_offset as u32, tick_bytes.len() as u32);
        let src = format!(
            r#"(module
                (import "sc" "sc_host_call" (func $host (param i32 i32 i32 i32) (result i32)))
                (memory (export "memory") 2)
                (global $bump (mut i32) (i32.const 4096))
                (data (i32.const 0) "{init_esc}")
                (data (i32.const {tick_offset}) "{tick_esc}")
                (func (export "sc_alloc") (param $n i32) (result i32)
                    (local $p i32)
                    (local.set $p (global.get $bump))
                    (global.set $bump (i32.add (local.get $p) (local.get $n)))
                    (local.get $p))
                (func (export "sc_free") (param i32 i32))
                (func (export "sc_init") (param i32 i32) (result i64)
                    (drop (call $host (i32.const 6) (i32.const 1) (i32.const 0) (i32.const 12)))
                    (i64.const {init_len}))
                (func (export "sc_brain_tick") (param i32 i32) (result i64)
                    (drop (call $host (i32.const 2) (i32.const 3) (i32.const 4) (i32.const 0)))
                    (drop (call $host (i32.const 3) (i32.const 3) (i32.const 66) (i32.const 4)))
                    (i64.const {tick_packed})))"#
        );
        wat::parse_str(&src).unwrap()
    }

    #[test]
    fn invalid_responses_free_only_valid_nonempty_slices() {
        let engine = Engine::default();
        let wasm = wat::parse_str(
            r#"(module
            (memory (export "memory") 1)
            (global $count (export "count") (mut i32) (i32.const 0))
            (global $ptr (export "ptr") (mut i32) (i32.const 0))
            (global $len (export "len") (mut i32) (i32.const 0))
            (func (export "alloc") (param i32) (result i32) (i32.const 64))
            (func (export "sc_free") (param i32 i32)
                (global.set $count (i32.add (global.get $count) (i32.const 1)))
                (global.set $ptr (local.get 0))
                (global.set $len (local.get 1)))
            (func (export "tick") (param i32 i32) (result i64)
                (i64.load (local.get 0))))"#,
        )
        .unwrap();
        let module = Module::new(&engine, &wasm[..]).unwrap();
        let mut store = Store::new(
            &engine,
            HostState {
                mod_id: "test".into(),
                limits: StoreLimitsBuilder::new().build(),
                host_calls_remaining: 0,
                world: None,
                log_limiter: LogLimiter::new(),
            },
        );
        let instance = Linker::new(&engine)
            .instantiate_and_start(&mut store, &module)
            .unwrap();
        let memory = instance.get_memory(&store, "memory").unwrap();
        let alloc = instance.get_typed_func(&store, "alloc").unwrap();
        let free = instance.get_typed_func(&store, "sc_free").unwrap();
        let tick = instance.get_typed_func(&store, "tick").unwrap();
        for (ptr, len, expected) in [
            (65535, 2, [1, 64, 8]),
            (0, 0, [2, 64, 8]),
            (128, 1, [4, 128, 1]),
        ] {
            let req = sc_mod_api::pack_slice(ptr, len).to_le_bytes();
            let err = call_raw_abi_parts(
                &mut store,
                memory,
                alloc,
                free,
                tick,
                &req,
                bin_v1::decode::<Vec<BrainTickOutput>>,
            )
            .unwrap_err();
            assert_eq!(err.contains("out-of-bounds"), ptr == 65535);
            let observed = ["count", "ptr", "len"].map(|name| {
                instance
                    .get_global(&store, name)
                    .unwrap()
                    .get(&store)
                    .i32()
                    .unwrap()
            });
            assert_eq!(observed, expected);
        }
    }

    #[test]
    fn requires_bin_v1_and_records_minimal_stats() {
        let defs = base_defs();
        let expected = vec![BrainTickOutput {
            id: 1,
            importance: 12.0,
            pilot: Pilot {
                movement: MoveIntent::Stop,
                ..Default::default()
            },
        }];

        let bin_init = r#"{"min_api":2,"encoding":"bin-v1","brains":["Wolf_Gray"]}"#;
        let bin_tick = bin_v1::encode(&expected).unwrap();
        let bin_host =
            WasmBrainHost::load("bin_mod", 2, &healthy_wat(bin_init, &bin_tick), &defs).unwrap();
        let input = [BrainInput {
            id: 1,
            active: true,
            ..Default::default()
        }];
        let request_buffer = || {
            let guard = bin_host.runtime.lock().unwrap();
            let buf = &guard.as_ref().unwrap().req_buf;
            (buf.as_ptr(), buf.len())
        };
        assert_eq!(bin_host.update_batch(&DummyWorld, &input, &[99]), expected);
        let (ptr, len) = request_buffer();
        assert_eq!(bin_host.update_batch(&DummyWorld, &input, &[]), expected);
        assert_eq!(request_buffer(), (ptr, len - size_of::<u64>()));
        let stats = bin_host.stats().unwrap();
        assert_eq!(stats.calls, 2);
        assert_eq!(stats.creatures, 2);
        assert_eq!(stats.removed_ids, 1);
        assert!(stats.last_req_bytes > 0);
        assert_eq!(stats.last_resp_bytes, bin_tick.len());

        // Legacy JSON tick negotiation must be rejected explicitly even when min_api is valid.
        let json_init = r#"{"min_api":2,"encoding":"json","brains":["Wolf_Gray"]}"#;
        let json_tick = serde_json::to_vec(&expected).unwrap();
        assert!(
            WasmBrainHost::load("json_mod", 2, &healthy_wat(json_init, &json_tick), &defs).is_err()
        );
    }

    #[test]
    fn guest_log_enforces_bounds_utf8_truncation_and_rate_limit() {
        let init_json = r#"{"min_api":2,"encoding":"bin-v1","brains":["Wolf_Gray"]}"#;
        let init_esc = init_json.replace('"', "\\\"");
        let init_len = init_json.len();
        // Place a 3-byte UTF-8 char ('中' = E4 B8 AD) straddling byte 512 at offset 1024 + 511.
        let src = format!(
            r#"(module
                (import "sc" "sc_host_call" (func $host (param i32 i32 i32 i32) (result i32)))
                (memory (export "memory") 1)
                (data (i32.const 0) "{init_esc}")
                (data (i32.const 1535) "\e4\b8\ad")
                (func (export "sc_alloc") (param i32) (result i32) (i32.const 4096))
                (func (export "sc_free") (param i32 i32))
                (func (export "sc_init") (param i32 i32) (result i64)
                    (local $i i32)
                    ;; Invalid slice returns -1 and does not consume rate-limit burst.
                    (if (i32.ne (call $host (i32.const 6) (i32.const 1) (i32.const 999999) (i32.const 10)) (i32.const -1))
                        (then (unreachable)))
                    ;; Oversized log with multi-byte UTF-8 char split at byte 512 returns 1 (truncated).
                    (if (i32.ne (call $host (i32.const 6) (i32.const 1) (i32.const 1024) (i32.const 514)) (i32.const 1))
                        (then (unreachable)))
                    ;; Consume remaining 15 burst tokens (0 = logged), then 17th call returns 2 (rate-limited).
                    (local.set $i (i32.const 0))
                    (loop $l
                        (if (i32.ne (call $host (i32.const 6) (i32.const 1) (i32.const 0) (i32.const 8)) (i32.const 0))
                            (then (unreachable)))
                        (local.set $i (i32.add (local.get $i) (i32.const 1)))
                        (br_if $l (i32.lt_u (local.get $i) (i32.const 15))))
                    (if (i32.ne (call $host (i32.const 6) (i32.const 1) (i32.const 0) (i32.const 8)) (i32.const 2))
                        (then (unreachable)))
                    (i64.const {init_len}))
                (func (export "sc_brain_tick") (param i32 i32) (result i64)
                    (i64.const 0)))"#
        );
        let wasm = wat::parse_str(&src).unwrap();
        let host = WasmBrainHost::load("log_mod", 2, &wasm, &base_defs()).unwrap();
        assert!(!host.is_disabled());
    }

    #[test]
    fn enforces_api_range_import_whitelist_and_fault_isolation() {
        let defs = base_defs();
        let init_json = r#"{"min_api":2,"encoding":"bin-v1","brains":["Wolf_Gray"]}"#;
        let ok_tick = bin_v1::encode(&vec![BrainTickOutput {
            id: 1,
            importance: 12.0,
            pilot: Pilot {
                movement: MoveIntent::Stop,
                ..Default::default()
            },
        }])
        .unwrap();
        let healthy =
            WasmBrainHost::load("healthy", 2, &healthy_wat(init_json, &ok_tick), &defs).unwrap();
        let init_v1 = r#"{"min_api":1,"encoding":"bin-v1","brains":["Wolf_Gray"]}"#;
        let old_host_err = WasmBrainHost::load("old_api", 1, &healthy_wat(init_v1, &ok_tick), &defs)
            .err()
            .expect("expected API floor error");
        assert!(old_host_err.contains("requires API level 1"), "{old_host_err}");
        let old_resp_err = WasmBrainHost::load("old_resp", 2, &healthy_wat(init_v1, &ok_tick), &defs)
            .err()
            .expect("expected sc_init min_api error");
        assert!(old_resp_err.contains("sc_init min_api 1"), "{old_resp_err}");
        assert!(WasmBrainHost::load("bad_api", 99, &healthy_wat(init_json, &ok_tick), &defs).is_err());

        let bad_import = wat::parse_str(
            r#"(module
                (import "wasi_snapshot_preview1" "fd_write" (func (param i32 i32 i32 i32) (result i32)))
                (memory (export "memory") 1)
                (func (export "sc_alloc") (param i32) (result i32) (i32.const 0))
                (func (export "sc_free") (param i32 i32))
                (func (export "sc_init") (param i32 i32) (result i64) (i64.const 0)))"#,
        )
        .unwrap();
        assert!(WasmBrainHost::load("fs_mod", 2, &bad_import, &defs).is_err());

        let make_evil = |body: &str| {
            let init_esc = init_json.replace('"', "\\\"");
            let init_len = init_json.len();
            let src = format!(
                r#"(module
                    (import "sc" "sc_host_call" (func $host (param i32 i32 i32 i32) (result i32)))
                    (memory (export "memory") 2)
                    (data (i32.const 0) "{init_esc}")
                    (func (export "sc_alloc") (param i32) (result i32) (i32.const 512))
                    (func (export "sc_free") (param i32 i32))
                    (func (export "sc_init") (param i32 i32) (result i64)
                        (i64.const {init_len}))
                    (func (export "sc_brain_tick") (param i32 i32) (result i64)
                        {body}
                        (i64.const 0)))"#
            );
            wat::parse_str(&src).unwrap()
        };

        let loop_mod =
            WasmBrainHost::load("evil_loop", 2, &make_evil("(loop $l (br $l))"), &defs).unwrap();
        let oom_mod = WasmBrainHost::load(
            "evil_oom",
            2,
            &make_evil("(drop (memory.grow (i32.const 100)))"),
            &defs,
        )
        .unwrap();
        let spam_mod = WasmBrainHost::load(
            "evil_spam",
            2,
            &make_evil(
                "(loop $s (drop (call $host (i32.const 1) (i32.const 0) (i32.const 64) (i32.const 0))) (br $s))",
            ),
            &defs,
        )
        .unwrap();
        let forged = make_evil(
            "(i64.store (i32.const 1024) (i64.const 9223372036854775807)) (return (i64.const 4398046511112))",
        );
        let forged_mod = WasmBrainHost::load("evil_len", 2, &forged, &defs).unwrap();

        let input = [BrainInput {
            id: 1,
            active: true,
            ..Default::default()
        }];
        for evil in [&loop_mod, &oom_mod, &spam_mod, &forged_mod] {
            assert!(evil.update_batch(&DummyWorld, &input, &[]).is_empty());
            assert!(evil.is_disabled());
        }
        let ok = healthy.update_batch(&DummyWorld, &input, &[]);
        assert_eq!(ok.len(), 1);
        assert_eq!(ok[0].importance, 12.0);
        assert!(!healthy.is_disabled());
    }
}
