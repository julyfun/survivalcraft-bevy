use super::Geography;
use sc_core::noise::{Random, noise2, octaves};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const LANDFORM_SEMANTICS_VERSION: u32 = 1;
pub const MAX_LANDFORM_NODES: usize = 32;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeightProgram {
    pub version: u32,
    pub nodes: Vec<FieldOp>,
    pub height: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ridge: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldInput {
    Shore,
    Sea,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum FieldOp {
    Input(FieldInput),
    Noise2 {
        seed_offset: u32,
        freq: f32,
        octaves: u8,
        step: f32,
        persist: f32,
    },
    Add(u8, u8),
    Mul(u8, u8),
    Linear {
        src: u8,
        scale: f32,
        bias: f32,
    },
    Abs(u8),
    Floor(u8),
    Clamp {
        src: u8,
        min: f32,
        max: f32,
    },
    Smoothstep {
        edge0: f32,
        edge1: f32,
        src: u8,
    },
    Mix {
        a: u8,
        b: u8,
        t: u8,
    },
}

impl HeightProgram {
    pub fn validate(&self) -> Result<(), String> {
        use FieldOp::*;
        if self.version != LANDFORM_SEMANTICS_VERSION {
            return Err(format!("Unsupported landform version {}", self.version));
        }
        let len = self.nodes.len();
        if !(1..=MAX_LANDFORM_NODES).contains(&len) {
            return Err(format!("Expected 1..={MAX_LANDFORM_NODES} landform nodes"));
        }
        if self.height as usize >= len || self.ridge.is_some_and(|i| i as usize >= len) {
            return Err("Invalid landform output index".into());
        }
        let mut total = 0usize;
        for (i, &op) in self.nodes.iter().enumerate() {
            let prior = |src: u8| (src as usize) < i;
            let valid = match op {
                Input(_) => true,
                Noise2 {
                    freq,
                    octaves,
                    step,
                    persist,
                    ..
                } => {
                    total += octaves as usize;
                    (1..=6).contains(&octaves)
                        && total <= 24
                        && freq > 0.
                        && freq <= 1.
                        && step.is_finite()
                        && step > 0.
                        && persist.is_finite()
                        && persist >= 0.
                }
                Add(a, b) | Mul(a, b) => prior(a) && prior(b),
                Abs(src) | Floor(src) => prior(src),
                Linear { src, scale, bias } => prior(src) && scale.is_finite() && bias.is_finite(),
                Clamp { src, min, max } => {
                    prior(src) && min.is_finite() && max.is_finite() && min <= max
                }
                Smoothstep { edge0, edge1, src } => {
                    prior(src) && edge0.is_finite() && edge1.is_finite() && edge0 < edge1
                }
                Mix { a, b, t } => prior(a) && prior(b) && prior(t),
            };
            if !valid {
                return Err(format!(
                    "Invalid parameters, reference or octave budget at landform node {i}"
                ));
            }
        }
        Ok(())
    }
}

pub(super) struct CompiledLandform {
    pub program: Arc<HeightProgram>,
    offsets: [[f32; 2]; MAX_LANDFORM_NODES],
    ridge_mask: u32,
}

impl CompiledLandform {
    pub fn new(seed: u32, program: Arc<HeightProgram>) -> Self {
        assert!(program.validate().is_ok(), "invalid landform");
        let mut offsets = [[0.; 2]; MAX_LANDFORM_NODES];
        for (offset, op) in offsets.iter_mut().zip(&program.nodes) {
            if let FieldOp::Noise2 { seed_offset, .. } = op {
                let mut rng = Random::new(seed ^ seed_offset);
                *offset = std::array::from_fn(|_| 6000. * rng.unit() - 3000.);
            }
        }
        use FieldOp::*;
        let mut ridge_mask = program.ridge.map_or(0, |i| 1u32 << i);
        for (i, &op) in program.nodes.iter().enumerate().rev() {
            if ridge_mask & (1 << i) == 0 {
                continue;
            }
            ridge_mask |= match op {
                Input(_) | Noise2 { .. } => 0,
                Add(a, b) | Mul(a, b) => (1 << a) | (1 << b),
                Linear { src, .. }
                | Abs(src)
                | Floor(src)
                | Clamp { src, .. }
                | Smoothstep { src, .. } => 1 << src,
                Mix { a, b, t } => (1 << a) | (1 << b) | (1 << t),
            };
        }
        Self {
            program,
            offsets,
            ridge_mask,
        }
    }

    #[inline]
    pub fn sample(
        &self,
        geo: &Geography,
        x: f32,
        z: f32,
        shore: impl Fn() -> f32,
        height: bool,
    ) -> (f32, f32) {
        use FieldOp::*;
        let program = &self.program;
        let mut values = [0f32; MAX_LANDFORM_NODES];
        let mut cached_shore = None;
        let mut mask = if height {
            u32::MAX >> (32 - program.nodes.len())
        } else {
            self.ridge_mask
        };
        while mask != 0 {
            let i = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let op = program.nodes[i];
            let get = |j: u8| values[j as usize];
            values[i] = match op {
                Input(FieldInput::Shore) => *cached_shore.get_or_insert_with(&shore),
                Input(FieldInput::Sea) => geo.continent.ocean_level() as f32,
                Noise2 {
                    freq,
                    octaves: n,
                    step,
                    persist,
                    ..
                } => {
                    let [ox, oz] = self.offsets[i];
                    octaves(freq, n, step, persist, |f| {
                        let (u, v) = ((x + ox) * f, (z + oz) * f);
                        // Keep the skewed simplex lattice coordinates inside i32.
                        if u.abs() < 5e8 && v.abs() < 5e8 {
                            noise2(u, v)
                        } else {
                            f32::NAN
                        }
                    })
                }
                Add(a, b) => get(a) + get(b),
                Mul(a, b) => get(a) * get(b),
                Linear { src, scale, bias } => get(src) * scale + bias,
                Abs(src) => get(src).abs(),
                Floor(src) => get(src).floor(),
                Clamp { src, min, max } => get(src).clamp(min, max),
                Smoothstep { edge0, edge1, src } => {
                    let t = ((get(src) - edge0) / (edge1 - edge0)).clamp(0., 1.);
                    t * t * (3. - 2. * t)
                }
                Mix { a, b, t } => get(a) + (get(b) - get(a)) * get(t),
            };
        }
        let h = if height {
            values[program.height as usize]
        } else {
            0.
        };
        let r = program
            .ridge
            .map_or_else(|| geo.native_ridge(x, z), |i| values[i as usize]);
        (
            if h.is_finite() {
                h.clamp(10., 251.)
            } else {
                64.
            },
            if r.is_finite() { r.clamp(0., 1.) } else { 0. },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{FieldOp::*, *};

    #[test]
    fn landform_bounds_and_references() {
        let noise = |freq, octaves, step, persist| Noise2 {
            seed_offset: 0,
            freq,
            octaves,
            step,
            persist,
        };
        let node = noise(1., 6, 2., 0.5);
        let mut p = HeightProgram {
            version: 1,
            nodes: vec![node; 4],
            height: 0,
            ridge: Some(3),
        };
        assert_eq!(p.validate(), Ok(()));
        p.version = 2;
        assert!(p.validate().is_err());
        p.version = 1;
        p.height = 4;
        assert!(p.validate().is_err());
        p.height = 0;
        p.ridge = Some(4);
        assert!(p.validate().is_err());
        p.ridge = None;
        for nodes in [
            vec![],
            vec![node; 5],
            vec![Input(FieldInput::Sea); 33],
            vec![Abs(1), node],
            vec![Floor(0)],
        ] {
            p.nodes = nodes;
            assert!(p.validate().is_err());
        }
        for op in [
            noise(0., 1, 1., 1.),
            noise(1.1, 1, 1., 1.),
            noise(f32::NAN, 1, 1., 1.),
            noise(1., 0, 1., 1.),
            noise(1., 7, 1., 1.),
            noise(1., 1, 0., 1.),
            noise(1., 1, 1., -1.),
            noise(1., 1, 1., f32::INFINITY),
            Linear {
                src: 0,
                scale: f32::NAN,
                bias: 1.,
            },
            Clamp {
                src: 0,
                min: 2.,
                max: 1.,
            },
            Smoothstep {
                src: 0,
                edge0: 1.,
                edge1: 1.,
            },
            Mix { a: 0, b: 0, t: 1 },
        ] {
            p.nodes = vec![node, op];
            assert!(p.validate().is_err(), "{op:?}");
        }
    }

    #[test]
    fn landform_ridge_skips_unrelated_shore_and_reuses_shared_input() {
        let geo = Geography::new(1, Default::default());
        let program = HeightProgram {
            version: 1,
            nodes: vec![
                Input(FieldInput::Shore),
                Input(FieldInput::Sea),
                Input(FieldInput::Shore),
                Add(0, 2),
                Linear {
                    src: 1,
                    scale: 0.01,
                    bias: 0.,
                },
                Abs(4),
            ],
            height: 3,
            ridge: Some(5),
        };
        let field = CompiledLandform::new(1, Arc::new(program));
        let calls = std::cell::Cell::new(0);
        let shore = || {
            calls.set(calls.get() + 1);
            24.
        };
        let ridge = field.sample(&geo, 0., 0., shore, false).1;
        assert_eq!(calls.get(), 0);
        assert_eq!(ridge, 0.64);
        assert_eq!(field.sample(&geo, 0., 0., shore, true), (48., ridge));
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn landform_nonfinite_and_native_ridge_fallbacks() {
        let mut program = HeightProgram {
            version: 1,
            nodes: vec![
                Input(FieldInput::Sea),
                Linear {
                    src: 0,
                    scale: f32::MAX,
                    bias: 0.,
                },
            ],
            height: 1,
            ridge: Some(1),
        };
        let geo = |p| Geography::with_landform(42, Default::default(), p);
        assert_eq!(
            geo(Some(Arc::new(program.clone()))).height_and_ridge(7., -9., 0.),
            (64., 0.)
        );
        program.ridge = None;
        let g = geo(Some(Arc::new(program)));
        assert_eq!(g.height_and_ridge(7., -9., 0.).1, geo(None).ridge(7., -9.));
    }
}
