//! Desktop perspective projection and screen-to-world unprojection. Device adapters supply pixels.
pub fn fov(aspect: f32, angle: f32) -> f32 {
    let degrees = 80. * angle;
    let mut vertical = (degrees * aspect).min(degrees);
    let horizontal = vertical * aspect;
    if horizontal < 90. {
        vertical *= 90. / horizontal;
    } else if horizontal > 175. {
        vertical *= 175. / horizontal;
    }
    vertical / 180. * std::f32::consts::PI
}
pub fn projection(width: f32, height: f32, angle: f32) -> [f32; 16] {
    let aspect = width / height;
    let n = 1. / (f64::from(fov(aspect, angle) * 0.5).tan() as f32);
    [
        n / aspect,
        0.,
        0.,
        0.,
        0.,
        n,
        0.,
        0.,
        0.,
        0.,
        2048. / (0.1 - 2048.),
        -1.,
        0.,
        0.,
        0.1 * 2048. / (0.1 - 2048.),
        0.,
    ]
}
pub fn normalize(v: [f32; 3]) -> [f32; 3] {
    let length = f64::from(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() as f32;
    if length > 0. {
        let d = 1. / length;
        v.map(|x| x * d)
    } else {
        [1., 0., 0.]
    }
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn look(eye: [f32; 3], forward: [f32; 3], up: [f32; 3]) -> [f32; 16] {
    let forward = normalize(forward);
    let up = normalize(up);
    let z = normalize(std::array::from_fn(|i| eye[i] - (eye[i] + forward[i])));
    let x = normalize(cross(up, z));
    let y = normalize(cross(z, x));
    [
        x[0],
        y[0],
        z[0],
        0.,
        x[1],
        y[1],
        z[1],
        0.,
        x[2],
        y[2],
        z[2],
        0.,
        0. - dot(x, eye),
        0. - dot(y, eye),
        0. - dot(z, eye),
        1.,
    ]
}
fn multiply(a: [f32; 16], b: [f32; 16]) -> [f32; 16] {
    std::array::from_fn(|i| {
        let row = i / 4 * 4;
        let col = i % 4;
        a[row] * b[col]
            + a[row + 1] * b[4 + col]
            + a[row + 2] * b[8 + col]
            + a[row + 3] * b[12 + col]
    })
}
pub fn ray(
    eye: [f32; 3],
    forward: [f32; 3],
    up: [f32; 3],
    viewport: [f32; 2],
    point: [f32; 2],
    angle: f32,
) -> [f32; 3] {
    let m = invert(multiply(
        look(eye, forward, up),
        projection(viewport[0], viewport[1], angle),
    ));
    let v = [
        point[0] / viewport[0] * 2. - 1.,
        0. - (point[1] / viewport[1] * 2. - 1.),
        1.,
    ];
    let d = 1. / (v[0] * m[3] + v[1] * m[7] + v[2] * m[11] + m[15]);
    normalize(std::array::from_fn(|i| {
        (v[0] * m[i] + v[1] * m[4 + i] + v[2] * m[8 + i] + m[12 + i]) * d - eye[i]
    }))
}
fn invert(m: [f32; 16]) -> [f32; 16] {
    let m2 = m[0];
    let m3 = m[1];
    let m4 = m[2];
    let m5 = m[3];
    let m6 = m[4];
    let m7 = m[5];
    let m8 = m[6];
    let m9 = m[7];
    let m10 = m[8];
    let m11 = m[9];
    let m12 = m[10];
    let m13 = m[11];
    let m14 = m[12];
    let m15 = m[13];
    let m16 = m[14];
    let m17 = m[15];
    let num = m12 * m17 - m13 * m16;
    let num2 = m11 * m17 - m13 * m15;
    let num3 = m11 * m16 - m12 * m15;
    let num4 = m10 * m17 - m13 * m14;
    let num5 = m10 * m16 - m12 * m14;
    let num6 = m10 * m15 - m11 * m14;
    let num7 = m7 * num - m8 * num2 + m9 * num3;
    let num8 = 0.0 - (m6 * num - m8 * num4 + m9 * num5);
    let num9 = m6 * num2 - m7 * num4 + m9 * num6;
    let num10 = 0.0 - (m6 * num3 - m7 * num5 + m8 * num6);
    let num11 = 1.0 / (m2 * num7 + m3 * num8 + m4 * num9 + m5 * num10);
    let mut result = [0.; 16];
    result[0] = num7 * num11;
    result[4] = num8 * num11;
    result[8] = num9 * num11;
    result[12] = num10 * num11;
    result[1] = (0.0 - (m3 * num - m4 * num2 + m5 * num3)) * num11;
    result[5] = (m2 * num - m4 * num4 + m5 * num5) * num11;
    result[9] = (0.0 - (m2 * num2 - m3 * num4 + m5 * num6)) * num11;
    result[13] = (m2 * num3 - m3 * num5 + m4 * num6) * num11;
    let num12 = m8 * m17 - m9 * m16;
    let num13 = m7 * m17 - m9 * m15;
    let num14 = m7 * m16 - m8 * m15;
    let num15 = m6 * m17 - m9 * m14;
    let num16 = m6 * m16 - m8 * m14;
    let num17 = m6 * m15 - m7 * m14;
    result[2] = (m3 * num12 - m4 * num13 + m5 * num14) * num11;
    result[6] = (0.0 - (m2 * num12 - m4 * num15 + m5 * num16)) * num11;
    result[10] = (m2 * num13 - m3 * num15 + m5 * num17) * num11;
    result[14] = (0.0 - (m2 * num14 - m3 * num16 + m4 * num17)) * num11;
    let num18 = m8 * m13 - m9 * m12;
    let num19 = m7 * m13 - m9 * m11;
    let num20 = m7 * m12 - m8 * m11;
    let num21 = m6 * m13 - m9 * m10;
    let num22 = m6 * m12 - m8 * m10;
    let num23 = m6 * m11 - m7 * m10;
    result[3] = (0.0 - (m3 * num18 - m4 * num19 + m5 * num20)) * num11;
    result[7] = (m2 * num18 - m4 * num21 + m5 * num22) * num11;
    result[11] = (0.0 - (m2 * num19 - m3 * num21 + m5 * num23)) * num11;
    result[15] = (m2 * num20 - m3 * num22 + m4 * num23) * num11;
    result
}
