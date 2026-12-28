//! Templates in block coordinates. Each write is a normal Survivalcraft cell value.
use super::{IVec2, Piece, height};

const SANDSTONE: u32 = 4;
const COBBLE: u32 = 5;
const OAK: u32 = 9;
const SPRUCE: u32 = 11;
const LAMP: u32 = 17;
const WATER: u32 = 18 | (16 << 14);
const PLANKS: u32 = 21;
const MASONRY: u32 = 26;
const WORKBENCH: u32 = 27;
const WINDOW: u32 = 44;
const CHEST: u32 = 45;
const WOOD_STAIRS: u32 = 49;
const STONE_SLAB: u32 = 54;
const WOOD_SLAB: u32 = 55;
const FURNACE: u32 = 64;
const BRICK: u32 = 73;
const BRICK_STAIRS: u32 = 76;
const FENCE: u32 = 94;
const SLATE_STAIRS: u32 = 96;
const RYE: u32 = 174;
const CARPET: u32 = 208;

fn facing(d: IVec2) -> u32 {
    match d {
        IVec2::Y => 0,
        IVec2::X => 1,
        IVec2::NEG_Y => 2,
        _ => 3,
    }
}

fn beam_log(id: u32, axis: IVec2) -> u32 {
    id | (if axis.x == 0 { 1 } else { 2 } << 14)
}

fn stair(id: u32, uphill: IVec2) -> u32 {
    id | (facing(-uphill) << 14)
}

impl Piece {
    // One column at a time. The first cell replaces the surface; the rest is
    // written above it. This keeps clearing and foundations independent of the design.
    pub(super) fn build(
        self,
        mut sample: impl FnMut(IVec2) -> u32,
        mut write: impl FnMut(IVec2, i32, i32, [u32; 14]),
    ) {
        let floor = height(sample(self.at(0, 0)));
        let half = self.width / 2;
        for z in 0..self.length {
            for x in -half..=half {
                let pos = self.at(x, z);
                let mut cells = [0; 14];
                let ground = height(sample(pos));
                let y = match self.kind {
                    "road" => {
                        cells[0] = if x == 0 || (pos.x + pos.y) % 4 != 0 {
                            SANDSTONE
                        } else {
                            6
                        };
                        ground
                    }
                    "plaza" => {
                        square(&mut cells, x, z - self.length / 2);
                        floor
                    }
                    "farm" => {
                        if x.abs() == half || z == 0 || z == self.length - 1 {
                            cells[0] = OAK;
                            if x.abs() == half && (z == 0 || z == self.length - 1) {
                                cells[1] = FENCE;
                            }
                        } else if x == 0 {
                            cells[0] = WATER;
                        } else {
                            cells[0] = 168 | (2 << 14);
                            cells[1] = RYE | ((5 + (x + z).rem_euclid(3) as u32) << 14);
                        }
                        floor
                    }
                    _ => {
                        house(&mut cells, self, x, z);
                        floor
                    }
                };
                write(pos, ground, y, cells);
            }
        }
    }
}

fn square(c: &mut [u32], x: i32, z: i32) {
    let (a, b) = (x.abs(), z.abs());
    let r = a.max(b);
    c[0] = if r == 5 || a == b { MASONRY } else { SANDSTONE };
    if a == 4 && b == 4 {
        c[1..=5].copy_from_slice(&[MASONRY, FENCE, FENCE, LAMP, WOOD_SLAB]);
    } else if r <= 2 {
        if r <= 1 {
            c[0] = WATER;
            if a == 1 && b == 1 {
                c[0..=4].copy_from_slice(&[MASONRY, MASONRY, FENCE, FENCE, OAK]);
            } else if r == 0 {
                c[4] = LAMP;
            }
        } else if a + b < 4 {
            c[1] = STONE_SLAB;
        }
        let roof = 4 + (2 - a) as usize;
        if a < 2 {
            c[roof - 1] = beam_log(OAK, IVec2::Y);
        }
        c[roof] = if x == 0 {
            beam_log(OAK, IVec2::Y)
        } else {
            stair(BRICK_STAIRS, -x.signum() * IVec2::X)
        };
    }
}

impl Piece {
    pub(super) fn walls(self) -> (i32, i32, i32) {
        let half = self.width / 2;
        let end = self.length - 1;
        match self.kind {
            "hut" => (0, end, half),
            "smith" => (3, end - 1, half - 1),
            _ => (1, end - 1, half - 1),
        }
    }
}

