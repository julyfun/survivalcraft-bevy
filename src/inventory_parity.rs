//! Execute the original assembly's recorded operation stream against Rust's real inventory.
use crate::inventory::Inventory;
#[cfg(test)]
use crate::item_damage;
#[cfg(test)]
use serde::{Deserialize, Serialize};
#[cfg(test)]
use serde_json::Value;

#[derive(Deserialize)]
#[cfg(test)]
struct Data {
    cases: Vec<Case>,
    damage: Vec<Damage>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Case {
    name: String,
    visible: u8,
    initial: Vec<[u32; 3]>,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Frame {
    op: Vec<Value>,
    result: Value,
    error: Option<String>,
    slots: Vec<[u32; 2]>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Damage {
    value: i32,
    damage: u32,
    get: u32,
    set: i32,
    next: i32,
}
#[derive(Serialize)]
#[cfg(test)]
pub struct Report {
    pub cases: usize,
    pub operations: usize,
    pub damage_samples: usize,
    pub differences: Vec<String>,
}
#[cfg(test)]
impl Report {
    #[cfg(test)]
    pub fn matches(&self) -> bool {
        self.differences.is_empty()
    }
}
#[cfg(test)]
pub fn verify() -> Result<Report, String> {
    let data: Data =
        serde_json::from_str(include_str!("../tests/fixtures/inventory24/reference.json"))
            .map_err(|e| e.to_string())?;
    let mut report = Report {
        cases: data.cases.len(),
        operations: 0,
        damage_samples: data.damage.len(),
        differences: Vec::new(),
    };
    for case in data.cases {
        let mut inventory = Inventory {
            visible: case.visible,
            ..Inventory::default()
        };
        for [slot, value, count] in case.initial {
            assert!(inventory.add_slot(slot as usize, value, count));
        }
        for (index, f) in case.frames.into_iter().enumerate() {
            let n = |i: usize| f.op[i].as_i64().unwrap() as u32;
            let (result, error) = match f.op[0].as_str().unwrap() {
                "acquire" => (Value::from(inventory.add(n(1), n(2))), false),
                "remove" => (
                    Value::from(inventory.remove_slot(n(1) as usize, n(2))),
                    false,
                ),
                "move" => (
                    Value::from(inventory.move_items(n(1) as usize, n(2) as usize, n(3))),
                    false,
                ),
                "drag" => (
                    Value::from(inventory.drag(n(1) as usize, n(2) as usize, n(3) != 0)),
                    false,
                ),
                "add" => {
                    // Original silently ignores invalid AddSlotItems indexes; an occupied/overfull slot throws.
                    let ok = n(1) as usize >= 26 || inventory.add_slot(n(1) as usize, n(2), n(3));
                    (if ok { Value::Bool(true) } else { Value::Null }, !ok)
                }
                _ => return Err("Unknown original inventory operation".into()),
            };
            let slots: Vec<_> = (0..26)
                .map(|i| {
                    let s = inventory.slot(i);
                    [s.value, s.count]
                })
                .collect();
            if (result != f.result || error != f.error.is_some() || slots != f.slots)
                && report.differences.len() < 12
            {
                report.differences.push(format!("{} operation {} {:?}: result {result}/{} error {error}/{:?}, slots {slots:?}/{:?}",case.name,index,f.op,f.result,f.error,f.slots));
            }
            report.operations += 1;
        }
    }
    for (i, d) in data.damage.into_iter().enumerate() {
        let v = d.value as u32;
        if (item_damage::get(v) != d.get
            || item_damage::set(v, d.damage) != d.set as u32
            || item_damage::damage(v, d.damage) != d.next as u32)
            && report.differences.len() < 12
        {
            report.differences.push(format!(
                "damage {i} value {v} +{}: get {}/{}, set {}/{}, next {}/{}",
                d.damage,
                item_damage::get(v),
                d.get,
                item_damage::set(v, d.damage),
                d.set as u32,
                item_damage::damage(v, d.damage),
                d.next as u32
            ));
        }
    }
    Ok(report)
}
pub fn prepare_course(core: &mut crate::authority::Core) -> Result<(), String> {
    use bevy::math::IVec3;
    crate::movement_parity::prepare_course(core);
    core.simulation
        .set_spawn_point([0.5, 65. + crate::locomotion::EYE, 4.5]);
    for x in -6..=6 {
        for z in -8..=8 {
            core.edit(IVec3::new(x, 64, z), 3);
            for y in 65..=73 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    core.edit(IVec3::new(0, 66, 1), 9);
    if core.simulation.player_count() == 0 {
        let (id, _) = core.join("Player".into(), None)?;
        core.disconnect(id);
        core.local_owner = Some(id);
    }
    let course_spawn = core.simulation.spawn_point();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |a| {
            a.view.position = course_spawn;
            a.view.yaw = 0.;
            a.view.pitch = -0.3;
            a.body = None;
            a.view.inventory = Inventory::default();
            a.view.selected = 0;
            for (slot, value, count) in [
                (0, 9, 5),
                (1, 3, 12),
                (2, 9, 39),
                (9, crate::item_damage::set(29, 39), 1),
                (10, 52, 12),
                (11, 49, 8),
                (12, 90, 1),
                (13, 91, 1),
                (14, 93, 1),
                (15, 21, 24),
                (16, 131, 2),
            ] {
                assert!(a.view.inventory.add_slot(slot, value, count));
            }
        })?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_inventory_operations_and_damage() {
        let report = super::verify().unwrap();
        assert!(report.matches(), "{:?}", report.differences);
    }
}
