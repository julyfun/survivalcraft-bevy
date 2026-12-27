//! Device-independent, event-driven electric simulation. Terrain is supplied by the authority.
use sc_core::piston::BLOCK_ID as PISTON;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io::Read,
    sync::OnceLock,
};
pub type Point = [i32; 3];
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CellFace {
    pub cell: Point,
    pub face: u8,
}
impl CellFace {
    pub fn new(cell: Point, face: u8) -> Self {
        Self { cell, face }
    }
}
// Retired scalar adapter retained only for fixture tests.
pub trait World {
    fn value(&self, cell: Point) -> u32;
    fn loaded(&self, cell: Point) -> bool;
    fn change(&mut self, cell: Point, value: u32);
}
/// Read-only topology access, also usable while authoritative writes are suspended.
pub trait ReadWorld {
    fn read(&self, cell: Point) -> u32;
    fn is_loaded(&self, cell: Point) -> bool;
}
impl<T: World + ?Sized> ReadWorld for T {
    fn read(&self, cell: Point) -> u32 {
        self.value(cell)
    }
    fn is_loaded(&self, cell: Point) -> bool {
        self.loaded(cell)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Write {
    pub cell: Point,
    pub value: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Write(Write),
    AdjustPiston { cell: Point, length: u8 },
}
/// First-notification order with last-notification reset flags, as in the source.
#[derive(Default)]
pub struct Notifications {
    entries: Vec<(Point, bool)>,
    index: BTreeMap<Point, usize>,
}
impl Notifications {
    pub fn notify(&mut self, cell: Point, reset: bool) {
        if let Some(&slot) = self.index.get(&cell) {
            self.entries[slot].1 = reset;
        } else {
            self.index.insert(cell, self.entries.len());
            self.entries.push((cell, reset));
        }
    }
    pub fn drain(&mut self) -> Vec<(Point, bool)> {
        self.index.clear();
        std::mem::take(&mut self.entries)
    }
    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
struct Tables {
    ids: [u16; 12],
    paths: Vec<Option<[i8; 6]>>,
    directions: Vec<u8>,
    faces: Vec<u8>,
    wire: Vec<u8>,
    ports: Vec<u8>,
}
fn tables() -> Result<&'static Tables, &'static str> {
    static TABLES: OnceLock<Result<Tables, String>> = OnceLock::new();
    TABLES
        .get_or_init(|| {
            let mut raw = Vec::new();
            flate2::read::GzDecoder::new(&include_bytes!("../../../data/electricity24.bin.gz")[..])
                .read_to_end(&mut raw)
                .map_err(|error| format!("Cannot decompress electricity metadata: {error}"))?;
            if raw.len() != 30 + 720 + 36 + 30 + 384 + 110592 || !raw.starts_with(b"ECT24\0") {
                return Err("Invalid electricity metadata header or size".into());
            }
            let ids = std::array::from_fn(|i| u16::from_le_bytes([raw[6 + i * 2], raw[7 + i * 2]]));
            let mut at = 30;
            let mut take = |n| {
                let data = raw[at..at + n].to_vec();
                at += n;
                data
            };
            let paths = take(720)
                .chunks_exact(6)
                .map(|p| (p[0] != 128).then(|| std::array::from_fn(|i| p[i] as i8)))
                .collect();
            let directions = take(36);
            let _faces = take(30);
            let wire = take(384);
            let ports = take(110592);
            if directions.iter().any(|&value| value > 4 && value != 255)
                || ports.iter().any(|&value| value > 2 && value != 255)
            {
                return Err("Invalid electricity connection types".into());
            }
            Ok(Tables {
                ids,
                paths,
                directions,
                faces: _faces,
                wire,
                ports,
            })
        })
        .as_ref()
        .map_err(String::as_str)
}

pub fn validate_metadata() -> Result<(), &'static str> {
    tables().map(|_| ())
}
pub fn connector(value: u32, mount: u8, face: u8) -> Option<u8> {
    if mount > 5 || face > 5 {
        return None;
    }
    let id = value & 1023;
    if matches!(id, PISTON | 216) {
        return Some(0);
    }
    if let Some(kind) = device(id) {
        if mounted_face(value) != mount {
            return None;
        }
        let d = connector_direction(mount, (value >> 14 & 3) as u8, face)?;
        return match kind {
            Kind::Sensor(_) | Kind::Clock => Some(1),
            Kind::Random => match d {
                0 | 4 => Some(1),
                2 => Some(0),
                _ => None,
            },
            Kind::Bank => Some(u8::from(d == 0)),
            Kind::Table => Some(u8::from(d == 4)),
            _ => Some(0),
        };
    }
    if crate::trapdoor::is_trapdoor((value & 1023) as u16) {
        let rotation = ((value >> 14) & 3) as u8;
        return (mount == crate::trapdoor::mounting_face(value)
            && connector_direction(4, (4 - rotation) % 4, face) == Some(0))
        .then_some(0);
    }
    if crate::wire_through::supported(value) {
        return crate::wire_through::connector(value, mount, face);
    }
    if crate::signal_converter::supported(value) {
        return crate::signal_converter::connector(value, mount, face);
    }
    if crate::stateful_electric::supported(value) {
        return crate::stateful_electric::connector(value, mount, face);
    }
    if crate::delay_gates::supported(value) {
        return crate::delay_gates::connector(value, mount, face);
    }
    let t = tables().ok()?;
    let index = t.ids.iter().position(|&id| u32::from(id) == value & 1023)?;
    let port = t.ports[index * 256 * 36
        + ((value >> 14) & 255) as usize * 36
        + mount as usize * 6
        + face as usize];
    (port != 255).then_some(port)
}
pub fn connector_direction(mount: u8, rotation: u8, face: u8) -> Option<u8> {
    if mount > 5 || face > 5 {
        return None;
    }
    let direction = tables().ok()?.directions[mount as usize * 6 + face as usize];
    (direction != 255).then(|| {
        if direction < 4 {
            (direction + rotation % 4) % 4
        } else {
            direction
        }
    })
}
pub fn connector_face(mount: u8, direction: u8) -> u8 {
    tables().map_or(0, |t| t.faces[mount as usize * 5 + direction as usize])
}
pub fn connected_wire_faces(value: u32, face: u8) -> u8 {
    if face > 5 {
        return 0;
    }
    if crate::wire_through::supported(value) {
        return crate::wire_through::faces(value, face);
    }
    if value & 1023 != 133 {
        return 0;
    }
    tables().map_or(0, |table| {
        table.wire[((value >> 14) & 63) as usize * 6 + face as usize]
    })
}
pub fn connection_mask(value: u32) -> u32 {
    let data = value >> 14;
    if value & 1023 == 133 && data & 64 != 0 {
        1 << ((data >> 7) & 15)
    } else {
        i32::MAX as u32
    }
}
pub fn voltage_level(value: u32) -> u8 {
    let data = value >> 14;
    let shift = match value & 1023 {
        138 => 0,
        141 => 4,
        142 => 3,
        _ => return 15,
    };
    15 - ((data >> shift) & 15) as u8
}
pub fn set_data(value: u32, data: u32) -> u32 {
    (value & 16383) | (data << 14)
}
pub fn set_voltage(value: u32, level: u32) -> u32 {
    let shift = match value & 1023 {
        138 => 0,
        141 => 4,
        142 => 3,
        _ => return value,
    };
    set_data(
        value,
        ((value >> 14) & !(15 << shift)) | ((15 - (level & 15)) << shift),
    )
}
pub fn intensity(value: u32) -> u8 {
    ((value >> 17) & 15) as u8
}
pub fn wire(value: u32) -> bool {
    value & 1023 == 133 || crate::wire_through::supported(value)
}
pub fn rotatable(value: u32) -> bool {
    matches!(value & 1023, 157 | 183 | 186..=188)
        || crate::logic_gates::supported(value)
        || crate::delay_gates::supported(value)
        || crate::stateful_electric::supported(value)
        || crate::signal_converter::supported(value)
}
fn device(id: u32) -> Option<Kind> {
    Some(match id {
        144 | 151 | 179 | 199 => Kind::Sensor(id as u16),
        152 | 182 | 185 | 253 | 254 => Kind::Display,
        157 => Kind::Random,
        183 => Kind::Sound,
        186 => Kind::Bank,
        187 => Kind::Clock,
        188 => Kind::Table,
        147 => Kind::Detonator,
        56..=58 | 86 | 166 | 194 => Kind::Trapdoor,
        _ => return None,
    })
}
pub fn supported(value: u32) -> bool {
    crate::wire_through::supported(value)
        || matches!(value & 1023, 133 | 138 | 139 | 141 | 142 | PISTON | 216)
        || crate::trapdoor::is_trapdoor((value & 1023) as u16)
        || device(value & 1023).is_some()
        || rotatable(value)
}
pub fn is_mounted_electric(value: u32) -> bool {
    matches!(
        value & 1023,
        86 | 139 | 141 | 142 | 144 | 147 | 151 | 152 | 179 | 182 | 185 | 199 | 253 | 254
    ) || rotatable(value)
}
pub fn mounted_face(value: u32) -> u8 {
    let data = value >> 14;
    match value & 1023 {
        138 => 4,
        86 => (((data >> 1) + 4) % 6) as u8,
        141 | 144 => ((data >> 1) & 7) as u8,
        185 | 199 => (data & 3) as u8,
        56..=58 | 166 | 194 => ((data + if data & 8 == 0 { 3 } else { 1 }) & 3) as u8,
        id if crate::trapdoor::is_trapdoor(id as u16) => crate::trapdoor::mounting_face(value),
        _ if rotatable(value) => crate::logic_gates::mounted_face(value),
        _ => (data & 7) as u8,
    }
}
pub fn placement(item: u32, adjacent: u32, face: usize) -> Option<u32> {
    let data = item >> 14;
    Some(match item & 1023 {
        138 => item,
        133 => {
            let old = if adjacent & 1023 == 133 {
                adjacent >> 14 & 63
            } else {
                0
            };
            let next = old | (1 << face);
            if old == next && adjacent & 1023 == 133 {
                return Some(0);
            }
            set_data(item, (data & !63) | next)
        }
        141 => set_data(item, (face as u32) << 1),
        142 => set_data(item, face as u32),
        139 => 139 | (((data & !7) | face as u32) << 14),
        _ => return None,
    })
}
pub fn dig_wire(value: u32, index: usize) -> u32 {
    let mask = (value >> 14) & 63 & !(1 << index);
    if mask == 0 {
        0
    } else {
        set_data(value, ((value >> 14) & !63) | mask)
    }
}
fn offset(a: Point, b: [i8; 3]) -> Point {
    std::array::from_fn(|i| a[i] + i32::from(b[i]))
}
fn paths(world: &impl ReadWorld, from: CellFace) -> Vec<([i8; 6], u8, u8)> {
    connection_paths(from, |p| world.read(p))
}
/// Read-only connection query shared by simulation and terrain presentation.
/// At most twenty local paths; never scans the circuit or advances it.
pub fn connection_paths(from: CellFace, sample: impl Fn(Point) -> u32) -> Vec<([i8; 6], u8, u8)> {
    let Ok(table) = tables() else {
        return Vec::new();
    };
    if from.face > 5 {
        return Vec::new();
    }
    let mut found = Vec::new();
    let value = sample(from.cell);
    for direction in 0..5 {
        for i in 0..4 {
            let Some(path) = table.paths[from.face as usize * 20 + direction * 4 + i] else {
                break;
            };
            let Some(port) = connector(value, from.face, path[4] as u8) else {
                break;
            };
            let neighbor = sample(offset(from.cell, [path[0], path[1], path[2]]));
            let Some(other) = connector(neighbor, path[3] as u8, path[5] as u8) else {
                continue;
            };
            if (port == other && port < 2)
                || connection_mask(value) & connection_mask(neighbor) == 0
            {
                continue;
            }
            found.push((path, port, other));
        }
    }
    found
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Wire,
    Battery,
    Lamp,
    Piston,
    Trapdoor,
    Switch,
    Button,
    Gate(u16),
    Delay(u16),
    Stateful(u16),
    Converter(u16),
    Sensor(u16),
    Display,
    Clock,
    Random,
    Sound,
    Bank,
    Table,
    Detonator,
    Dispenser,
}
#[derive(Clone, Copy, Debug)]
pub enum Trigger {
    Detonate(Point),
    Dispense(Point),
    PressurePlate { cell: Point, pressed: bool },
    Sound(Point, [u8; 4]),
}
#[derive(Clone, Debug)]
pub struct Connection {
    pub other: u64,
    pub port: u8,
    pub other_port: u8,
    pub face: u8,
    pub other_face: u8,
}
#[derive(Clone, Debug)]
pub struct Node {
    pub kind: Kind,
    pub cells: Vec<CellFace>,
    pub connections: Vec<Connection>,
    pub voltage: f32,
    pub pressed_voltage: f32,
    pub pressed: bool,
    pub intensity: u8,
    rotation: u8,
    pub last_change: i32,
    internal: Option<Box<Internal>>,
}
#[derive(Clone, Debug)]
enum Internal {
    Delay(crate::delay_gates::Timing),
    Memory(crate::stateful_electric::Memory),
    Converter(crate::signal_converter::Converter),
    Piston {
        last_length: Option<u8>,
    },
    Trapdoor {
        high: bool,
        armed: bool,
    },
    Clock(u32),
    Random {
        rng: sc_core::noise::Random,
        high: bool,
    },
    Bank {
        mode: u8,
    },
}
impl Node {
    pub fn output(&self, face: u8) -> f32 {
        if let Some(Internal::Clock(ticks)) = self.internal.as_deref() {
            let Some(d) = connector_direction(self.cells[0].face, self.rotation(), face) else {
                return 0.;
            };
            return ((ticks >> [0, 12, 8, 4, 16][usize::from(d)]) & 15) as f32 / 15.;
        }
        if let Some(Internal::Memory(memory)) = self.internal.as_deref() {
            let cf = self.cells[0];
            return memory.output(connector_direction(cf.face, self.rotation(), face));
        }
        if let Some(Internal::Converter(converter)) = self.internal.as_deref() {
            return converter.output(connector_direction(
                self.cells[0].face,
                self.rotation(),
                face,
            ));
        }
        self.voltage
    }
    fn rotation(&self) -> u8 {
        self.rotation
    }
    pub fn timing(&self) -> Option<&crate::delay_gates::Timing> {
        match self.internal.as_deref() {
            Some(Internal::Delay(t)) => Some(t),
            _ => None,
        }
    }
}
#[derive(Default)]
pub struct State {
    pub step: i32,
    pub frame_start: i32,
    pub remaining: f32,
    pub simulated: usize,
    pub nodes: BTreeMap<u64, Node>,
    pub persistent: crate::electric_memory::Store,
    pub by_face: BTreeMap<CellFace, u64>,
    pub triggers: Vec<Trigger>,
    pub sensors: BTreeMap<CellFace, u16>,
    pub programs: BTreeMap<Point, Vec<u8>>,
    pub programs_dirty: bool,
    pub clock_ticks: u32,
    next_id: u64,
    notifications: Notifications,
    queue: BTreeMap<i32, Vec<u64>>,
    queued: BTreeSet<(i32, u64)>,
}
impl State {
    pub fn observes(&self, cell: Point) -> bool {
        self.by_face
            .range(CellFace::new(cell, 0)..=CellFace::new(cell, 5))
            .next()
            .is_some()
    }
    pub fn changed(&mut self, cell: Point) {
        self.notify(cell, false)
    }
    pub fn modified(&mut self, cell: Point) {
        self.notify(cell, true)
    }
    pub fn notify(&mut self, cell: Point, reset: bool) {
        self.notifications.notify(cell, reset);
    }
    pub fn drain_notifications(&mut self) -> Vec<(Point, bool)> {
        self.notifications.drain()
    }
    fn schedule(&mut self, id: u64, step: i32) {
        if step > self.step && self.queued.insert((step, id)) {
            self.queue.entry(step).or_default().push(id)
        }
    }
    fn schedule_outputs(&mut self, id: u64, step: i32) {
        let ids: Vec<_> = self
            .nodes
            .get(&id)
            .into_iter()
            .flat_map(|n| &n.connections)
            .filter(|c| c.port != 0 && c.other_port != 1)
            .map(|c| c.other)
            .collect();
        for id in ids {
            self.schedule(id, step)
        }
    }
    fn remove(&mut self, id: u64) {
        self.schedule_outputs(id, self.step + 1);
        if let Some(node) = self.nodes.remove(&id) {
            for cf in node.cells {
                self.by_face.remove(&cf);
                self.sensors.remove(&cf);
            }
            for other in node.connections {
                if let Some(neighbor) = self.nodes.get_mut(&other.other) {
                    neighbor.connections.retain(|c| c.other != id)
                }
            }
        }
    }
    fn add(&mut self, world: &impl ReadWorld, kind: Kind, cells: Vec<CellFace>) {
        if cells.is_empty() {
            return;
        }
        let value = world.read(cells[0].cell);
        self.next_id += 1;
        let id = self.next_id;
        let voltage = match kind {
            Kind::Battery => f32::from(voltage_level(value)) / 15.,
            Kind::Switch if value >> 14 & 1 != 0 => f32::from(voltage_level(value)) / 15.,
            _ => 0.,
        };
        let internal = match kind {
            Kind::Sensor(sensor) => {
                self.sensors.insert(cells[0], sensor);
                None
            }
            Kind::Clock => {
                self.sensors.insert(cells[0], 187);
                Some(Internal::Clock(0))
            }
            Kind::Random => Some(Internal::Random {
                rng: sc_core::noise::Random::new(self.step as u32 ^ id as u32),
                high: false,
            }),
            Kind::Bank => Some(Internal::Bank { mode: 0 }),
            Kind::Piston => Some(Internal::Piston { last_length: None }),
            Kind::Trapdoor => Some(Internal::Trapdoor {
                high: false,
                armed: false,
            }),
            Kind::Converter(id) => Some(Internal::Converter(
                crate::signal_converter::Converter::new(id),
            )),
            Kind::Delay(_) => Some(Internal::Delay(crate::delay_gates::Timing::new(value))),
            Kind::Stateful(id) => {
                self.persistent.activate();
                Some(Internal::Memory(crate::stateful_electric::Memory::new(
                    id,
                    self.persistent.get(cells[0].cell),
                )))
            }
            _ => None,
        };
        let mut node = Node {
            kind,
            cells,
            connections: Vec::new(),
            voltage,
            pressed_voltage: f32::from(voltage_level(value)) / 15.,
            pressed: false,
            intensity: intensity(value),
            last_change: if kind == Kind::Sound {
                self.step - 8
            } else {
                self.step
            },
            rotation: (value >> 14 & 3) as u8,
            internal: internal.map(Box::new),
        };
        if let Some(Internal::Memory(memory)) = node.internal.as_deref() {
            node.voltage = memory.output(Some(0));
        }
        for &cf in &node.cells {
            self.by_face.insert(cf, id);
            for (p, port, other_port) in paths(world, cf) {
                let other_cf = CellFace::new(offset(cf.cell, [p[0], p[1], p[2]]), p[3] as u8);
                let Some(&other) = self.by_face.get(&other_cf) else {
                    continue;
                };
                if id == other {
                    continue;
                }
                let Some(neighbor) = self.nodes.get_mut(&other) else {
                    continue;
                };
                node.connections.push(Connection {
                    other,
                    port,
                    other_port,
                    face: p[4] as u8,
                    other_face: p[5] as u8,
                });
                neighbor.connections.push(Connection {
                    other: id,
                    port: other_port,
                    other_port: port,
                    face: p[5] as u8,
                    other_face: p[4] as u8,
                });
            }
        }
        self.nodes.insert(id, node);
        self.schedule(id, self.step + 1);
        self.schedule_outputs(id, self.step + 2);
    }
    fn topology(&mut self, world: &impl ReadWorld) {
        if self.notifications.is_empty() {
            return;
        }
        let points = self.drain_notifications();
        let mut wires = Vec::new();
        let mut wire_set = BTreeSet::new();
        let mut removed = Vec::new();
        let mut removed_set = BTreeSet::new();
        let mut normals = Vec::new();
        for &(point, reset) in &points {
            if reset {
                self.persistent.remove(point);
            }
            for face in 0..6 {
                if let Some(&id) = self.by_face.get(&CellFace::new(point, face)) {
                    if self.nodes[&id].kind == Kind::Wire {
                        if wire_set.insert(point) {
                            wires.push(point)
                        }
                    } else if removed_set.insert(id) {
                        removed.push(id)
                    }
                }
            }
            let value = world.read(point);
            if wire(value) {
                if wire_set.insert(point) {
                    wires.push(point)
                }
            } else if supported(value) {
                normals.push(point)
            }
        }
        // Original wire edits invalidate nearby domains, including a previously
        // disconnected domain which the new wire has just joined.
        let mut wire_removed = Vec::new();
        let mut wire_removed_set = BTreeSet::new();
        for &point in &wires {
            for x in -1..=1 {
                for y in -1..=1 {
                    for z in -1..=1 {
                        for face in 0..6 {
                            if let Some(&id) = self
                                .by_face
                                .get(&CellFace::new(offset(point, [x, y, z]), face))
                                && self.nodes[&id].kind == Kind::Wire
                                && wire_removed_set.insert(id)
                            {
                                wire_removed.push(id)
                            }
                        }
                    }
                }
            }
        }
        for id in wire_removed {
            self.remove(id)
        }
        for id in removed {
            self.remove(id)
        }
        let mut starts = Vec::new();
        for point in wires {
            for x in -1..=1 {
                for y in -1..=1 {
                    for z in -1..=1 {
                        starts.push(offset(point, [x, y, z]));
                    }
                }
            }
        }
        let mut visited = BTreeSet::new();
        for point in starts {
            for face in 0..6 {
                let mut stack = vec![CellFace::new(point, face)];
                let mut cells = Vec::new();
                while let Some(cf) = stack.pop() {
                    if visited.contains(&cf) || !world.is_loaded(cf.cell) {
                        continue;
                    }
                    let mask = connected_wire_faces(world.read(cf.cell), cf.face);
                    for face in 0..6 {
                        if mask & (1 << face) != 0 {
                            let cf = CellFace::new(cf.cell, face);
                            visited.insert(cf);
                            cells.push(cf);
                            for (p, _, _) in paths(world, cf) {
                                stack.push(CellFace::new(
                                    offset(cf.cell, [p[0], p[1], p[2]]),
                                    p[3] as u8,
                                ))
                            }
                        }
                    }
                }
                if !cells.is_empty() {
                    self.add(world, Kind::Wire, cells)
                }
            }
        }
        for point in normals {
            let value = world.read(point);
            if matches!(value & 1023, PISTON | 216) {
                let cells = (0..6).map(|face| CellFace::new(point, face)).collect();
                self.add(
                    world,
                    if value & 1023 == PISTON {
                        Kind::Piston
                    } else {
                        Kind::Dispenser
                    },
                    cells,
                );
                continue;
            }
            let face = mounted_face(value);
            if face > 5 {
                continue;
            }
            let kind = match value & 1023 {
                138 => Kind::Battery,
                139 => Kind::Lamp,
                141 => Kind::Switch,
                142 => Kind::Button,
                id if crate::trapdoor::is_trapdoor(id as u16) => Kind::Trapdoor,
                id if crate::logic_gates::supported(id) => Kind::Gate(id as u16),
                id if crate::delay_gates::supported(id) => Kind::Delay(id as u16),
                id if crate::stateful_electric::supported(id) => Kind::Stateful(id as u16),
                id if crate::signal_converter::supported(id) => Kind::Converter(id as u16),
                id => match device(id) {
                    Some(kind) => kind,
                    None => continue,
                },
            };
            self.add(world, kind, vec![CellFace::new(point, face)]);
        }
    }
    /// Original editor callbacks may queue the old element before terrain notification.
    pub fn queue_cell(&mut self, cf: CellFace) {
        if let Some(&id) = self.by_face.get(&cf) {
            self.schedule(id, self.step + 1);
        }
    }
    pub fn drive(&mut self, cf: CellFace, level: u8, duration: i32) {
        let Some(&id) = self.by_face.get(&cf) else {
            return;
        };
        let Some(node) = self.nodes.get_mut(&id) else {
            return;
        };
        if !matches!(node.kind, Kind::Sensor(_)) {
            return;
        }
        let voltage = f32::from(level.min(15)) / 15.;
        let changed = node.voltage != voltage;
        if node.kind == Kind::Sensor(144) && (node.voltage > 0.) != (voltage > 0.) {
            self.triggers.push(Trigger::PressurePlate {
                cell: cf.cell,
                pressed: voltage > 0.,
            });
        }
        node.voltage = voltage;
        node.last_change = if duration > 0 {
            self.step + duration
        } else {
            i32::MAX
        };
        if duration > 0 {
            self.schedule(id, self.step + duration);
        }
        if changed {
            self.schedule_outputs(id, self.step + 1);
        }
    }
    /// A successful press queues one original 10-step pulse; holding does not extend it.
    pub fn press(&mut self, cf: CellFace) -> bool {
        let Some(&id) = self.by_face.get(&cf) else {
            return false;
        };
        let Some(node) = self.nodes.get_mut(&id) else {
            return false;
        };
        if node.kind != Kind::Button || node.pressed || node.voltage != 0. {
            return false;
        }
        node.pressed = true;
        self.schedule(id, self.step + 1);
        true
    }
    fn simulate(&mut self, world: &impl ReadWorld, id: u64) -> Option<Effect> {
        let node = self.nodes.get(&id)?;
        let inputs: Vec<_> = node
            .connections
            .iter()
            .filter(|c| {
                debug_assert!(c.face < 6 && c.other_face < 6);
                c.port != 1 && c.other_port != 0
            })
            .filter_map(|c| {
                self.nodes
                    .get(&c.other)
                    .map(|n| (c.face, n.output(c.other_face)))
            })
            .collect();
        let directed: Vec<_> = inputs
            .iter()
            .filter(|_| {
                matches!(
                    node.kind,
                    Kind::Stateful(_)
                        | Kind::Converter(_)
                        | Kind::Bank
                        | Kind::Table
                        | Kind::Random
                        | Kind::Sound
                )
            })
            .filter_map(|&(face, v)| {
                connector_direction(node.cells[0].face, node.rotation(), face).map(|d| (d, v))
            })
            .collect();
        let inputs: Vec<_> = inputs.into_iter().map(|(_, v)| v).collect();
        let predecessors = if node
            .timing()
            .is_some_and(|t| t.requires_predecessors(self.step))
        {
            self.delay_predecessors(id)
        } else {
            0
        };
        let node = self.nodes.get_mut(&id)?;
        let old = node.voltage;
        let mut again = None;
        let mut persistent_write = None;
        let mut converter_changed = false;
        let mut write = None;
        let cell = node.cells[0].cell;
        let level = |v: f32| (v * 15.).round_ties_even() as u8;
        let input = |dir| {
            directed
                .iter()
                .filter(|(d, _)| *d == dir)
                .map(|&(_, v)| level(v))
                .max()
        };
        match node.kind {
            Kind::Sensor(_) => {
                if self.step >= node.last_change {
                    if node.kind == Kind::Sensor(144) && old > 0. {
                        self.triggers.push(Trigger::PressurePlate {
                            cell,
                            pressed: false,
                        });
                    }
                    node.voltage = 0.;
                }
            }
            Kind::Clock => {
                let Some(Internal::Clock(ticks)) = node.internal.as_deref_mut() else {
                    unreachable!()
                };
                converter_changed = *ticks != self.clock_ticks;
                *ticks = self.clock_ticks;
                node.voltage = (*ticks & 15) as f32 / 15.;
            }
            Kind::Random => {
                let Some(Internal::Random { rng, high }) = node.internal.as_deref_mut() else {
                    unreachable!()
                };
                let clock = input(2);
                let on = clock.is_some_and(|n| n >= 8);
                if clock.is_none() || (on && !*high) {
                    node.voltage = rng.range(0, 15) as f32 / 15.;
                }
                if clock.is_none() {
                    again = Some(self.step + rng.range(25, 75));
                }
                *high = on;
            }
            Kind::Table => {
                let address = [0, 3, 2, 1].into_iter().enumerate().fold(0, |a, (i, d)| {
                    a | (usize::from(input(d).unwrap_or(0) >= 8) << i)
                });
                node.voltage = self
                    .programs
                    .get(&cell)
                    .and_then(|data| data.get(address))
                    .copied()
                    .unwrap_or(0) as f32
                    / 15.;
            }
            Kind::Bank => {
                let Some(Internal::Bank { mode }) = node.internal.as_deref_mut() else {
                    unreachable!()
                };
                let address = usize::from(input(3).unwrap_or(0) | input(1).unwrap_or(0) << 4);
                let clock = input(2);
                let next = match clock {
                    Some(0) => 0,
                    Some(1..=7) => 1,
                    _ => 2,
                };
                if next == 1 && *mode != 1 {
                    let data = self.programs.entry(cell).or_default();
                    data.resize(256, 0);
                    data[address] = input(4).unwrap_or(0);
                    self.programs_dirty = true;
                } else if next == 2 && (*mode != 2 || clock.is_none()) {
                    node.voltage = self
                        .programs
                        .get(&cell)
                        .and_then(|data| data.get(address))
                        .copied()
                        .unwrap_or(0) as f32
                        / 15.;
                }
                *mode = next;
            }
            Kind::Display => {
                let value = world.read(cell);
                let level = inputs.into_iter().map(level).max().unwrap_or(0);
                let next = (value & !(15 << 20)) | (u32::from(level) << 20);
                if value != next {
                    write = Some(Write { cell, value: next });
                }
            }
            Kind::Sound | Kind::Detonator | Kind::Dispenser => {
                let high = if node.kind == Kind::Sound {
                    input(2).or_else(|| input(4)).unwrap_or(0) > 0
                } else {
                    inputs.iter().any(|&v| v >= 0.5)
                };
                if high
                    && !node.pressed
                    && (node.kind != Kind::Sound || self.step - node.last_change >= 8)
                {
                    self.triggers.push(match node.kind {
                        Kind::Sound => {
                            node.last_change = self.step;
                            Trigger::Sound(
                                cell,
                                [
                                    input(1).unwrap_or(0),
                                    input(3).unwrap_or(2),
                                    input(0).unwrap_or(15),
                                    input(2).or_else(|| input(4)).unwrap_or(0),
                                ],
                            )
                        }
                        Kind::Detonator => Trigger::Detonate(cell),
                        _ => Trigger::Dispense(cell),
                    });
                }
                node.pressed = high;
            }
            Kind::Wire => {
                let bits = inputs
                    .into_iter()
                    .fold(0, |v, n| v | ((n * 15.).round_ties_even() as i32));
                node.voltage = bits as f32 / 15.;
            }
            Kind::Button => {
                if node.pressed {
                    node.pressed = false;
                    node.voltage = node.pressed_voltage;
                    again = Some(self.step + 10)
                } else {
                    node.voltage = 0.
                }
            }
            Kind::Piston => {
                let Some(Internal::Piston { last_length }) = node.internal.as_deref_mut() else {
                    unreachable!()
                };
                let voltage = inputs.into_iter().fold(0f32, f32::max);
                let length = ((voltage * 15.999) as i32 - 7).max(0) as u8;
                if last_length.replace(length) == Some(length) {
                    return None;
                }
                return Some(Effect::AdjustPiston {
                    cell: node.cells[0].cell,
                    length,
                });
            }
            Kind::Lamp => {
                let elapsed = self.step - node.last_change;
                let input = inputs.into_iter().fold(0f32, f32::max);
                let intensity = (((input - 0.5) * 30.).round_ties_even() as i32).clamp(0, 15) as u8;
                if intensity != node.intensity {
                    node.last_change = self.step
                }
                node.intensity = intensity;
                if elapsed >= 10 {
                    let cell = node.cells[0].cell;
                    let value = world.read(cell);
                    write = Some(Write {
                        cell,
                        value: set_data(
                            value,
                            ((value >> 14) & !120) | (u32::from(intensity) << 3),
                        ),
                    });
                } else {
                    again = Some(self.step + 10 - elapsed)
                }
            }
            Kind::Trapdoor => {
                let Some(Internal::Trapdoor { high, armed }) = node.internal.as_deref_mut() else {
                    unreachable!()
                };
                let elapsed = self.step - node.last_change;
                let powered = inputs.into_iter().any(|voltage| voltage >= 0.5);
                if powered != *high {
                    *high = powered;
                    node.last_change = self.step;
                }
                if !powered {
                    *armed = true;
                } else if *armed {
                    if elapsed >= 10 {
                        *armed = false;
                        let cell = node.cells[0].cell;
                        let value = world.read(cell);
                        let toggle = if value & 1023 == 86 {
                            1 << 14
                        } else {
                            crate::trapdoor::OPEN
                        };
                        write = Some(Write {
                            cell,
                            value: value ^ toggle,
                        });
                    } else {
                        again = Some(self.step + 10 - elapsed);
                    }
                }
            }
            Kind::Battery | Kind::Switch => {}
            Kind::Gate(id) => node.voltage = crate::logic_gates::output(id, &inputs),
            Kind::Delay(_) => {
                let Some(Internal::Delay(timing)) = node.internal.as_deref_mut() else {
                    unreachable!()
                };
                let delay = timing.delay(self.step, predecessors);
                again = timing.advance(self.step, inputs.first().copied().unwrap_or(0.), delay);
                node.voltage = timing.output;
            }
            Kind::Converter(_) => {
                let Some(Internal::Converter(converter)) = node.internal.as_deref_mut() else {
                    unreachable!()
                };
                converter_changed = converter.advance(&directed);
                node.voltage = converter.output(Some(0));
            }
            Kind::Stateful(_) => {
                let Some(Internal::Memory(memory)) = node.internal.as_deref_mut() else {
                    unreachable!()
                };
                persistent_write = memory.advance(&directed);
                node.voltage = memory.output(Some(0));
            }
        }
        let changed = node.voltage != old || persistent_write.is_some() || converter_changed;
        if let Some(voltage) = persistent_write {
            self.persistent.write(node.cells[0].cell, voltage);
        }
        if let Some(step) = again {
            self.schedule(id, step)
        }
        if changed {
            self.schedule_outputs(id, self.step + 1)
        }
        write.map(Effect::Write)
    }
    fn delay_predecessors(&self, mut id: u64) -> usize {
        let mut count = 0;
        while count < 2 {
            let Some(node) = self.nodes.get(&id) else {
                break;
            };
            let Some(other) = node.connections.iter().find(|c| {
                c.port == 0
                    && self
                        .nodes
                        .get(&c.other)
                        .is_some_and(|n| n.kind == Kind::Delay(145))
            }) else {
                break;
            };
            id = other.other;
            count += 1;
        }
        count
    }
    fn run_due(&mut self, world: &mut impl World) {
        if let Some(due) = self.queue.remove(&self.step) {
            self.simulated += due.len();
            for id in due {
                self.queued.remove(&(self.step, id));
                if let Some(Effect::Write(write)) = self.simulate(world, id) {
                    world.change(write.cell, write.value);
                }
            }
        }
    }
    pub fn begin_frame(&mut self, dt: f32) {
        self.frame_start = self.step;
        self.simulated = 0;
        self.remaining = (self.remaining + dt).min(0.1);
    }
    pub fn next_effect(
        &mut self,
        world: &impl ReadWorld,
        due: &mut VecDeque<u64>,
    ) -> Option<Effect> {
        loop {
            while let Some(id) = due.pop_front() {
                self.queued.remove(&(self.step, id));
                if let Some(effect) = self.simulate(world, id) {
                    return Some(effect);
                }
            }
            if self.remaining < 0.01 {
                return None;
            }
            self.topology(world);
            self.step += 1;
            self.remaining -= 0.01;
            if let Some(batch) = self.queue.remove(&self.step) {
                self.simulated += batch.len();
                *due = batch.into();
            }
        }
    }
    pub fn update(&mut self, world: &mut impl World, dt: f32) {
        self.frame_start = self.step;
        self.simulated = 0;
        self.remaining = (self.remaining + dt).min(0.1);
        while self.remaining >= 0.01 {
            self.topology(world);
            self.step += 1;
            self.remaining -= 0.01;
            self.run_due(world);
        }
    }
}
#[cfg(test)]
#[path = "electricity_tests.rs"]
mod tests;
