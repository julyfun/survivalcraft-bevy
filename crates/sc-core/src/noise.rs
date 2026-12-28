const PERM: [u8; 256] = [
    151, 160, 137, 91, 90, 15, 131, 13, 201, 95, 96, 53, 194, 233, 7, 225, 140, 36, 103, 30, 69,
    142, 8, 99, 37, 240, 21, 10, 23, 190, 6, 148, 247, 120, 234, 75, 0, 26, 197, 62, 94, 252, 219,
    203, 117, 35, 11, 32, 57, 177, 33, 88, 237, 149, 56, 87, 174, 20, 125, 136, 171, 168, 68, 175,
    74, 165, 71, 134, 139, 48, 27, 166, 77, 146, 158, 231, 83, 111, 229, 122, 60, 211, 133, 230,
    220, 105, 92, 41, 55, 46, 245, 40, 244, 102, 143, 54, 65, 25, 63, 161, 1, 216, 80, 73, 209, 76,
    132, 187, 208, 89, 18, 169, 200, 196, 135, 130, 116, 188, 159, 86, 164, 100, 109, 198, 173,
    186, 3, 64, 52, 217, 226, 250, 124, 123, 5, 202, 38, 147, 118, 126, 255, 82, 85, 212, 207, 206,
    59, 227, 47, 16, 58, 17, 182, 189, 28, 42, 223, 183, 170, 213, 119, 248, 152, 2, 44, 154, 163,
    70, 221, 153, 101, 155, 167, 43, 172, 9, 129, 22, 39, 253, 19, 98, 108, 110, 79, 113, 224, 232,
    178, 185, 112, 104, 218, 246, 97, 228, 251, 34, 242, 193, 238, 210, 144, 12, 191, 179, 162,
    241, 81, 51, 145, 235, 249, 14, 239, 107, 49, 192, 214, 31, 181, 199, 106, 157, 184, 84, 204,
    176, 115, 121, 50, 45, 127, 4, 150, 254, 138, 236, 205, 93, 222, 114, 67, 29, 24, 72, 243, 141,
    128, 195, 78, 66, 215, 61, 156, 180,
];
const GRAD: [[f32; 2]; 12] = [
    [1., 1.],
    [-1., 1.],
    [1., -1.],
    [-1., -1.],
    [1., 0.],
    [-1., 0.],
    [1., 0.],
    [-1., 0.],
    [0., 1.],
    [0., -1.],
    [0., 1.],
    [0., -1.],
];

fn corner(i: i32, j: i32, x: f32, y: f32) -> f32 {
    let index = (i + PERM[(j & 255) as usize] as i32) & 255;
    let grad = GRAD[(PERM[index as usize] % 12) as usize];
    let t = (0.5 - x * x - y * y).max(0.);
    let t2 = t * t;
    t2 * t2 * (grad[0] * x + grad[1] * y)
}

pub fn noise2(x: f32, y: f32) -> f32 {
    let skew = (x + y) * 0.36602542;
    let i = (x + skew).floor() as i32;
    let j = (y + skew).floor() as i32;
    let unskew = (i + j) as f32 * 0.21132487;
    let dx = x - (i as f32 - unskew);
    let dy = y - (j as f32 - unskew);
    let (di, dj) = if dx > dy { (1, 0) } else { (0, 1) };
    0.5 + 35.
        * (corner(i, j, dx, dy)
            + corner(
                i + di,
                j + dj,
                dx - di as f32 + 0.21132487,
                dy - dj as f32 + 0.21132487,
            )
            + corner(i + 1, j + 1, dx - 1. + 0.42264974, dy - 1. + 0.42264974))
}

pub fn oct(x: f32, z: f32, freq: f32, n: u8, step: f32, persist: f32) -> f32 {
    octaves(freq, n, step, persist, |f| noise2(x * f, z * f))
}

pub fn octaves(mut freq: f32, n: u8, step: f32, persist: f32, sample: impl Fn(f32) -> f32) -> f32 {
    let (mut value, mut total, mut amp) = (0., 0., 1.);
    for _ in 0..n {
        value += amp * sample(freq);
        total += amp;
        freq *= step;
        amp *= persist;
    }
    value / total
}

