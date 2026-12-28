//! No-intro player respawn search and tie ordering. The caller
//! supplies block properties and the other players' remembered spawn positions.
pub fn find(
    desired: [f32; 3],
    others: &[[f32; 3]],
    mut block: impl FnMut([i32; 3]) -> (bool, bool),
) -> [f32; 3] {
    let origin = desired.map(|v| v.floor() as i32);
    let mut best_score = -f32::MAX;
    let mut best = [0; 3];
    for x in -8..=8 {
        for y in -8..=8 {
            for z in -8..=8 {
                let p = [origin[0] + x, origin[1] + y, origin[2] + z];
                let delta = std::array::from_fn::<_, 3, _>(|i| p[i] as f32 - desired[i]);
                let squared = delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2];
                let mut score = -0.01 * (f64::from(squared).sqrt() as f32);
                if p[1] < 1 || p[1] >= sc_core::WORLD_HEIGHT - 1 {
                    score -= 100.;
                }
                let ground = block([p[0], p[1] - 1, p[2]]);
                let feet = block(p);
                let head = block([p[0], p[1] + 1, p[2]]);
                if ground.0 {
                    score -= 10.;
                }
                if !ground.1 {
                    score -= 10.;
                }
                if feet.1 {
                    score -= 10.;
                }
                if head.1 {
                    score -= 10.;
                }
                for other in others {
                    let d = std::array::from_fn::<_, 3, _>(|i| other[i] - p[i] as f32);
                    if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < 4. {
                        score -= 1.;
                    }
                }
                if score > best_score {
                    best_score = score;
                    best = p;
                }
            }
        }
    }
    [
        best[0] as f32 + 0.5,
        best[1] as f32 + 0.01,
        best[2] as f32 + 0.5,
    ]
}
