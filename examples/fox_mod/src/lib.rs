//! Fox runtime mod guest module compiled to a WASM core module.
//!
//! Drives `"fox:Fox"` with four prioritized behaviors:
//! 1. `Flee -> ClimbTree -> Rest` when threatened by `flee_mask` predators.
//! 2. `Stalk -> Pounce` when hunting `chase_mask` prey (birds / hares).
//! 3. `Curious` toward nearby players holding food.
//! 4. Deterministic `Idle / Wander`.
use sc_mod_api::{
    API_FLOOR, BodyId, BrainInput, BrainTickOutput, InitRequest, InitResponse, PerceivedBody,
    Pilot, host_op, pack_slice,
};
use std::{
    collections::BTreeMap,
    mem::ManuallyDrop,
    sync::{Mutex, OnceLock},
};

#[link(wasm_import_module = "sc")]
unsafe extern "C" {
    fn sc_host_call(op: i32, a: i32, b: i32, c: i32) -> i32;
}

fn top_height(x: i32, z: i32) -> i32 {
    unsafe { sc_host_call(host_op::TOP_HEIGHT, x, z, 0) }
}

fn is_log(x: i32, y: i32, z: i32) -> bool {
    unsafe { sc_host_call(host_op::IS_LOG, x, y, z) != 0 }
}

fn is_leaf(x: i32, y: i32, z: i32) -> bool {
    unsafe { sc_host_call(host_op::IS_LEAF, x, y, z) != 0 }
}

fn is_collidable(x: i32, y: i32, z: i32) -> bool {
    unsafe { sc_host_call(host_op::IS_COLLIDABLE, x, y, z) != 0 }
}

#[unsafe(no_mangle)]
pub extern "C" fn sc_alloc(len: i32) -> i32 {
    if len <= 0 {
        return 0;
    }
    let mut buf = ManuallyDrop::new(vec![0u8; len as usize].into_boxed_slice());
    buf.as_mut_ptr() as i32
}

#[unsafe(no_mangle)]
pub extern "C" fn sc_free(ptr: i32, len: i32) {
    if ptr == 0 || len <= 0 {
        return;
    }
    unsafe {
        let slice = std::ptr::slice_from_raw_parts_mut(ptr as *mut u8, len as usize);
        drop(Box::from_raw(slice));
    }
}

fn with_input<R>(ptr: i32, len: i32, f: impl FnOnce(&[u8]) -> R) -> R {
    if ptr == 0 || len <= 0 {
        return f(&[]);
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) };
    f(slice)
}

fn write_json<T: serde::Serialize>(value: &T) -> i64 {
    let bytes = serde_json::to_vec(value).unwrap_or_default().into_boxed_slice();
    if bytes.is_empty() {
        return 0;
    }
    let len = bytes.len() as u32;
    let mut buf = ManuallyDrop::new(bytes);
    pack_slice(buf.as_mut_ptr() as u32, len)
}

#[derive(Clone, Debug)]
enum Mode {
    Idle { timer: f32 },
    Wander { timer: f32, target: [f32; 3] },
    Stalk,
    Pounce { target: BodyId, jumped: bool },
    FleeTree { perch: [f32; 3] },
    RestCanopy { timer: f32 },
    FleeGround { retry_timer: f32 },
    Curious,
}

struct FoxState {
    rng: u32,
    mode: Mode,
}

impl FoxState {
    fn new(seed: u32) -> Self {
        Self {
            rng: seed.max(1),
            mode: Mode::Idle { timer: 1.5 },
        }
    }

    fn next_unit(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x.max(1);
        (x as f32) / (u32::MAX as f32)
    }
}

fn states() -> &'static Mutex<BTreeMap<u64, FoxState>> {
    static STATES: OnceLock<Mutex<BTreeMap<u64, FoxState>>> = OnceLock::new();
    STATES.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn dist_sq(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

fn dist_xz_sq(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dz = a[2] - b[2];
    dx * dx + dz * dz
}

fn nearest_body<'a>(
    input: &'a BrainInput,
    max_dist_sq: f32,
    predicate: impl Fn(&PerceivedBody) -> bool,
) -> Option<&'a PerceivedBody> {
    let mut best: Option<(f32, &PerceivedBody)> = None;
    for body in &input.nearby {
        if body.health <= 0.0 || !predicate(body) {
            continue;
        }
        let d = dist_sq(input.position, body.position);
        if d <= max_dist_sq && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, body));
        }
    }
    best.map(|(_, body)| body)
}

