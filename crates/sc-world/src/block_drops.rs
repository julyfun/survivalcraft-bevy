//! Block drop value rules. Pure packed-data transforms are exhaustively
//! derived/checked against all 18-bit data values; procedural branches retain RNG order.
use sc_core::builtin::Json;
use crate::inventory::Slot;
use sc_core::noise::Random;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Deserialize)]
pub struct Properties {
    pub index: u16,
    pub method: String,
    pub required_tool: u32,
    pub drop_id: u32,
    pub drop_count: f32,
    pub xp_count: f32,
    pub debris: bool,
    #[serde(default)]
    zero: i32,
    #[serde(default)]
    high: i32,
    #[serde(default)]
    count: u32,
    #[serde(default)]
    flag: u32,
    #[serde(default)]
    clear_xor: Vec<i32>,
    #[serde(default)]
    guard: bool,
    #[serde(default)]
    full_block: u32,
}
#[derive(Deserialize)]
struct Table {
    blocks: Vec<Properties>,
}
static TABLE: Json<Table> = Json::new(
    "block-drops metadata",
    include_bytes!("../../../data/block-drops24.json"),
)
.checked(|table| {
    if table.blocks.len() != 1024 {
        return Err("Invalid packed block table");
    }
    Ok(())
});

pub fn validate_metadata() -> Result<(), &'static str> {
    TABLE.validate()
}

