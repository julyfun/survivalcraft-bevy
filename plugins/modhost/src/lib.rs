//! Pure-Rust WASM runtime mod host backed by `wasmi`.
//!
//! Each `server_client` mod containing `server.wasm` gets its own bounded
//! `wasmi::Store` and instance. Only the read-only terrain query function
//! `"sc"."sc_host_call"` is exposed to guest code. Any runtime trap, fuel
//! exhaustion, memory-limit breach, host-call overflow, or malformed ABI
//! message disables only that mod's brain host.
use bevy::log::warn;
use sc_mod_api::{
    API_FLOOR, API_LEVEL, BrainComponent, BrainContext, BrainInput, BrainTickOutput, BrainWorld,
    InitRequest, InitResponse, Pilot, host_op, unpack_slice,
};
use sc_sim::simulation::mod_brains::{BrainBatch, BrainRegistry};
use sc_world::{creatures::CreatureDefs, mods::LoadedMod};
use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex},
};
use wasmi::{
    Caller, Config, Engine, Error as WasmError, ExternType, Linker, Memory, Module, Store,
    StoreLimits, StoreLimitsBuilder, TypedFunc, ValType,
};

const MAX_MEMORY_BYTES: usize = 4 * 1024 * 1024;
const MAX_TABLE_ELEMENTS: usize = 4096;
const MAX_MESSAGE_BYTES: usize = 1024 * 1024;
const INIT_FUEL: u64 = 4_000_000;
const TICK_BASE_FUEL: u64 = 2_000_000;
const TICK_PER_CREATURE_FUEL: u64 = 2_000_000;
const TICK_MAX_FUEL: u64 = 32_000_000;
const HOST_CALLS_PER_CREATURE: u32 = 256;
const HOST_CALLS_MAX: u32 = 8_192;

