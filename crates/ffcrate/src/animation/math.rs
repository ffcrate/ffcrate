use core::f32::consts::{FRAC_PI_2, LN_2, LOG2_E, PI, TAU};

pub(super) fn sin(value: f32) -> f32 {
    let mut angle = value % TAU;
    if angle > PI {
        angle -= TAU;
    } else if angle < -PI {
        angle += TAU;
    }
    if angle > FRAC_PI_2 {
        angle = PI - angle;
    } else if angle < -FRAC_PI_2 {
        angle = -PI - angle;
    }
    let x2 = angle * angle;
    angle * (1.0 + x2 * (-1.0 / 6.0 + x2 * (1.0 / 120.0 + x2 * (-1.0 / 5040.0 + x2 / 362880.0))))
}

pub(super) fn cos(value: f32) -> f32 {
    sin(value + FRAC_PI_2).clamp(-1.0, 1.0)
}

pub(super) fn sqrt(value: f32) -> f32 {
    if value <= 0.0 {
        return 0.0;
    }
    let mut root = f32::from_bits((value.to_bits() >> 1) + 0x1fc0_0000);
    for _ in 0..4 {
        root = (root + value / root) * 0.5;
    }
    root
}

pub(super) fn exp(value: f32) -> f32 {
    if value < -80.0 {
        return 0.0;
    }
    let integral = (value * LOG2_E + value.signum() * 0.5) as i32;
    let x = value - integral as f32 * LN_2;
    let scale = f32::from_bits(((integral + 127).clamp(0, 254) as u32) << 23);
    scale * (1.0 + x * (1.0 + x * (0.5 + x * (1.0 / 6.0 + x * (1.0 / 24.0 + x / 120.0)))))
}