pub fn noise1(x: f32) -> f32 {
    let hash = |mut n: i32| {
        n = n.wrapping_shl(13) ^ n;
        (n.wrapping_mul(n.wrapping_mul(n).wrapping_mul(15731).wrapping_add(789221))
            .wrapping_add(1376312589)
            & 0x7fffffff) as f32
            / 2.1474836e9
    };
    let low = x.floor();
    let t = x - low;
    let a = hash(low as i32);
    a + t * t * (3. - 2. * t) * (hash(x.ceil() as i32) - a)
}

pub fn hash(mut x: u32) -> u32 {
    x = (x ^ (x >> 16)).wrapping_mul(2146121005);
    x = (x ^ (x >> 15)).wrapping_mul(2221713035);
    x ^ (x >> 16)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Random {
    a: u32,
    b: u32,
}
impl Random {
    pub fn state(&self) -> u64 {
        u64::from(self.a) | (u64::from(self.b) << 32)
    }
    pub fn new(seed: u32) -> Self {
        Self {
            a: hash(seed),
            b: hash(seed.wrapping_add(1)),
        }
    }
    pub fn integer(&mut self) -> u32 {
        let a = self.a;
        self.b ^= a;
        self.a = a.rotate_left(26) ^ self.b ^ (self.b << 9);
        self.b = self.b.rotate_left(13);
        a.wrapping_mul(2654435771).rotate_left(5).wrapping_mul(5) & 0x7fffffff
    }
    pub fn unit(&mut self) -> f32 {
        self.integer() as f32 / 2.147484e9
    }
    pub fn range(&mut self, lo: i32, hi: i32) -> i32 {
        lo + ((self.integer() as i64 * i64::from(hi - lo + 1)) >> 31) as i32
    }
}

pub fn noise3(x: f32, y: f32, z: f32) -> f32 {
    use glam::{IVec3, Vec3};
    let p = Vec3::new(x, y, z);
    let cell = (p + Vec3::splat((x + y + z) * (1. / 3.)))
        .floor()
        .as_ivec3();
    let rel = p - (cell.as_vec3() - Vec3::splat((cell.x + cell.y + cell.z) as f32 * (1. / 6.)));
    let (a, b) = if rel.x >= rel.y {
        if rel.y >= rel.z {
            (IVec3::X, IVec3::Y)
        } else if rel.x >= rel.z {
            (IVec3::X, IVec3::Z)
        } else {
            (IVec3::Z, IVec3::X)
        }
    } else if rel.y < rel.z {
        (IVec3::Z, IVec3::Y)
    } else if rel.x < rel.z {
        (IVec3::Y, IVec3::Z)
    } else {
        (IVec3::Y, IVec3::X)
    };
    let mut sum = 0.;
    for (n, corner) in [IVec3::ZERO, a, a + b, IVec3::ONE].into_iter().enumerate() {
        let d = rel - corner.as_vec3() + Vec3::splat(n as f32 / 6.);
        let q = cell + corner;
        let perm = |v: i32| PERM[(v & 255) as usize] as i32;
        let idx = (perm(q.x + perm(q.y + perm(q.z))) % 12) as usize;
        let gz = [0., 0., 0., 0., 1., 1., -1., -1., 1., 1., -1., -1.][idx];
        // The original subtracts each square in sequence, then squares twice.
        // A vector dot product or t*t*t*t changes boundary voxel classifications.
        let t = (0.6 - d.x * d.x - d.y * d.y - d.z * d.z).max(0.);
        let t2 = t * t;
        sum += t2 * t2 * (GRAD[idx][0] * d.x + GRAD[idx][1] * d.y + gz * d.z);
    }
    0.5 + 16. * sum
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn simplex_matches_24_reference() {
        for (x, y, z, n2, n3) in [
            (-0.5, 0.3, 1.4, 0.6152679, 0.7909533),
            (0., 0., 0., 0.5, 0.5),
            (0.77, -3.1, 11.25, 0.3884215, 0.271172),
        ] {
            assert!((noise2(x, y) - n2).abs() < 1e-5);
            assert!((noise3(x, y, z) - n3).abs() < 1e-5);
        }
    }
}