struct ActiveWorld(*const (dyn BrainWorld + 'static));

// SAFETY: `ActiveWorld` is only populated synchronously inside `update_batch`
// while holding the host's `Mutex`, and is cleared by `WorldGuard::drop` before
// returning to the caller.
unsafe impl Send for ActiveWorld {}

struct HostState {
    limits: StoreLimits,
    host_calls_remaining: u32,
    world: Option<ActiveWorld>,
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
}

/// Isolated `wasmi` host for a single mod's `server.wasm`.
pub struct WasmBrainHost {
    mod_id: String,
    brains: Vec<String>,
    runtime: Mutex<Option<Runtime>>,
}

impl WasmBrainHost {
    /// Instantiates a mod WASM core module, enforces API/import/memory/fuel
    /// constraints, and negotiates capabilities via `sc_init`.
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
                    let state = caller.data_mut();
                    if state.host_calls_remaining == 0 {
                        return Err(WasmError::new("host call budget exceeded"));
                    }
                    state.host_calls_remaining -= 1;
                    let Some(world_ptr) = state.world.as_ref().map(|w| w.0) else {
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
                limits,
                host_calls_remaining: 0,
                world: None,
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

        let mut runtime = Runtime {
            store,
            memory,
            alloc,
            free,
            brain_tick,
        };
        let req = InitRequest {
            host_api_level: API_LEVEL,
            mod_id: mod_id.to_owned(),
            encodings: vec!["json".to_owned()],
        };
        let resp: InitResponse = call_json_abi(&mut runtime, init, &req)
            .map_err(|e| format!("Mod '{mod_id}': sc_init failed: {e}"))?;
        if !(API_FLOOR..=API_LEVEL).contains(&resp.min_api) || resp.min_api > min_api {
            return Err(format!(
                "Mod '{mod_id}' sc_init min_api {} incompatible with manifest min_api {min_api} and host range {API_FLOOR}..={API_LEVEL}",
                resp.min_api
            ));
        }
        if resp.encoding != "json" {
            return Err(format!(
                "Mod '{mod_id}': unsupported encoding '{}'",
                resp.encoding
            ));
        }
        if !resp.brains.is_empty() && runtime.brain_tick.is_none() {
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
        Ok(Arc::new(Self {
            mod_id: mod_id.to_owned(),
            brains: resp.brains,
            runtime: Mutex::new(Some(runtime)),
        }))
    }

    pub fn brains(&self) -> &[String] {
        &self.brains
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

    fn update_batch(&self, world: &dyn BrainWorld, inputs: &[BrainInput]) -> Vec<BrainTickOutput> {
        if inputs.is_empty() {
            return Vec::new();
        }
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
            .min(HOST_CALLS_MAX);
        if let Err(err) = runtime.store.set_fuel(fuel) {
            warn!("Disabling mod '{}' brain host: failed to set fuel: {err}", self.mod_id);
            *guard = None;
            return Vec::new();
        }
        // SAFETY: `world` outlives `world_guard`, which clears the pointer on drop
        // before `update_batch` returns.
        let erased: *const (dyn BrainWorld + 'static) =
            unsafe { std::mem::transmute::<*const dyn BrainWorld, *const (dyn BrainWorld + 'static)>(world) };
        let result = {
            runtime.store.data_mut().host_calls_remaining = host_calls;
            runtime.store.data_mut().world = Some(ActiveWorld(erased));
            let world_guard = WorldGuard {
                store: &mut runtime.store,
            };
            let out = call_json_abi_parts(
                world_guard.store,
                runtime.memory,
                runtime.alloc,
                runtime.free,
                brain_tick,
                inputs,
            );
            drop(world_guard);
            out
        };
        match result {
            Ok(outputs) => outputs,
            Err(err) => {
                warn!("Disabling mod '{}' brain host: {err}", self.mod_id);
                *guard = None;
                Vec::new()
            }
        }
    }
}

/// Adapts a shared [`WasmBrainHost`] to the single-creature [`BrainComponent`] trait.
pub struct WasmBrainAdapter(pub Arc<WasmBrainHost>);

impl BrainComponent for WasmBrainAdapter {
    fn update(&mut self, ctx: &BrainContext<'_>, pilot: &mut Pilot) -> f32 {
        let mut outputs = self
            .0
            .update_batch(ctx.world, std::slice::from_ref(ctx.input));
        if let Some(out) = outputs.pop() {
            *pilot = out.pilot;
            return out.importance;
        }
        0.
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

fn call_json_abi<Req, Resp>(
    runtime: &mut Runtime,
    func: TypedFunc<(i32, i32), i64>,
    req: &Req,
) -> Result<Resp, String>
where
    Req: serde::Serialize + ?Sized,
    Resp: serde::de::DeserializeOwned,
{
    call_json_abi_parts(
        &mut runtime.store,
        runtime.memory,
        runtime.alloc,
        runtime.free,
        func,
        req,
    )
}

fn call_json_abi_parts<Req, Resp>(
    store: &mut Store<HostState>,
    memory: Memory,
    alloc: TypedFunc<i32, i32>,
    free: TypedFunc<(i32, i32), ()>,
    func: TypedFunc<(i32, i32), i64>,
    req: &Req,
) -> Result<Resp, String>
where
    Req: serde::Serialize + ?Sized,
    Resp: serde::de::DeserializeOwned,
{
    let req_bytes = serde_json::to_vec(req).map_err(|e| format!("encode error: {e}"))?;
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
            .write(&mut *store, start, &req_bytes)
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
    let mut out_bytes = vec![0u8; out_end - out_start];
    if !out_bytes.is_empty() {
        memory
            .read(&*store, out_start, &mut out_bytes)
            .map_err(|e| format!("memory read failed: {e}"))?;
        free.call(&mut *store, (out_ptr as i32, out_len as i32))
            .map_err(|e| format!("sc_free failed: {e}"))?;
    }
    serde_json::from_slice(&out_bytes).map_err(|e| format!("decode error: {e}"))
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

    /// Minimal bump-allocating WASM guest that parses nothing on `sc_init`,
    /// queries terrain on `sc_brain_tick`, and returns a fixed JSON payload.
    fn healthy_wat(init_json: &str, tick_json: &str) -> Vec<u8> {
        let init_esc = init_json.replace('"', "\\\"");
        let tick_esc = tick_json.replace('"', "\\\"");
        let init_len = init_json.len();
        let tick_len = tick_json.len();
        let src = format!(
            r#"(module
                (import "sc" "sc_host_call" (func $host (param i32 i32 i32 i32) (result i32)))
                (memory (export "memory") 2)
                (global $bump (mut i32) (i32.const 1024))
                (data (i32.const 0) "{init_esc}")
                (data (i32.const 512) "{tick_esc}")
                (func (export "sc_alloc") (param $n i32) (result i32)
                    (local $p i32)
                    (local.set $p (global.get $bump))
                    (global.set $bump (i32.add (local.get $p) (local.get $n)))
                    (local.get $p))
                (func (export "sc_free") (param i32 i32))
                (func (export "sc_init") (param i32 i32) (result i64)
                    (i64.const {init_len}))
                (func (export "sc_brain_tick") (param i32 i32) (result i64)
                    (drop (call $host (i32.const 3) (i32.const 3) (i32.const 66) (i32.const 4)))
                    (drop (call $host (i32.const 2) (i32.const 3) (i32.const 4) (i32.const 0)))
                    (i64.or
                        (i64.shl (i64.const 512) (i64.const 32))
                        (i64.const {tick_len}))))"#
        );
        wat::parse_str(&src).unwrap()
    }

    #[test]
    fn valid_wasm_mod_negotiates_queries_terrain_and_adapts_brain_component() {
        let defs = base_defs();
        let init = r#"{"min_api":1,"encoding":"json","brains":["Wolf_Gray"]}"#;
        let tick = r#"[{"id":7,"importance":55.0,"pilot":{"movement":{"MoveTo":{"point":[3,70,4],"speed":1.0,"range":0.5,"max_positions":200}}}}]"#;
        let wasm = healthy_wat(init, tick);
        let host = WasmBrainHost::load("sample", 1, &wasm, &defs).unwrap();
        assert_eq!(host.brains(), &["Wolf_Gray"]);

        let outputs = host.update_batch(
            &DummyWorld,
            &[BrainInput {
                id: 7,
                active: true,
                ..Default::default()
            }],
        );
        assert_eq!(outputs.len(), 1);
        assert_eq!(outputs[0].importance, 55.0);
        assert!(matches!(outputs[0].pilot.movement, MoveIntent::MoveTo(_)));

        let mut adapter = WasmBrainAdapter(host.clone());
        let input = BrainInput {
            id: 7,
            active: true,
            ..Default::default()
        };
        let ctx = BrainContext {
            input: &input,
            world: &DummyWorld,
        };
        let mut pilot = Pilot::default();
        assert_eq!(adapter.update(&ctx, &mut pilot), 55.0);
        assert!(matches!(pilot.movement, MoveIntent::MoveTo(_)));
        assert!(!host.is_disabled());
    }

    #[test]
    fn rejects_bad_api_level_disallowed_imports_and_unknown_templates() {
        let defs = base_defs();
        let valid_init = r#"{"min_api":1,"encoding":"json","brains":["Wolf_Gray"]}"#;
        let wasm = healthy_wat(valid_init, "[]");
        assert!(WasmBrainHost::load("bad_api", API_LEVEL + 1, &wasm, &defs).is_err());

        let bad_resp = healthy_wat(
            r#"{"min_api":99,"encoding":"json","brains":[]}"#,
            "[]",
        );
        assert!(WasmBrainHost::load("bad_resp", 1, &bad_resp, &defs).is_err());

        let unknown_tpl = healthy_wat(
            r#"{"min_api":1,"encoding":"json","brains":["NoSuchCreature"]}"#,
            "[]",
        );
        assert!(WasmBrainHost::load("unknown", 1, &unknown_tpl, &defs).is_err());

        let bad_import = wat::parse_str(
            r#"(module
                (import "wasi_snapshot_preview1" "fd_write" (func (param i32 i32 i32 i32) (result i32)))
                (memory (export "memory") 1))"#,
        )
        .unwrap();
        assert!(WasmBrainHost::load("wasi", 1, &bad_import, &defs).is_err());
    }

    #[test]
    fn isolates_infinite_loop_oom_and_host_call_spam_without_affecting_healthy_mod() {
        let defs = base_defs();
        let healthy = WasmBrainHost::load(
            "healthy",
            1,
            &healthy_wat(
                r#"{"min_api":1,"encoding":"json","brains":["Wolf_Gray"]}"#,
                r#"[{"id":1,"importance":12.0,"pilot":{}}]"#,
            ),
            &defs,
        )
        .unwrap();

        let make_evil = |body: &str| {
            let init = r#"{"min_api":1,"encoding":"json","brains":["Wolf_Gray"]}"#;
            let init_esc = init.replace('"', "\\\"");
            let init_len = init.len();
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

        let loop_mod = WasmBrainHost::load(
            "evil_loop",
            1,
            &make_evil("(loop $l (br $l))"),
            &defs,
        )
        .unwrap();
        let oom_mod = WasmBrainHost::load(
            "evil_oom",
            1,
            &make_evil("(drop (memory.grow (i32.const 100)))"),
            &defs,
        )
        .unwrap();
        let spam_mod = WasmBrainHost::load(
            "evil_spam",
            1,
            &make_evil(
                "(loop $s (drop (call $host (i32.const 1) (i32.const 0) (i32.const 64) (i32.const 0))) (br $s))",
            ),
            &defs,
        )
        .unwrap();

        let input = [BrainInput {
            id: 1,
            active: true,
            ..Default::default()
        }];
        for evil in [&loop_mod, &oom_mod, &spam_mod] {
            assert!(evil.update_batch(&DummyWorld, &input).is_empty());
            assert!(evil.is_disabled());
        }
        let ok = healthy.update_batch(&DummyWorld, &input);
        assert_eq!(ok.len(), 1);
        assert_eq!(ok[0].importance, 12.0);
        assert!(!healthy.is_disabled());
    }
}
