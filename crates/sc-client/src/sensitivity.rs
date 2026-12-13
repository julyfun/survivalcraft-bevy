//! Player move and look sensitivity curves shared by input handling and captures.

pub const DEFAULT: f32 = 0.5;
const MOUSE_LOOK_BASE: f32 = 0.002;
const TOUCH_LOOK_BASE: f32 = 0.011;
const TOUCH_MOVE_BASE_RADIUS: f32 = 36.;

pub fn sanitize(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0., 1.)
    } else {
        DEFAULT
    }
}

pub fn look_multiplier(sensitivity: f32) -> f32 {
    3.0_f32.powf(2. * sanitize(sensitivity) - 1.)
}

pub fn move_multiplier(sensitivity: f32) -> f32 {
    2.0_f32.powf(2. * sanitize(sensitivity) - 1.)
}

pub fn mouse_look_scale(look_sensitivity: f32) -> f32 {
    MOUSE_LOOK_BASE * look_multiplier(look_sensitivity)
}

pub fn touch_look_scale(look_sensitivity: f32) -> f32 {
    TOUCH_LOOK_BASE * look_multiplier(look_sensitivity)
}

pub fn touch_move_radius(move_sensitivity: f32) -> f32 {
    TOUCH_MOVE_BASE_RADIUS / move_multiplier(move_sensitivity)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_clamps_and_handles_non_finite() {
        assert_eq!(sanitize(-0.5), 0.);
        assert_eq!(sanitize(0.5), 0.5);
        assert_eq!(sanitize(2.0), 1.);
        assert_eq!(sanitize(f32::NAN), DEFAULT);
        assert_eq!(sanitize(f32::INFINITY), DEFAULT);
    }

    #[test]
    fn curves_are_positive_at_zero_unit_at_default_and_monotonic() {
        for multiplier in [look_multiplier, move_multiplier] {
            let low = multiplier(0.);
            let mid = multiplier(DEFAULT);
            let high = multiplier(1.);
            assert!(low > 0.);
            assert!((mid - 1.).abs() < 1e-6);
            assert!(low < mid && mid < high);
        }
        assert!(touch_move_radius(0.) > touch_move_radius(DEFAULT));
        assert!(touch_move_radius(DEFAULT) > touch_move_radius(1.));
        assert!((mouse_look_scale(DEFAULT) - 0.002).abs() < 1e-7);
        assert!(touch_look_scale(0.) > 0.);
    }
}