fn find_tree_perch(pos: [f32; 3], predator: [f32; 3]) -> Option<[f32; 3]> {
    let bx = pos[0].floor() as i32;
    let by = pos[1].floor() as i32;
    let bz = pos[2].floor() as i32;
    let mut calls_left = 180i32;
    let mut best: Option<(f32, [f32; 3])> = None;

    for r in 1..=8i32 {
        for dx in -r..=r {
            for dz in -r..=r {
                if dx.abs().max(dz.abs()) != r {
                    continue;
                }
                if calls_left < 6 {
                    return best.map(|(_, p)| p);
                }
                let x = bx + dx;
                let z = bz + dz;
                calls_left -= 1;
                let top = top_height(x, z);
                if top < by + 3 {
                    continue;
                }
                // Check for a trunk log near the top of the column.
                let mut log_y = None;
                for y in (by + 2..=top).rev() {
                    if calls_left <= 0 {
                        break;
                    }
                    calls_left -= 1;
                    if is_log(x, y, z) {
                        log_y = Some(y);
                        break;
                    }
                }
                let Some(ly) = log_y else {
                    continue;
                };
                // Prefer a canopy leaf block adjacent to the trunk so the fox perches on top.
                let mut perch = [x as f32 + 0.5, ly as f32 + 1.0, z as f32 + 0.5];
                'canopy: for ox in [-2i32, -1, 1, 2] {
                    for oz in [-2i32, -1, 1, 2] {
                        if calls_left < 2 {
                            break 'canopy;
                        }
                        let lx = x + ox;
                        let lz = z + oz;
                        calls_left -= 1;
                        if is_leaf(lx, ly, lz) {
                            calls_left -= 1;
                            if !is_collidable(lx, ly + 1, lz) {
                                perch = [lx as f32 + 0.5, ly as f32 + 1.0, lz as f32 + 0.5];
                                break 'canopy;
                            }
                        }
                    }
                }
                let self_d = dist_xz_sq(pos, perch).sqrt();
                let pred_d = dist_xz_sq(predator, perch).sqrt();
                let score = pred_d - self_d * 0.6;
                if best.is_none_or(|(bs, _)| score > bs) {
                    best = Some((score, perch));
                }
            }
        }
        if best.is_some() && r >= 4 {
            break;
        }
    }
    best.map(|(_, p)| p)
}