fn house(c: &mut [u32], p: Piece, x: i32, z: i32) {
    let h = p.width / 2;
    let a = x.abs();
    let end = p.length - 1;
    let hall = p.kind == "hall";
    let forge = p.kind == "smith";
    let store = p.kind == "store";
    let hut = p.kind == "hut";
    let wide = hall || store || forge;
    let (front, back, wall) = p.walls();
    let eave = if hall { 5 } else { 4 };
    let dir = IVec2::from(p.dir);
    let side = dir.perp();
    let variant = (p.door[0] * 31 + p.door[1]).rem_euclid(3);
    let (frame, infill, roof) = match p.kind {
        "hall" => (SPRUCE, 68, BRICK_STAIRS),
        "smith" => (OAK, MASONRY, SLATE_STAIRS),
        "store" => (SPRUCE, PLANKS, WOOD_STAIRS),
        "hut" => (OAK, PLANKS, WOOD_STAIRS),
        _ if variant == 0 => (SPRUCE, 68, SLATE_STAIRS),
        _ => (OAK, if variant == 1 { SANDSTONE } else { 68 }, BRICK_STAIRS),
    };
    // Continuous gable with a projecting verge, exposed ridge and end trusses.
    let peak = eave + (h - a) as usize;
    let verge = z == 0 || z == end;
    c[peak] = if x == 0 {
        beam_log(frame, dir)
    } else {
        stair(
            if verge && !hut { WOOD_STAIRS } else { roof },
            -x.signum() * side,
        )
    };
    if a < h {
        c[peak - 1] = PLANKS;
    }
    c[0] = if forge { COBBLE } else { PLANKS };
    if !hut && (a == h || z == end || z == 0) {
        c[0] = if x == 0 && z == 0 { MASONRY } else { COBBLE };
        if z == 0 && a == wall {
            c[1..eave].fill(if hall { frame } else { FENCE });
            c[eave] = frame;
        } else if a == h && (z - end / 2).abs() <= 1 {
            c[1] = 12;
        } else if z == 0 && a > 0 && a < wall && !wide {
            c[0] = 8;
            c[1] = if x > 0 { 20 } else { 24 };
        }
        return;
    }
    let gable = z == front || z == back;
    let beam = (a == wall && (gable || z == end / 2)) || (gable && a == if wide { 2 } else { 1 });
    if gable || a == wall {
        let door = z == front && (x == 0 || wide && a == 1);
        c[1..peak].fill(infill);
        c[1] = MASONRY;
        if beam {
            c[1..peak].fill(frame);
        } else if door {
            c[1..=if wide { 3 } else { 2 }].fill(0);
        } else if !store || z == end / 2 {
            c[2..eave - 1].fill(WINDOW);
        }
        if peak > eave {
            c[eave] = beam_log(frame, if gable { side } else { dir });
        }
        if peak > eave + 1 && x == 0 {
            c[eave + 1] = LAMP;
        }
        if door {
            c[if wide { 4 } else { 3 }] = beam_log(frame, side);
        } else {
            c[eave - 1] = beam_log(frame, if gable { side } else { dir });
        }
    } else if z < front {
        if forge && a == wall - 1 && z == 1 {
            c[1] = if x > 0 { WORKBENCH } else { 46 };
        }
    } else {
        let outward = facing(-dir) << 14;
        if z == back - 1 && a == wall - 1 {
            c[1] = if x < 0 {
                CHEST | outward
            } else if forge {
                FURNACE | outward
            } else {
                WORKBENCH
            };
        } else if store && a == wall - 1 {
            c[1] = CHEST | (facing(-x.signum() * side) << 14);
            if z % 2 == 0 {
                c[2] = c[1];
            }
        } else if hall && a == 2 && (3..=5).contains(&z) {
            c[1] = stair(WOOD_STAIRS, side * x.signum());
        } else if x == 0 && !forge && !store {
            c[1] = CARPET | (if hall { 14 } else { 9 } << 14);
        } else if a == wall - 1 && !forge && !hall && z < back - 1 {
            c[1] = WOOD_SLAB;
        }
        if x == 0 && z == end / 2 {
            c[eave..peak].fill(FENCE);
            c[eave - 1] = LAMP;
        }
    }
    // A small lantern tower marks the hall above the neighbouring roofs.
    if hall && (2..=4).contains(&z) && a <= 1 {
        c[9..=11].fill(if a == 1 && z != 3 { SPRUCE } else { WINDOW });
        if a == 0 && z == 3 {
            c[10] = LAMP;
        }
        c[12] = if a == 0 {
            BRICK
        } else {
            stair(BRICK_STAIRS, -x.signum() * side)
        };
        if a == 0 {
            c[13] = STONE_SLAB;
        }
    }
    if forge && x == wall - 1 && z == back - 1 {
        c[2..=peak + 2].fill(BRICK);
        c[peak + 3] = STONE_SLAB;
    }
}
