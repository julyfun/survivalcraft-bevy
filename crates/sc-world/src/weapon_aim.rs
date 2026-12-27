//! Weapon aim domain rules, shared by authority and validation tests.
//! Logical rays and callbacks only: no keyboard, window, renderer or localized text.
use crate::explosions::{normalized, pow};
use sc_core::noise::{self, Random};
use bevy::math::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug)]
pub enum Phase {
    InProgress,
    Cancelled,
    Completed,
}
#[derive(Default, Clone)]
pub struct State {
    pub start: Option<f64>,
    pub pose: Option<Pose>,
}
#[derive(Clone, Default)]
pub struct Session {
    pub binding: Option<(usize, u32)>,
    pub state: State,
    pub view: Option<View>,
    pub scope: Option<ScopeView>,
    pub zoom_level: u8,
    pub zoom_since: f64,
    pub zoom_slot: u8,
    pub direction: Vec3,
    pub blocked: bool,
    pub last_action: f64,
}
impl Session {
    pub fn clear_zoom(&mut self) {
        self.zoom_level = 0;
        self.scope = None;
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub hand: f32,
    pub offset: Vec3,
    pub rotation: Vec3,
}
pub struct Context {
    pub time: f64,
    pub dt: f32,
    pub value: u32,
    pub phase: Phase,
    pub eye: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub direction: Vec3,
    pub velocity: Vec3,
    pub crouch: f32,
    pub strength: f32,
    pub immersion: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Notice {
    LoadArrow,
    DrawCrossbow,
    LoadBolt,
    LoadPowder,
    BlindShot,
    RequiresLevel { item: u32, level: u32 },
    PvpDisabled,
}
#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Statistics {
    pub attacks: u64,
    pub hits: u64,
    pub kills: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScopeView {
    pub slot: u8,
    pub level: u8,
    pub blur: f32,
}
pub const SCOPE_SETTLE_SECS: f32 = 0.30;
pub const ACCURATE_SPEED_RATIO: f32 = 0.72;

/// Returns `(spread, blur)` for a scoped musket shot based on zoom state, settle time, speed, and stance.
pub fn scope_inaccuracy(
    zoom_level: u8,
    elapsed_since_zoom: f32,
    horiz_speed: f32,
    base_walk_speed: f32,
    standing: bool,
    crouch: f32,
) -> (f32, f32) {
    let speed_ratio = horiz_speed / base_walk_speed.max(0.01);
    let move_penalty = ((speed_ratio - ACCURATE_SPEED_RATIO).max(0.0)
        / (1.0 - ACCURATE_SPEED_RATIO))
        .min(1.5)
        * 0.11;
    let air_penalty = if standing { 0.0 } else { 0.18 };
    if zoom_level == 0 {
        let base = if crouch > 0.0 { 0.09 } else { 0.14 };
        return (base + move_penalty + air_penalty, 1.0);
    }
    let settle_t = (elapsed_since_zoom.max(0.0) / SCOPE_SETTLE_SECS).clamp(0.0, 1.0);
    let settle_penalty = 0.09 * (1.0 - settle_t).powi(2);
    let spread = settle_penalty + move_penalty + air_penalty;
    let blur = (spread / 0.09).clamp(0.0, 1.0);
    (spread, blur)
}

#[allow(clippy::too_many_arguments)]
fn discharge_musket(
    random: &mut Random,
    c: &Context,
    mut data: u32,
    position: Vec3,
    forward: Vec3,
    aim_spread: f32,
    consume_scope: bool,
    out: &mut Output,
    mut fire: impl FnMut(Shot) -> bool,
) {
    let load = data & 3;
    let bullet = (data >> 3) & 7;
    let fired = load > 0;
    if load == 0 {
        out.notice = Some(Notice::LoadPowder);
    } else if load < 3 {
        out.notice = Some(Notice::BlindShot);
    }
    let mut launched = false;
    if fired {
        if c.immersion > 0.4 {
            sound(
                out,
                random,
                "Audio/MusketMisfire",
                Some(c.eye),
                3.,
                None,
            );
        } else {
            let (count, speed, scatter, ammo) = if load != 3 || bullet == 0 {
                (0, 0., Vec3::ZERO, 0)
            } else {
                match bullet - 1 {
                    1 => (
                        8,
                        80.,
                        Vec3::new(0.04 + aim_spread, 0.04 + aim_spread, 0.25),
                        2,
                    ),
                    2 => (1, 60., Vec3::new(0.06 + aim_spread, 0.06 + aim_spread, 0.), 2),
                    n => (1, 120., Vec3::new(aim_spread, aim_spread, 0.), n),
                }
            };
            let x = normalized(forward.cross(Vec3::Y));
            let y = normalized(forward.cross(x));
            for _ in 0..count {
                let spread = float(random, -scatter.x, scatter.x) * x
                    + float(random, -scatter.y, scatter.y) * y
                    + float(random, -scatter.z, scatter.z) * forward;
                if fire(Shot {
                    angular: Vec3::ZERO,
                    value: 214 | (ammo << 14),
                    position,
                    velocity: c.velocity + speed * (forward + spread),
                    disappear: true,
                }) {
                    launched = true;
                }
            }
            sound(out, random, "Audio/MusketFire", Some(c.eye), 10., None);
            out.smoke = Some((position + 0.3 * forward, forward));
            out.noise = Some((position, 1., 40.));
            out.impulse = -4. * forward;
        }
        data &= !3;
        out.value = set(c.value, data);
        out.wear = Some(1);
    }
    data &= !4;
    out.value = set(c.value, data);
    if consume_scope && launched {
        out.value = crate::plugin_items::consume_attachment_use(out.value);
    }
    sound(out, random, "Audio/HammerRelease", None, 0., Some(0.));
}

/// Immediate left-click firing for a musket with an attached scope (skips hammer-cock hold and hand wobble).
pub fn fire_scoped_musket(
    random: &mut Random,
    c: &Context,
    zoom_level: u8,
    aim_spread: f32,
    consume_scope: bool,
    fire: impl FnMut(Shot) -> bool,
) -> Output {
    let mut out = Output {
        value: c.value,
        ..Default::default()
    };
    let direction = normalized(c.direction);
    let (position, forward) = if zoom_level > 0 {
        (c.eye, direction)
    } else {
        let pos = c.eye + c.right * 0.3 - c.up * 0.2;
        (pos, normalized(pos + direction * 10. - pos))
    };
    discharge_musket(
        random,
        c,
        c.value >> 14,
        position,
        forward,
        aim_spread,
        consume_scope,
        &mut out,
        fire,
    );
    out
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub slot: u8,
    pub direction: [f32; 3],
    pub offset: [f32; 3],
    pub rotation: [f32; 3],
    pub hand: f32,
    pub hand_offset: [f32; 3],
    pub hand_rotation: [f32; 3],
}
#[derive(Debug)]
pub struct Sound {
    pub name: &'static str,
    pub volume: f32,
    pub pitch: f32,
    pub position: Option<Vec3>,
    pub minimum: f32,
    pub delay: Option<f32>,
}
#[derive(Clone, Debug)]
pub struct Shot {
    pub value: u32,
    pub position: Vec3,
    pub velocity: Vec3,
    pub disappear: bool,
    pub angular: Vec3,
}
#[derive(Default)]
pub struct Output {
    pub value: u32,
    // Calling DamageActiveTool(0) differs from not calling it for over-worn items.
    pub wear: Option<u32>,
    pub remove: u32,
    pub poke: bool,
    pub abort: bool,
    pub notice: Option<Notice>,
    pub sounds: Vec<Sound>,
    pub smoke: Option<(Vec3, Vec3)>,
    pub impulse: Vec3,
    pub noise: Option<(Vec3, f32, f32)>,
    pub sights: Option<Vec3>,
    pub first: Option<(Vec3, Vec3)>,
}
fn float(random: &mut Random, lo: f32, hi: f32) -> f32 {
    lo + random.unit() * (hi - lo)
}
fn oct1(x: f32) -> f32 {
    let (mut frequency, mut amplitude, mut value, mut weight) = (2., 1., 0., 0.);
    for _ in 0..3 {
        value += amplitude * noise::noise1(x * frequency);
        weight += amplitude;
        frequency *= 2.;
        amplitude *= 0.5;
    }
    value / weight
}
fn sound(
    out: &mut Output,
    random: &mut Random,
    name: &'static str,
    position: Option<Vec3>,
    minimum: f32,
    delay: Option<f32>,
) {
    out.sounds.push(Sound {
        name,
        volume: 1.,
        pitch: float(random, -0.1, 0.1),
        position,
        minimum,
        delay,
    });
}
fn set(value: u32, data: u32) -> u32 {
    (value & 1023) | (data << 14)
}
fn periodic(time: f64, dt: f32) -> bool {
    const PERIOD: f64 = 0.10000000149011612;
    let boundary = (time / PERIOD).floor() * PERIOD;
    time >= boundary && time - f64::from(dt) < boundary
}
impl State {
    /// `fire` executes at the original call site; blocked launches retain bow/bolt ammo.
    pub fn step(
        &mut self,
        random: &mut Random,
        c: &Context,
        mut fire: impl FnMut(Shot) -> bool,
    ) -> Output {
        let id = c.value & 1023;
        let mut out = Output {
            value: c.value,
            ..Default::default()
        };
        if !matches!(id, 191 | 200 | 212) {
            return out;
        }
        let start = *self.start.get_or_insert(c.time);
        let elapsed = (c.time - start) as f32;
        let time = (c.time - (c.time / 1000.).floor() * 1000.) as f32;
        let (steady, tired, after, duration, timeout) = match id {
            191 => (if c.crouch > 0. { 0.02 } else { 0.04 }, 0.25, 2.1, 5., 9.),
            200 => (if c.crouch > 0. { 0.01 } else { 0.03 }, 0.15, 2.5, 6., 10.),
            _ => (if c.crouch > 0. { 0.01 } else { 0.03 }, 0.2, 2.5, 6., 10.),
        };
        let wobble = (steady + tired * ((elapsed - after) / duration).clamp(0., 1.))
            * Vec3::new(oct1(time), oct1(time + 100.), oct1(time + 200.));
        let direction = normalized(c.direction + wobble);
        let mut data = c.value >> 14;
        match c.phase {
            Phase::InProgress => {
                if elapsed >= timeout {
                    out.abort = true;
                    return out;
                }
                if id == 212 && elapsed > 0.5 && data & 4 == 0 {
                    data |= 4;
                    out.value = set(c.value, data);
                    sound(&mut out, random, "Audio/HammerCock", None, 0., Some(0.));
                }
                self.pose = Some(match id {
                    191 => Pose {
                        hand: 1.2,
                        offset: Vec3::ZERO,
                        rotation: Vec3::new(0., -0.2, 0.),
                    },
                    200 => Pose {
                        hand: 1.3,
                        offset: Vec3::new(-0.08, -0.1, 0.07),
                        rotation: Vec3::new(-1.55, 0., 0.),
                    },
                    _ => Pose {
                        hand: 1.4,
                        offset: Vec3::new(-0.08, -0.08, 0.07),
                        rotation: Vec3::new(-1.7, 0., 0.),
                    },
                });
                out.sights = Some(direction);
                out.first = Some(match id {
                    191 => (Vec3::new(-0.2, 0.3, 0.), Vec3::new(0., -0.7, 0.)),
                    200 => (Vec3::new(-0.44, 0.3, 0.2), Vec3::new(-0.7, 0., 0.)),
                    _ => (Vec3::new(-0.42, 0.3, 0.16), Vec3::new(-0.7, 0., 0.)),
                });
                if id == 191 && periodic(c.time, c.dt) {
                    out.value = set(c.value, (data & !15) | ((data & 15) + 1).min(15));
                }
            }
            Phase::Cancelled => {
                if id == 191 {
                    out.value = set(c.value, data & !15);
                }
                if id == 212 && data & 4 != 0 {
                    out.value = set(c.value, data & !4);
                    sound(&mut out, random, "Audio/HammerUncock", None, 0., Some(0.));
                }
                self.start = None;
            }
            Phase::Completed => {
                let position = c.eye + c.right * 0.3 - c.up * 0.2;
                // Preserve original add/subtract and second normalization (single precision).
                let forward = normalized(position + direction * 10. - position);
                if matches!(id, 191 | 200) {
                    let draw = data & 15;
                    let ammo = (data >> 4) & 15;
                    out.notice = if id == 200 && draw != 15 {
                        Some(Notice::DrawCrossbow)
                    } else if ammo == 0 {
                        Some(if id == 191 {
                            Notice::LoadArrow
                        } else {
                            Notice::LoadBolt
                        })
                    } else {
                        None
                    };
                    if out.notice.is_none() {
                        let speed = if id == 191 {
                            28. * pow(draw as f32 / 15., 0.75) * (0.5 * (c.strength - 1.) + 1.)
                        } else {
                            38.
                        };
                        let scatter = if id == 191 {
                            match ammo - 1 {
                                0 => Vec3::splat(0.025),
                                1 => Vec3::splat(0.01),
                                _ => Vec3::ZERO,
                            }
                        } else {
                            Vec3::ZERO
                        };
                        let velocity = if id == 191 {
                            let x = normalized(forward.cross(Vec3::Y));
                            let y = normalized(forward.cross(x));
                            let spread = float(random, -scatter.x, scatter.x) * x
                                + float(random, -scatter.y, scatter.y) * y
                                + float(random, -scatter.z, scatter.z) * forward;
                            c.velocity + (forward + spread) * speed
                        } else {
                            c.velocity + speed * forward
                        };
                        if fire(Shot {
                            angular: Vec3::ZERO,
                            value: 192 | ((ammo - 1) << 14),
                            position,
                            velocity,
                            disappear: false,
                        }) {
                            data &= !0xf0;
                            sound(
                                &mut out,
                                random,
                                "Audio/Bow",
                                Some(if id == 191 { position } else { c.eye }),
                                3.,
                                if id == 191 { None } else { Some(0.05) },
                            );
                        }
                    }
                    out.value = set(c.value, data & !15);
                    if id == 191 {
                        out.wear = Some(if draw >= 15 { 2 } else { u32::from(draw >= 4) });
                    } else if draw > 0 {
                        out.wear = Some(1);
                        sound(
                            &mut out,
                            random,
                            "Audio/CrossbowBoing",
                            Some(c.eye),
                            3.,
                            Some(0.),
                        );
                    }
                } else {
                    if data & 4 != 0 {
                        discharge_musket(
                            random,
                            c,
                            data,
                            position,
                            forward,
                            0.,
                            false,
                            &mut out,
                            &mut fire,
                        );
                    }
                }
                self.start = None;
            }
        }
        out
    }
}

/// Projectile launch expanded owner bounds and muzzle-to-tip terrain check.
pub fn launch_position(
    position: Vec3,
    velocity: Vec3,
    tip: f32,
    owner_bounds: Option<(Vec3, Vec3)>,
    mut blocked: impl FnMut(Vec3, Vec3) -> bool,
) -> Option<Vec3> {
    let direction = normalized(velocity);
    let mut spawn = position;
    if let Some((min, max)) = owner_bounds
        && let Some(distance) = crate::raycast::box_distance(
            position + direction * 5.,
            -direction,
            min - Vec3::splat(0.4),
            max + Vec3::splat(0.4),
        )
    {
        if distance == 0. {
            return None;
        }
        spawn = position + direction * (5. - distance + 0.1);
    }
    (!blocked(position, spawn + direction * tip)).then_some(spawn)
}

#[path = "weapon_aim_tests.rs"]
#[cfg(test)]
mod tests;

pub fn supported(value: u32, throwables: &crate::throwable::Profiles) -> bool {
    crate::weapon_editor::supported(value) || throwables.supported(value)
}