pub fn properties(value: u32) -> &'static Properties {
    static DEFAULT: Properties = Properties {
        index: 0,
        method: String::new(),
        required_tool: u32::MAX,
        drop_id: 0,
        drop_count: 0.,
        xp_count: 0.,
        debris: false,
        zero: 0,
        high: 0,
        count: 0,
        flag: 0,
        clear_xor: Vec::new(),
        guard: false,
        full_block: 0,
    };
    TABLE
        .get()
        .ok()
        .and_then(|table| table.blocks.get((value & 1023) as usize))
        .unwrap_or(&DEFAULT)
}
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Outcome {
    pub drops: Vec<Slot>,
    pub debris: bool,
}
impl Outcome {
    fn add(&mut self, value: u32, count: u32) {
        self.drops.extend(std::iter::repeat_n(
            Slot { value, count: 1 },
            count as usize,
        ));
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Drops {
    seed: u32,
    pub base: BTreeMap<u16, Random>,
    pub leaf: BTreeMap<u16, Random>,
}
impl Default for Drops {
    fn default() -> Self {
        Self::new(42)
    }
}
#[derive(Clone, Copy)]
struct Parameters {
    required_tool: u32,
    drop_id: u32,
    drop_count: f32,
    xp_count: f32,
}
impl From<&Properties> for Parameters {
    fn from(p: &Properties) -> Self {
        Self {
            required_tool: p.required_tool,
            drop_id: p.drop_id,
            drop_count: p.drop_count,
            xp_count: p.xp_count,
        }
    }
}
impl Drops {
    pub fn new(seed: u32) -> Self {
        Self {
            seed,
            base: BTreeMap::new(),
            leaf: BTreeMap::new(),
        }
    }
    pub fn state(&self, index: u16) -> (u64, u64) {
        (
            self.base.get(&index).map_or_else(
                || Random::new(self.seed ^ u32::from(index)).state(),
                Random::state,
            ),
            self.leaf.get(&index).map_or_else(
                || Random::new(self.seed ^ 9217 ^ 31337 ^ u32::from(index)).state(),
                Random::state,
            ),
        )
    }
    pub fn get(&mut self, value: u32, next: u32, tool: u32) -> Outcome {
        self.evaluate(value, next, tool, Parameters::from(properties(value)))
    }
    pub fn get_for(
        &mut self,
        catalog: &crate::catalog::Catalog,
        value: u32,
        next: u32,
        tool: u32,
    ) -> Outcome {
        let params = catalog.blocks.get(&((value & 1023) as u16)).map_or_else(
            || Parameters::from(properties(value)),
            |b| Parameters {
                required_tool: b.required_tool,
                drop_id: u32::from(b.drop_id),
                drop_count: b.drop_count,
                xp_count: b.experience_count,
            },
        );
        self.evaluate(value, next, tool, params)
    }
    pub(crate) fn random(&mut self, index: u16) -> &mut Random {
        self.base
            .entry(index)
            .or_insert_with(|| Random::new(self.seed ^ u32::from(index)))
    }
    fn evaluate(&mut self, value: u32, next: u32, tool: u32, params: Parameters) -> Outcome {
        if crate::protocol_core::is_cabinet(value) {
            return Outcome { drops: Vec::new(), debris: true };
        }
        let p = properties(value);
        let data = value >> 14;
        let rng = self.random(p.index);
        let mut out = Outcome {
            drops: Vec::new(),
            debris: true,
        };
        match p.method.as_str() {
            "Block" => return base(p, rng, tool, params),
            "PaintedCubeBlock" => {
                if data & 1 == 0 {
                    return base(p, rng, tool, params);
                }
                if tool >= params.required_tool {
                    out.drops.push(Slot {
                        value: params.drop_id | (data << 14),
                        count: params.drop_count as u32,
                    });
                }
            }
            "GravelBlock" => {
                if tool >= params.required_tool {
                    if rng.unit() < 0.33 {
                        return base(p, rng, tool, params);
                    }
                    out.add(79, rng.range(1, 3) as u32);
                }
            }
            "DeciduousLeavesBlock" | "EvergreenLeavesBlock" => {
                if p.method == "DeciduousLeavesBlock" && value & 1023 == next & 1023 {
                    out.debris = false;
                    return out;
                }
                let leaf = self
                    .leaf
                    .entry(p.index)
                    .or_insert_with(|| Random::new(self.seed ^ 9217 ^ 31337 ^ u32::from(p.index)));
                if leaf.unit() < 0.25 {
                    out.add(23, 1);
                } else if p.method == "EvergreenLeavesBlock" {
                    return base(p, self.random(p.index), tool, params);
                } else {
                    out.add(
                        params.drop_id
                            | (((data & !7) | if (data >> 3) & 3 == 1 { 7 } else { 0 }) << 14),
                        1,
                    );
                }
            }
            "RyeBlock" => {
                let size = data & 7;
                let wild = data & 8 != 0;
                let (n, d) = if wild {
                    (u32::from(size > 2 && rng.unit() < 0.33), 4)
                } else {
                    match size {
                        5 => (1, 4),
                        6 => (rng.range(1, 2) as u32, 4),
                        7 => (rng.range(1, 3) as u32, 5),
                        _ => (0, 0),
                    }
                };
                out.add(173 | (d << 14), n);
                if size == 7 && !wild && rng.unit() < 0.5 {
                    out.add(248, 1);
                }
            }
            "CottonBlock" => {
                if data & 3 == 2 {
                    out.drops.push(Slot {
                        value: 173 | (6 << 14),
                        count: rng.range(1, 2) as u32,
                    });
                    if data & 8 == 0 {
                        out.add(205, rng.range(1, 2) as u32);
                        if rng.unit() < 0.5 {
                            out.add(248, 1);
                        }
                    }
                }
            }
            "BasePumpkinBlock" | "PumpkinBlock" => {
                if data & 7 < 7 {
                    out.add(
                        u32::from(p.index) | (((data & 7) | 8 | (data & 16)) << 14),
                        1,
                    );
                }
                if p.method == "PumpkinBlock" && data & 7 == 0 && data & 8 == 0 && rng.unit() < 0.5
                {
                    out.add(248, 1);
                }
            }
            "CairnBlock" => {
                out.add(79, 3);
                out.add(248, 10 + 4 * data);
                if data >= 3 {
                    out.add(111, 1);
                }
                out.add(23, 2);
                out.debris = false;
            }
            "SnowBlock" => {
                if tool >= params.required_tool {
                    out.add(85, rng.range(1, 3) as u32);
                }
            }
            "TallGrassBlock" => {
                if data & 8 == 0 {
                    out.add(19 | (data << 14), 1);
                }
            }
            "FlowerBlock" => {
                if data & 1 == 0 {
                    out.add((value & 1023) | (data << 14), 1);
                }
            }
            "FallenLeavesBlock" => {}
            "WireBlock" => {
                let new_faces = if next & 1023 == 133 {
                    (next >> 14) & 63
                } else {
                    0
                };
                let n = (data & 63 & !new_faces).count_ones();
                let color = if data & 64 != 0 { data & 1984 } else { 0 };
                out.add(133 | (color << 14), n);
                out.debris = !out.drops.is_empty();
            }
            _ => {
                if (p.guard && tool < params.required_tool)
                    || (p.method == "SlabBlock" && next & 1023 == p.full_block)
                {
                    if p.method == "SlabBlock" {
                        out.debris = false;
                    }
                    return out;
                }
                let mut v = p.high as u32;
                if p.flag != 0 && data & p.flag == 0 {
                    v = p.zero as u32;
                } else {
                    for (bit, x) in p.clear_xor.iter().enumerate() {
                        if data & (1 << bit) == 0 && p.flag & (1 << bit) == 0 {
                            v ^= *x as u32;
                        }
                    }
                }
                out.drops.push(Slot {
                    value: v,
                    count: p.count,
                });
            }
        }
        out
    }
}
fn base(p: &Properties, rng: &mut Random, tool: u32, params: Parameters) -> Outcome {
    let mut out = Outcome {
        drops: Vec::new(),
        debris: p.debris,
    };
    if tool < params.required_tool {
        return out;
    }
    if params.drop_id != 0 {
        let n = params.drop_count as u32 + u32::from(rng.unit() < params.drop_count.fract());
        out.add(params.drop_id, n);
    }
    let n = params.xp_count as u32 + u32::from(rng.unit() < params.xp_count.fract());
    out.add(248, n);
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Deserialize)]
    struct Data {
        cases: Vec<Case>,
    }
    #[derive(Deserialize)]
    struct Case {
        id: u16,
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Frame {
        value: i32,
        next: i32,
        tool: u32,
        expected: Expected,
        random_before: u64,
        random_after: u64,
        leaf_before: u64,
        leaf_after: u64,
    }
    #[derive(Deserialize)]
    struct Expected {
        drops: Vec<ExpectedDrop>,
        debris: bool,
    }
    #[derive(Deserialize)]
    struct ExpectedDrop {
        value: i32,
        count: u32,
    }
    #[test]
    fn original_drop_overrides_and_rng_order() {
        let data: Data = serde_json::from_reader(flate2::read::GzDecoder::new(
            sc_core::test_fixtures::include_fixture_bytes!("explosion24/drops.json.gz"),
        ))
        .unwrap();
        for case in data.cases {
            let mut drops = Drops::new(9217);
            for (n, f) in case.frames.into_iter().enumerate() {
                let index = properties(case.id as u32).index;
                let before = drops.state(index);
                assert_eq!(before.0, f.random_before, "id {} frame {n} before", case.id);
                if f.leaf_before != 0 {
                    assert_eq!(
                        before.1, f.leaf_before,
                        "id {} frame {n} leaf before",
                        case.id
                    );
                }
                let out = drops.get(f.value as u32, f.next as u32, f.tool);
                let expected = Outcome {
                    drops: f
                        .expected
                        .drops
                        .into_iter()
                        .map(|d| Slot {
                            value: d.value as u32,
                            count: d.count,
                        })
                        .collect(),
                    debris: f.expected.debris,
                };
                assert_eq!(
                    out, expected,
                    "id {} frame {n} value {} next {} tool {}",
                    case.id, f.value, f.next, f.tool
                );
                let after = drops.state(index);
                assert_eq!(after.0, f.random_after, "id {} frame {n} after", case.id);
                if f.leaf_after != 0 {
                    assert_eq!(after.1, f.leaf_after, "id {} frame {n} leaf after", case.id);
                }
            }
        }
    }
}