fn tick_one(state: &mut FoxState, input: &BrainInput) -> BrainTickOutput {
    let mut pilot = Pilot::default();
    let flee_range_sq = match state.mode {
        Mode::FleeTree { .. } | Mode::RestCanopy { .. } | Mode::FleeGround { .. } => 18.0 * 18.0,
        _ => 14.0 * 14.0,
    };
    let threat = if input.flee_mask != 0 {
        nearest_body(input, flee_range_sq, |b| (b.category & input.flee_mask) != 0)
    } else {
        None
    };

    // Priority 1: Flee -> ClimbTree -> Rest.
    if let Some(pred) = threat {
        let pred_eye = [pred.position[0], pred.position[1] + 0.6, pred.position[2]];
        match state.mode {
            Mode::RestCanopy { timer } => {
                let next_timer = (timer - input.dt).max(0.0);
                state.mode = Mode::RestCanopy { timer: next_timer };
                if input.active {
                    pilot.stop();
                    pilot.look_at(pred_eye);
                }
                return BrainTickOutput {
                    id: input.id,
                    importance: 120.0,
                    pilot,
                };
            }
            Mode::FleeTree { perch } => {
                if input.standing
                    && dist_xz_sq(input.position, perch) <= 2.25
                    && input.position[1] >= perch[1] - 0.6
                {
                    state.mode = Mode::RestCanopy { timer: 4.0 };
                    if input.active {
                        pilot.stop();
                        pilot.look_at(pred_eye);
                    }
                    return BrainTickOutput {
                        id: input.id,
                        importance: 120.0,
                        pilot,
                    };
                }
                if input.active {
                    pilot.move_to(perch, 1.25, 0.75, 400);
                }
                return BrainTickOutput {
                    id: input.id,
                    importance: 220.0,
                    pilot,
                };
            }
            Mode::FleeGround { retry_timer } if retry_timer > 0.0 => {
                state.mode = Mode::FleeGround {
                    retry_timer: (retry_timer - input.dt).max(0.0),
                };
                if input.active {
                    let dx = input.position[0] - pred.position[0];
                    let dz = input.position[2] - pred.position[2];
                    let len = (dx * dx + dz * dz).sqrt().max(0.01);
                    let away = [
                        input.position[0] + (dx / len) * 12.0,
                        input.position[1],
                        input.position[2] + (dz / len) * 12.0,
                    ];
                    pilot.move_to(away, 1.3, 1.0, 200);
                }
                return BrainTickOutput {
                    id: input.id,
                    importance: 220.0,
                    pilot,
                };
            }
            _ => {
                if let Some(perch) = find_tree_perch(input.position, pred.position) {
                    state.mode = Mode::FleeTree { perch };
                    if input.active {
                        pilot.move_to(perch, 1.25, 0.75, 400);
                    }
                } else {
                    state.mode = Mode::FleeGround { retry_timer: 1.0 };
                    if input.active {
                        let dx = input.position[0] - pred.position[0];
                        let dz = input.position[2] - pred.position[2];
                        let len = (dx * dx + dz * dz).sqrt().max(0.01);
                        let away = [
                            input.position[0] + (dx / len) * 12.0,
                            input.position[1],
                            input.position[2] + (dz / len) * 12.0,
                        ];
                        pilot.move_to(away, 1.3, 1.0, 200);
                    }
                }
                return BrainTickOutput {
                    id: input.id,
                    importance: 220.0,
                    pilot,
                };
            }
        }
    } else if let Mode::RestCanopy { timer } = state.mode {
        let next_timer = timer - input.dt;
        if next_timer > 0.0 {
            state.mode = Mode::RestCanopy { timer: next_timer };
            if input.active {
                pilot.stop();
            }
            return BrainTickOutput {
                id: input.id,
                importance: 120.0,
                pilot,
            };
        }
        state.mode = Mode::Idle { timer: 1.0 };
    }

    // Priority 2: Stalk -> Pounce on birds / hares matching chase_mask.
    let prey = if input.chase_mask != 0 {
        nearest_body(input, 16.0 * 16.0, |b| (b.category & input.chase_mask) != 0)
    } else {
        None
    };
    if let Some(prey) = prey {
        let d_sq = dist_sq(input.position, prey.position);
        let prey_eye = [prey.position[0], prey.position[1] + 0.35, prey.position[2]];
        if d_sq > 6.5 * 6.5 {
            state.mode = Mode::Stalk;
            if input.active {
                pilot.move_to(prey.position, 0.85, 0.5, 200);
                pilot.look_at(prey_eye);
            }
        } else {
            let mut jumped = matches!(state.mode, Mode::Pounce { target, jumped: true } if target == prey.id);
            if input.active {
                pilot.move_to(prey.position, 1.45, 0.5, 200);
                if input.standing && !jumped {
                    pilot.jump(1.0);
                    jumped = true;
                }
                pilot.attack(prey.id);
                pilot.look_at(prey_eye);
            }
            state.mode = Mode::Pounce {
                target: prey.id,
                jumped,
            };
        }
        return BrainTickOutput {
            id: input.id,
            importance: 90.0,
            pilot,
        };
    }

    // Priority 3: Curiosity toward a player holding food.
    if let Some(player) = nearest_body(input, 12.0 * 12.0, |b| b.player && b.holding_food) {
        let d_sq = dist_sq(input.position, player.position);
        let head = [player.position[0], player.position[1] + 1.4, player.position[2]];
        state.mode = Mode::Curious;
        if input.active {
            if d_sq > 3.2 * 3.2 {
                pilot.move_to(player.position, 0.5, 2.5, 160);
            } else {
                pilot.stop();
            }
            pilot.look_at(head);
        }
        return BrainTickOutput {
            id: input.id,
            importance: 45.0,
            pilot,
        };
    }

    // Priority 4: Deterministic Idle / Wander.
    let importance = match state.mode {
        Mode::Idle { timer } => {
            let next = timer - input.dt;
            if next <= 0.0 {
                let angle = state.next_unit() * std::f32::consts::TAU;
                let radius = 4.0 + state.next_unit() * 3.0;
                let target = [
                    input.position[0] + angle.cos() * radius,
                    input.position[1],
                    input.position[2] + angle.sin() * radius,
                ];
                state.mode = Mode::Wander { timer: 4.0, target };
                8.0
            } else {
                state.mode = Mode::Idle { timer: next };
                0.0
            }
        }
        Mode::Wander { timer, target } => {
            let next = timer - input.dt;
            if next <= 0.0 || dist_xz_sq(input.position, target) <= 1.0 {
                state.mode = Mode::Idle {
                    timer: 2.0 + state.next_unit() * 2.0,
                };
                0.0
            } else {
                state.mode = Mode::Wander { timer: next, target };
                if input.active {
                    pilot.move_to(target, 0.55, 0.75, 120);
                }
                8.0
            }
        }
        _ => {
            state.mode = Mode::Idle { timer: 1.5 };
            0.0
        }
    };
    BrainTickOutput {
        id: input.id,
        importance,
        pilot,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn sc_init(ptr: i32, len: i32) -> i64 {
    let req: InitRequest =
        with_input(ptr, len, |bytes| serde_json::from_slice(bytes)).unwrap_or_default();
    let encoding = if req.encodings.iter().any(|e| e == "json") {
        "json"
    } else {
        ""
    };
    let resp = InitResponse {
        min_api: API_FLOOR,
        encoding: encoding.to_owned(),
        brains: vec!["fox:Fox".to_owned()],
    };
    write_json(&resp)
}

#[unsafe(no_mangle)]
pub extern "C" fn sc_brain_tick(ptr: i32, len: i32) -> i64 {
    let inputs: Vec<BrainInput> =
        with_input(ptr, len, |bytes| serde_json::from_slice(bytes)).unwrap_or_default();
    let mut map = states()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut outputs = Vec::with_capacity(inputs.len());
    for input in &inputs {
        let state = map
            .entry(input.id)
            .or_insert_with(|| FoxState::new(input.seed));
        outputs.push(tick_one(state, input));
    }
    write_json(&outputs)
}
