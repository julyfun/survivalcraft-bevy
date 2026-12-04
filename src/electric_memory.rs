//! Original cell voltage persistence with dictionary slot/free-list order.
//! Live state is unlimited; original Save enumerates at most 501 entries.
use crate::electricity::Point;
use std::collections::BTreeMap;
pub type Saved = Vec<(Point, f32)>;
#[derive(Default)]
pub struct Store {
    active: bool,
    dirty: bool,
    entries: Vec<Option<(Point, f32)>>,
    index: BTreeMap<Point, usize>,
    free: Vec<usize>,
}
impl Store {
    #[cfg(test)]
    pub fn active(&self) -> bool {
        self.active
    }
    pub fn activate(&mut self) {
        if !self.active {
            self.active = true;
            self.dirty = true;
        }
    }
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }
    pub fn get(&self, point: Point) -> Option<f32> {
        self.index
            .get(&point)
            .and_then(|&i| self.entries[i].map(|(_, v)| v))
    }
    pub fn write(&mut self, point: Point, voltage: f32) {
        debug_assert!(voltage.is_finite());
        self.activate();
        if self
            .get(point)
            .is_some_and(|v| v.to_bits() == voltage.to_bits())
        {
            return;
        }
        self.dirty = true;
        if let Some(&i) = self.index.get(&point) {
            self.entries[i] = Some((point, voltage));
        } else {
            let i = if let Some(i) = self.free.pop() {
                self.entries[i] = Some((point, voltage));
                i
            } else {
                self.entries.push(Some((point, voltage)));
                self.entries.len() - 1
            };
            self.index.insert(point, i);
        }
    }
    pub fn remove(&mut self, point: Point) {
        if let Some(i) = self.index.remove(&point) {
            self.entries[i] = None;
            self.free.push(i);
            self.dirty = true;
        }
    }
    pub fn all(&self) -> Saved {
        self.entries.iter().flatten().copied().collect()
    }
    pub fn save(&self) -> Option<Saved> {
        self.active
            .then(|| self.entries.iter().flatten().take(501).copied().collect())
    }
    pub fn restore(rows: Saved) -> Result<Self, String> {
        let mut store = Self::default();
        store.activate();
        for (p, v) in rows {
            if !(0..256).contains(&p[1])
                || p[0].unsigned_abs() > 1_000_000
                || p[2].unsigned_abs() > 1_000_000
                || !v.is_finite()
                || v.abs() > 1.
            {
                return Err("Invalid persistent electric voltage".into());
            }
            store.write(p, v);
        }
        store.dirty = false;
        Ok(store)
    }
    pub fn import(text: &str) -> Result<Self, String> {
        let mut rows = Vec::new();
        for row in text.split(';').filter(|s| !s.is_empty()) {
            let parts: Vec<_> = row.split(',').collect();
            if parts.len() != 4 {
                return Err("Invalid persistent electric voltage row".into());
            }
            let p = std::array::from_fn(|i| parts[i].trim().parse::<i32>());
            let [x, y, z] = p;
            fn invalid<E>(_: E) -> String {
                "Invalid persistent electric voltage number".into()
            }
            rows.push((
                [
                    x.map_err(invalid)?,
                    y.map_err(invalid)?,
                    z.map_err(invalid)?,
                ],
                parts[3].trim().parse::<f32>().map_err(invalid)?,
            ));
        }
        Self::restore(rows)
    }
}
