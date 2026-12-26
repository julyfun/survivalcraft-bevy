//! Fox runtime mod guest module built on `sc-mod-sdk`.
//! Native roaming takes over when no threat, prey or food attracts the fox.
use sc_mod_sdk::{
    BodyId, BrainInput, CreatureBrain, PerceivedBody, Pilot, export_brain_mod, log, world,
};

struct Fox {
    mode: Mode,
    failed_perch: Option<([i32; 3], f32)>,
}

#[derive(Clone, Copy)]
struct Perch {
    trunk: [i32; 3],
    point: [f32; 3],
}

enum Mode {
    Passive,
    Stalk,
    Pounce { target: BodyId, jumped: bool },
    FleeTree { perch: Perch, timer: f32 },
    RestCanopy { perch: [f32; 3], timer: f32 },
    FleeGround { target: [f32; 3], retry_timer: f32 },
    Curious,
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

fn nearest_body(
    input: &BrainInput,
    max_dist_sq: f32,
    predicate: impl Fn(&PerceivedBody) -> bool,
) -> Option<&PerceivedBody> {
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

// Split the per-tick budget between searching trees and checking escape routes.
const QUERY_BUDGET: i32 = 128;

fn ground_height(x: i32, z: i32, y: i32, budget: &mut i32) -> Option<i32> {
    if *budget < 4 {
        return None;
    }
    *budget -= 2;
    let top = world::top_height(x, z);
    let under_leaves = world::is_leaf(x, top, z);
    let start = if under_leaves {
        (top - 1).min(y + 2)
    } else {
        top
    };
    for ground in (y - 2..=start).rev() {
        if *budget < 3 {
            break;
        }
        *budget -= 1;
        let id = world::block(x, ground, z) & 1023;
        if matches!(id, 18 | 92 | 226 | 229 | 232 | 233) {
            return None;
        }
        if id == 0 {
            continue;
        }
        *budget -= 1;
        if under_leaves && world::is_leaf(x, ground, z) {
            continue;
        }
        *budget -= 1;
        if !world::is_collidable(x, ground, z) {
            continue;
        }
        return (ground <= y + 1).then_some(ground);
    }
    None
}

fn flee_ground_away(pos: [f32; 3], pred: [f32; 3]) -> [f32; 3] {
    let away = (pos[2] - pred[2]).atan2(pos[0] - pred[0]);
    let mut budget = QUERY_BUDGET;
    let mut best = pos;
    let mut farthest = 0;
    for offset in [0., 0.6, -0.6, 1.2, -1.2] {
        let (dz, dx) = (away + offset).sin_cos();
        let mut y = pos[1].floor() as i32 - 1;
        let mut last = (pos[0].floor() as i32, pos[2].floor() as i32);
        let mut blocked = false;
        for step in 1..=16 {
            let x = pos[0] + dx * (step as f32 * 0.75);
            let z = pos[2] + dz * (step as f32 * 0.75);
            let cell = (x.floor() as i32, z.floor() as i32);
            if cell != last {
                if cell.0 != last.0 && cell.1 != last.1 {
                    let bx = if dx > 0. { cell.0 as f32 } else { last.0 as f32 };
                    let bz = if dz > 0. { cell.1 as f32 } else { last.1 as f32 };
                    let tx = (bx - pos[0]) / dx;
                    let tz = (bz - pos[2]) / dz;
                    let mids = if (tx - tz).abs() < 1e-4 {
                        [Some((cell.0, last.1)), Some((last.0, cell.1))]
                    } else if tx < tz {
                        [Some((cell.0, last.1)), None]
                    } else {
                        [Some((last.0, cell.1)), None]
                    };
                    for mid in mids.into_iter().flatten() {
                        let Some(height) = ground_height(mid.0, mid.1, y, &mut budget) else {
                            blocked = true;
                            break;
                        };
                        y = height;
                    }
                    if blocked {
                        break;
                    }
                }
                let Some(height) = ground_height(cell.0, cell.1, y, &mut budget) else {
                    break;
                };
                y = height;
                last = cell;
            }
            if step > farthest {
                best = [x, y as f32 + 1., z];
                farthest = step;
            }
        }
        if farthest == 16 || budget < 4 {
            break;
        }
    }
    best
}

fn find_tree_perch(pos: [f32; 3], failed: Option<[i32; 3]>) -> Option<Perch> {
    let [bx, by, bz] = pos.map(|v| v.floor() as i32);
    let mut budget = QUERY_BUDGET;
    for r in 1..=4i32 {
        for dx in -r..=r {
            for dz in -r..=r {
                if dx.abs().max(dz.abs()) != r {
                    continue;
                }
                let (x, z) = (bx + dx, bz + dz);
                if budget == 0 {
                    return None;
                }
                budget -= 1;
                if !world::is_log(x, by, z) {
                    continue;
                }
                // The descending search and continuity check together inspect at most 14 logs.
                if budget < 15 {
                    return None;
                }
                budget -= 15;
                let top = world::top_height(x, z);
                let Some(ly) = (by + 2..=top.min(by + 14))
                    .rev()
                    .find(|&y| world::is_log(x, y, z))
                else {
                    continue;
                };
                let trunk = [x, ly, z];
                if Some(trunk) == failed || !(by + 1..ly).all(|y| world::is_log(x, y, z)) {
                    continue;
                }
                let faces = [(1, 0), (-1, 0), (0, 1), (0, -1)];
                let mut open = false;
                for (ox, oz) in faces {
                    let cost = ly - by + 2;
                    if budget < cost {
                        return None;
                    }
                    budget -= cost;
                    if (by..=ly + 1).all(|y| !world::is_collidable(x + ox, y, z + oz)) {
                        open = true;
                        break;
                    }
                }
                if !open {
                    continue;
                }
                for (ox, oz) in faces.into_iter().chain([(0, 0)]) {
                    if budget < 2 {
                        return None;
                    }
                    budget -= 2;
                    let (lx, lz) = (x + ox, z + oz);
                    if !world::is_collidable(lx, ly + 1, lz)
                        && ((ox, oz) == (0, 0) || world::is_leaf(lx, ly, lz))
                    {
                        return Some(Perch {
                            trunk,
                            point: [lx as f32 + 0.5, ly as f32 + 1., lz as f32 + 0.5],
                        });
                    }
                }
            }
        }
    }
    None
}

fn on_perch(input: &BrainInput, perch: [f32; 3]) -> bool {
    input.standing
        && dist_xz_sq(input.position, perch) <= 2.25
        && input.position[1] >= perch[1] - 0.6
}

impl CreatureBrain for Fox {
    fn new(_: u32) -> Self {
        Self {
            mode: Mode::Passive,
            failed_perch: None,
        }
    }

    fn tick(&mut self, input: &BrainInput, pilot: &mut Pilot) -> f32 {
        self.failed_perch = self
            .failed_perch
            .and_then(|(trunk, left)| (left > input.dt).then_some((trunk, left - input.dt)));
        let flee_range = match self.mode {
            Mode::FleeTree { .. } | Mode::RestCanopy { .. } | Mode::FleeGround { .. } => 18.,
            _ => 14.,
        };
        let threat = nearest_body(input, flee_range * flee_range, |b| {
            b.category & input.flee_mask != 0
        });
        if let Mode::RestCanopy { perch, timer } = &mut self.mode {
            *timer = if threat.is_some() {
                4.
            } else {
                *timer - input.dt
            };
            if *timer > 0. && on_perch(input, *perch) {
                if input.active {
                    pilot.stop();
                    if let Some(pred) = threat {
                        pilot.look_at([pred.position[0], pred.position[1] + 0.6, pred.position[2]]);
                    }
                }
                return 120.;
            }
            if threat.is_some() {
                self.mode = Mode::Passive;
            }
        }
        if let Some(pred) = threat {
            if !input.active {
                return 220.;
            }
            match &mut self.mode {
                Mode::FleeTree { perch, timer } => {
                    if on_perch(input, perch.point) {
                        self.mode = Mode::RestCanopy {
                            perch: perch.point,
                            timer: 4.,
                        };
                        pilot.stop();
                        return 120.;
                    }
                    *timer -= input.dt;
                    if *timer > 0. && (input.climbing || !input.path_stuck) {
                        pilot.move_to(perch.point, 1.25, 0.75, 400);
                        return 220.;
                    }
                    self.failed_perch = Some((perch.trunk, 6.));
                }
                Mode::FleeGround {
                    target,
                    retry_timer,
                } if *retry_timer > input.dt => {
                    *retry_timer -= input.dt;
                    pilot.move_to(*target, 1.3, 1., 200);
                    return 220.;
                }
                _ => {
                    if let Some(perch) =
                        find_tree_perch(input.position, self.failed_perch.map(|f| f.0))
                    {
                        self.mode = Mode::FleeTree { perch, timer: 7. };
                        pilot.move_to(perch.point, 1.25, 0.75, 400);
                        return 220.;
                    }
                }
            }
            let target = flee_ground_away(input.position, pred.position);
            self.mode = Mode::FleeGround {
                target,
                retry_timer: 1.5,
            };
            pilot.move_to(target, 1.3, 1., 200);
            return 220.;
        }

        if let Some(prey) = nearest_body(input, 16. * 16., |b| b.category & input.chase_mask != 0) {
            let d_sq = dist_sq(input.position, prey.position);
            let prey_eye = [prey.position[0], prey.position[1] + 0.35, prey.position[2]];
            if d_sq > 6.5 * 6.5 {
                self.mode = Mode::Stalk;
                if input.active {
                    pilot.move_to(prey.position, 0.85, 0.5, 200);
                    pilot.look_at(prey_eye);
                }
            } else {
                let mut jumped =
                    matches!(self.mode, Mode::Pounce { target, jumped: true } if target == prey.id);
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

        if input.active && !matches!(self.mode, Mode::Passive) {
            pilot.stop();
        }
        self.mode = Mode::Passive;
        0.
    }
}

export_brain_mod!(
    Fox,
    brains: ["fox:Fox"],
    on_init: || log::info("fox:Fox brain initialized"),
);
