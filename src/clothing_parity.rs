use crate::clothing;
#[cfg(test)]
use serde::{Deserialize, Serialize};
#[cfg(test)]
use serde_json::Value;
#[derive(Deserialize)]
#[cfg(test)]
struct Reference {
    cases: Vec<Case>,
    starter: Snapshot,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Case {
    name: String,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Frame {
    op: Vec<Value>,
    result: Value,
    state: Snapshot,
}
#[derive(Deserialize, Serialize, Debug, PartialEq)]
#[cfg(test)]
struct Snapshot {
    layers: [Vec<u32>; 4],
    insulation: f32,
    least: usize,
    steed: f32,
    density: f32,
    applied: f32,
}
#[cfg(test)]
impl From<&clothing::State> for Snapshot {
    fn from(s: &clothing::State) -> Self {
        Self {
            layers: s.layers.clone(),
            insulation: s.insulation,
            least: s.least,
            steed: s.steed,
            density: s.density,
            applied: s.applied,
        }
    }
}
#[derive(Default, Serialize)]
#[cfg(test)]
pub struct Report {
    pub cases: usize,
    pub operations: usize,
    pub differences: Vec<String>,
}
#[cfg(test)]
pub fn verify() -> Result<Report, String> {
    let r: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        include_bytes!("../tests/fixtures/clothing24/reference.json.gz").as_slice(),
    ))
    .map_err(|e| e.to_string())?;
    let mut report = Report::default();
    if Snapshot::from(&clothing::State::starter(42)) != r.starter {
        return Err("Original initial Male1 clothing differs".into());
    }
    for c in r.cases {
        report.cases += 1;
        let mut s = clothing::State::default();
        for (i, f) in c.frames.into_iter().enumerate() {
            let n = |i: usize| f.op[i].as_u64().unwrap() as u32;
            let result = match f.op[0].as_str().unwrap() {
                "capacity" => {
                    let slot = s.slot(n(1) as usize);
                    serde_json::json!([0, s.process_capacity(n(2)), slot.value, slot.count])
                }
                "process" => {
                    let slot = s.process_clothing(n(2), n(4));
                    serde_json::json!([slot.value, slot.count])
                }
                "remove" => serde_json::json!(s.remove(n(1) as usize, n(2))),
                "set" => {
                    s.set(n(1) as usize, vec![n(2)]);
                    Value::Null
                }
                _ => return Err("Unknown clothing operation".into()),
            };
            report.operations += 1;
            let actual = Snapshot::from(&s);
            if (actual != f.state || result != f.result) && report.differences.len() < 10 {
                report.differences.push(format!(
                    "{} operation {i} {:?}: result {result}/{}, state {actual:?}/{:?}",
                    c.name, f.op, f.result, f.state
                ));
            }
        }
    }
    Ok(report)
}
#[derive(Deserialize)]
#[cfg(test)]
struct Dynamics {
    armor: Vec<ArmorCase>,
    wear: Vec<WearCase>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct ArmorCase {
    mode: String,
    values: Vec<u32>,
    frames: Vec<ArmorFrame>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct ArmorFrame {
    power: f32,
    remaining: f32,
    state: DynamicsSnapshot,
}
#[derive(Deserialize)]
#[cfg(test)]
struct WearCase {
    mode: String,
    wet: f32,
    dt: f32,
    values: Vec<u32>,
    frames: Vec<WearFrame>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct WearFrame {
    time: f64,
    moving: bool,
    level: f32,
    state: DynamicsSnapshot,
}
#[derive(Deserialize, Debug, PartialEq)]
#[cfg(test)]
struct DynamicsSnapshot {
    #[serde(flatten)]
    state: Snapshot,
    random: u64,
    last_time: Option<f64>,
    particles: usize,
    messages: Vec<Message>,
    drops: Vec<Drop>,
}
#[derive(Deserialize, Debug, PartialEq)]
#[cfg(test)]
struct Message {
    text: String,
    blinking: bool,
}
#[derive(Deserialize, Debug, PartialEq)]
#[cfg(test)]
struct Drop {
    value: u32,
    count: u32,
    position: [f32; 3],
}
#[derive(Default)]
#[cfg(test)]
struct Events {
    particles: usize,
    messages: Vec<Message>,
    drops: Vec<Drop>,
}
#[cfg(test)]
impl Events {
    #[cfg(test)]
    fn apply(&mut self, events: Vec<clothing::Effect>) {
        for e in events {
            match e {
                clothing::Effect::Debris => self.particles += 1,
                clothing::Effect::Message(text) => {
                    self.messages.push(Message {
                        text,
                        blinking: true,
                    });
                    if self.messages.len() > 3 {
                        self.messages.remove(0);
                    }
                }
                clothing::Effect::Drop(value) => self.drops.push(Drop {
                    value,
                    count: 1,
                    position: [0.5, 65., 0.5],
                }),
                _ => {}
            }
        }
    }
    #[cfg(test)]
    fn snapshot(&self, s: &clothing::State) -> DynamicsSnapshot {
        DynamicsSnapshot {
            state: s.into(),
            random: s.random.state(),
            last_time: s.last_time,
            particles: self.particles,
            messages: self
                .messages
                .iter()
                .map(|m| Message {
                    text: m.text.clone(),
                    blinking: m.blinking,
                })
                .collect(),
            drops: self
                .drops
                .iter()
                .map(|d| Drop {
                    value: d.value,
                    count: d.count,
                    position: d.position,
                })
                .collect(),
        }
    }
}
#[cfg(test)]
fn dressed(values: Vec<u32>) -> clothing::State {
    let mut s = clothing::State::default();
    for slot in 0..4 {
        s.set(
            slot,
            values
                .iter()
                .copied()
                .filter(|v| clothing::garment(*v).unwrap().slot == slot)
                .collect(),
        );
    }
    s
}
#[derive(Default, Serialize)]
#[cfg(test)]
pub struct DynamicsReport {
    pub armor_cases: usize,
    pub armor_queries: usize,
    pub wear_cases: usize,
    pub wear_frames: usize,
    pub differences: Vec<String>,
}
#[cfg(test)]
pub fn verify_dynamics() -> Result<DynamicsReport, String> {
    let r: Dynamics = serde_json::from_reader(flate2::read::GzDecoder::new(
        include_bytes!("../tests/fixtures/clothing24/dynamics.json.gz").as_slice(),
    ))
    .map_err(|e| e.to_string())?;
    let mut report = DynamicsReport::default();
    for (case, c) in r.armor.into_iter().enumerate() {
        report.armor_cases += 1;
        let mut s = dressed(c.values);
        let mut events = Events::default();
        for (i, f) in c.frames.into_iter().enumerate() {
            report.armor_queries += 1;
            let (remaining, effects) = s.armor(f.power, c.mode == "Creative");
            events.apply(effects);
            let actual = events.snapshot(&s);
            if (remaining != f.remaining || actual != f.state) && report.differences.len() < 8 {
                report.differences.push(format!(
                    "armor case {case} step {i}: remaining {remaining}/{}, {actual:?}/{:?}",
                    f.remaining, f.state
                ));
            }
        }
    }
    for (case, c) in r.wear.into_iter().enumerate() {
        report.wear_cases += 1;
        let mut s = dressed(c.values);
        let mut events = Events::default();
        for (i, f) in c.frames.into_iter().enumerate() {
            report.wear_frames += 1;
            events.apply(s.update(
                f.time,
                c.dt,
                f.level,
                c.mode == "Creative",
                true,
                f.moving,
                c.wet,
            ));
            let actual = events.snapshot(&s);
            if actual != f.state && report.differences.len() < 8 {
                report.differences.push(format!(
                    "wear case {case} step {i}: {actual:?}/{:?}",
                    f.state
                ));
            }
        }
    }
    Ok(report)
}
pub fn prepare_course(core: &mut crate::authority::Core) -> Result<(), String> {
    crate::inventory_parity::prepare_course(core)?;
    core.simulation.set_naked_spawn(false);
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |a| {
            let state = clothing::State::starter(a.view.id as u32);
            a.view.clothes = (&state).into();
            a.clothing = Some(state);
            a.view.inventory = crate::inventory::Inventory::default();
            a.view.selected = 0;
            for (slot, index) in [6, 14, 13, 24, 2, 3, 18, 26, 8, 27, 9, 19, 23, 4, 7, 25]
                .into_iter()
                .enumerate()
            {
                assert!(a.view.inventory.add_slot(slot, 203 | (index << 14), 1));
            }
        })?;
    }
    core.save()
}
#[derive(Default, Serialize)]
#[cfg(test)]
pub struct TransferReport {
    pub operations: usize,
    pub accepted: usize,
    pub differences: Vec<String>,
}
#[cfg(test)]
pub fn verify_transfers() -> Result<TransferReport, String> {
    #[derive(Deserialize)]
    struct Reference {
        initial: Vec<[u32; 3]>,
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Frame {
        op: Vec<Value>,
        result: bool,
        bag: Vec<[u32; 2]>,
        state: Snapshot,
    }
    let r: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        include_bytes!("../tests/fixtures/clothing24/transfers.json.gz").as_slice(),
    ))
    .map_err(|e| e.to_string())?;
    let mut s = clothing::State::default();
    let mut bag = crate::inventory::Inventory::default();
    for [i, v, n] in r.initial {
        assert!(bag.add_slot(i as usize, v, n));
    }
    let mut report = TransferReport::default();
    for (i, f) in r.frames.into_iter().enumerate() {
        let from = f.op[0].as_u64().unwrap() as usize;
        let to = f.op[1].as_u64().unwrap() as usize;
        let slot = |index: usize| {
            if index < 26 {
                bag.slot(index)
            } else {
                s.slot(index - clothing::FIRST)
            }
        };
        let source = slot(from);
        let target = slot(to);
        let moved = crate::clothing_server::transfer(
            &mut s,
            &mut bag,
            from,
            to,
            source,
            target,
            f.op[2].as_bool().unwrap(),
            f.op[3].as_bool().unwrap(),
        );
        report.operations += 1;
        report.accepted += usize::from(moved);
        let inventory: Vec<_> = (0..26)
            .map(|i| {
                let v = bag.slot(i);
                [v.value, v.count]
            })
            .collect();
        if (moved != f.result || inventory != f.bag || Snapshot::from(&s) != f.state)
            && report.differences.len() < 8
        {
            report.differences.push(format!(
                "transfer {i} {:?}: result {moved}/{}, inventory {} state {}",
                f.op,
                f.result,
                inventory == f.bag,
                Snapshot::from(&s) == f.state
            ));
        }
    }
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_clothing_widget_transfers() {
        let r = super::verify_transfers().unwrap();
        assert!(r.differences.is_empty(), "{:?}", r.differences);
    }
    #[test]
    fn original_clothing_armor_and_wear() {
        let r = super::verify_dynamics().unwrap();
        assert!(r.differences.is_empty(), "{:?}", r.differences);
    }
    #[test]
    fn original_layered_clothing_inventory() {
        let r = super::verify().unwrap();
        assert!(r.differences.is_empty(), "{:?}", r.differences);
    }
}
