//! One independent draw per exposed grave cell.
use bevy::math::Vec3;
use sc_core::noise::Random;

pub const GENERATOR: u16 = 190;
const fn packed(id: u32, data: u32) -> u32 {
    id | (data << 14)
}

// (value, weight, maximum count) in draw order, including both cotton entries.
#[rustfmt::skip]
const TABLE: [(u32, u8, i32); 61] = [
    (79, 4, 4), (111, 1, 1), (43, 4, 4), (40, 2, 3), (42, 4, 3),
    (22, 4, 4), (103, 2, 4), (150, 1, 1), (21, 2, 16), (159, 2, 4),
    (207, 2, 4), (17, 2, 2), (31, 4, 4), (108, 4, 8), (109, 2, 4),
    (105, 1, 4), (106, 1, 2), (107, 1, 1), (234, 1, 4), (235, 1, 2),
    (236, 1, 1), (132, 2, 2),
    (packed(173, 6), 2, 8), (packed(173, 7), 8, 8),
    (packed(173, 5), 8, 8), (packed(173, 6), 2, 8),
    (packed(119, 0), 2, 8), (packed(119, 1), 2, 8), (packed(119, 2), 2, 8),
    (packed(119, 3), 2, 8), (packed(119, 4), 2, 8),
    (191, 4, 1), (packed(192, 8), 2, 2), (packed(192, 2), 2, 2),
    (packed(192, 3), 1, 2), (packed(192, 4), 2, 2), (200, 1, 1),
    (packed(192, 5), 2, 2), (packed(192, 6), 1, 2), (packed(192, 7), 1, 2),
    (212, 1, 1), (124, 1, 1), (125, 1, 1), (82, 1, 1), (116, 1, 1),
    (36, 1, 1), (113, 1, 1), (38, 1, 1), (115, 1, 1), (37, 1, 1),
    (114, 1, 1), (171, 1, 1), (172, 1, 1), (90, 1, 1), (160, 1, 1),
    (158, 2, 1), (133, 1, 10), (179, 1, 2), (142, 1, 2), (141, 1, 2), (237, 1, 2),
];

pub fn roll(random: &mut Random, mut emit: impl FnMut(u32, Vec3)) {
    if random.unit() >= 0.25 {
        return;
    }
    let mut ticket = random.unit() * 116.;
    for (value, weight, max) in TABLE {
        ticket -= f32::from(weight);
        if ticket < 0. {
            for (item, min, limit) in [(value, 1, max), (248, 3, 6)] {
                for _ in 0..random.range(min, limit) {
                    let radius = 0.1 + 0.3 * random.unit();
                    emit(item, crate::combat::vector3(random, radius));
                }
            }
            return;
        }
    }
}

#[test]
fn grave_table_preserves_weights_and_variant_order() {
    assert_eq!(TABLE.len(), 61);
    assert_eq!(TABLE.iter().map(|row| row.1).sum::<u8>(), 116);
    for (id, variants) in [
        (173, &[6, 7, 5, 6][..]),
        (119, &[0, 1, 2, 3, 4]),
        (192, &[8, 2, 3, 4, 5, 6, 7]),
    ] {
        assert!(
            TABLE
                .iter()
                .filter(|r| r.0 & 1023 == id)
                .map(|r| r.0 >> 14)
                .eq(variants.iter().copied())
        );
    }
}
