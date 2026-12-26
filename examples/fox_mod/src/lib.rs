//! Fox runtime mod guest module built on `sc-mod-sdk`.
//!
//! Drives `"fox:Fox"` with four prioritized behaviors:
//! 1. `Flee -> ClimbTree -> Rest` when threatened by `flee_mask` predators.
//! 2. `Stalk -> Pounce` when hunting `chase_mask` prey (birds / hares).
//! 3. `Curious` toward nearby players holding food.
//! 4. Deterministic `Idle / Wander`.
use sc_mod_sdk::{
    BodyId, BrainInput, CreatureBrain, PerceivedBody, Pilot, export_brain_mod, log, world,
};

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
    fn next_unit(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x.max(1);
        (x as f32) / (u32::MAX as f32)
    }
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

fn flee_ground_away(pos: [f32; 3], pred: [f32; 3]) -> [f32; 3] {
    let dx = pos[0] - pred[0];
    let dz = pos[2] - pred[2];
    let len = (dx * dx + dz * dz).sqrt().max(0.01);
    [pos[0] + (dx / len) * 12.0, pos[1], pos[2] + (dz / len) * 12.0]
}

fn find_tree_perch(pos: [f32; 3], predator: [f32; 3]) -> Option<[f32; 3]> {
    let bx = pos[0].floor() as i32;
    let by = pos[1].floor() as i32;
    let bz = pos[2].floor() as i32;
    let mut calls_left = 120i32;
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
                let top = world::top_height(x, z);
                if top < by + 3 {
                    continue;
                }
                let mut log_y = None;
                for y in (by + 2..=top).rev() {
                    if calls_left <= 0 {
                        break;
                    }
                    calls_left -= 1;
                    if world::is_log(x, y, z) {
                        log_y = Some(y);
                        break;
                    }
                }
                let Some(ly) = log_y else {
                    continue;
                };
                let mut perch = [x as f32 + 0.5, ly as f32 + 1.0, z as f32 + 0.5];
                'canopy: for ox in [-2i32, -1, 1, 2] {
                    for oz in [-2i32, -1, 1, 2] {
                        if calls_left < 2 {
                            break 'canopy;
                        }
                        let lx = x + ox;
                        let lz = z + oz;
                        calls_left -= 1;
                        if world::is_leaf(lx, ly, lz) {
                            calls_left -= 1;
                            if !world::is_collidable(lx, ly + 1, lz) {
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

impl CreatureBrain for FoxState {
    fn new(seed: u32) -> Self {
        Self {
            rng: seed.max(1),
            mode: Mode::Idle { timer: 1.5 },
        }
    }

    fn tick(&mut self, input: &BrainInput, pilot: &mut Pilot) -> f32 {
        let flee_range_sq = match self.mode {
            Mode::FleeTree { .. } | Mode::RestCanopy { .. } | Mode::FleeGround { .. } => {
                18.0 * 18.0
            }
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
            match self.mode {
                Mode::RestCanopy { timer } => {
                    self.mode = Mode::RestCanopy {
                        timer: (timer - input.dt).max(0.0),
                    };
                    if input.active {
                        pilot.stop();
                        pilot.look_at(pred_eye);
                    }
                    return 120.0;
                }
                Mode::FleeTree { perch } => {
                    if input.standing
                        && dist_xz_sq(input.position, perch) <= 2.25
                        && input.position[1] >= perch[1] - 0.6
                    {
                        self.mode = Mode::RestCanopy { timer: 4.0 };
                        if input.active {
                            pilot.stop();
                            pilot.look_at(pred_eye);
                        }
                        return 120.0;
                    }
                    if input.active {
                        pilot.move_to(perch, 1.25, 0.75, 400);
                    }
                    return 220.0;
                }
                Mode::FleeGround { retry_timer } if retry_timer > 0.0 => {
                    self.mode = Mode::FleeGround {
                        retry_timer: (retry_timer - input.dt).max(0.0),
                    };
                    if input.active {
                        pilot.move_to(flee_ground_away(input.position, pred.position), 1.3, 1.0, 200);
                    }
                    return 220.0;
                }
                _ => {
                    if input.active {
                        if let Some(perch) = find_tree_perch(input.position, pred.position) {
                            self.mode = Mode::FleeTree { perch };
                            pilot.move_to(perch, 1.25, 0.75, 400);
                        } else {
                            self.mode = Mode::FleeGround { retry_timer: 1.0 };
                            pilot.move_to(flee_ground_away(input.position, pred.position), 1.3, 1.0, 200);
                        }
                    } else {
                        self.mode = Mode::FleeGround { retry_timer: 0.0 };
                    }
                    return 220.0;
                }
            }
        } else if let Mode::RestCanopy { timer } = self.mode {
            let next_timer = timer - input.dt;
            if next_timer > 0.0 {
                self.mode = Mode::RestCanopy { timer: next_timer };
                if input.active {
                    pilot.stop();
                }
                return 120.0;
            }
            self.mode = Mode::Idle { timer: 1.0 };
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
                self.mode = Mode::Stalk;
                if input.active {
                    pilot.move_to(prey.position, 0.85, 0.5, 200);
                    pilot.look_at(prey_eye);
                }
            } else {
                let mut jumped = matches!(self.mode, Mode::Pounce { target, jumped: true } if target == prey.id);
                if input.active {
                    pilot.move_to(prey.position, 1.45, 0.5, 200);
                    if input.standing && !jumped {
                        pilot.jump(1.0);
                        jumped = true;
                    }
                    pilot.attack(prey.id);
                    pilot.look_at(prey_eye);
                }
                self.mode = Mode::Pounce {
                    target: prey.id,
                    jumped,
                };
            }
            return 90.0;
        }

        // Priority 3: Curiosity toward a player holding food.
        if let Some(player) = nearest_body(input, 12.0 * 12.0, |b| b.player && b.holding_food) {
            let d_sq = dist_sq(input.position, player.position);
            let head = [
                player.position[0],
                player.position[1] + 1.4,
                player.position[2],
            ];
            self.mode = Mode::Curious;
            if input.active {
                if d_sq > 3.2 * 3.2 {
                    pilot.move_to(player.position, 0.5, 2.5, 160);
                } else {
                    pilot.stop();
                }
                pilot.look_at(head);
            }
            return 45.0;
        }

        // Priority 4: Deterministic Idle / Wander.
        match self.mode {
            Mode::Idle { timer } => {
                let next = timer - input.dt;
                if next <= 0.0 {
                    let angle = self.next_unit() * std::f32::consts::TAU;
                    let radius = 4.0 + self.next_unit() * 3.0;
                    let target = [
                        input.position[0] + angle.cos() * radius,
                        input.position[1],
                        input.position[2] + angle.sin() * radius,
                    ];
                    self.mode = Mode::Wander { timer: 4.0, target };
                    8.0
                } else {
                    self.mode = Mode::Idle { timer: next };
                    0.0
                }
            }
            Mode::Wander { timer, target } => {
                let next = timer - input.dt;
                if next <= 0.0 || dist_xz_sq(input.position, target) <= 1.0 {
                    self.mode = Mode::Idle {
                        timer: 2.0 + self.next_unit() * 2.0,
                    };
                    0.0
                } else {
                    self.mode = Mode::Wander { timer: next, target };
                    if input.active {
                        pilot.move_to(target, 0.55, 0.75, 120);
                    }
                    8.0
                }
            }
            _ => {
                self.mode = Mode::Idle { timer: 1.5 };
                0.0
            }
        }
    }
}

export_brain_mod!(
    FoxState,
    brains: ["fox:Fox"],
    on_init: || log::info("fox:Fox brain initialized"),
);
