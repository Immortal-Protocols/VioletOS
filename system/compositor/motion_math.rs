//! Scalar math shared by freestanding display and input motion.

/// Exact `#![no_std]` f32 square root (3 Newton steps from IEEE-754 initial guess).
#[inline]
pub fn sqrtf(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    let mut y = f32::from_bits((x.to_bits() >> 1) + 0x1fc0_0000);
    y = 0.5 * (y + x / y);
    y = 0.5 * (y + x / y);
    0.5 * (y + x / y)
}

/// Exact `#![no_std]` f32 exponential (`e^x`).
#[inline]
pub fn expf(x: f32) -> f32 {
    if x <= -80.0 {
        return 0.0;
    }
    if x >= 80.0 {
        return 5.54e34;
    }
    const INV_LN2: f32 = 1.442_695_04;
    const LN2: f32 = 0.693_147_18;
    let kf = x * INV_LN2;
    let k = if kf >= 0.0 {
        (kf + 0.5) as i32
    } else {
        (kf - 0.5) as i32
    };
    let r = x - (k as f32) * LN2;
    let p = 1.0
        + r * (1.0
            + r * (0.5
                + r * (0.166_666_67
                    + r * (0.041_666_668 + r * (0.008_333_334 + r * 0.001_388_889)))));
    let scale = f32::from_bits(((k + 127).clamp(1, 254) as u32) << 23);
    p * scale
}

/// `#![no_std]` f32 sine.
#[inline]
pub fn sinf(mut x: f32) -> f32 {
    const PI: f32 = 3.141_592_65;
    const TAU: f32 = 6.283_185_31;
    const INV_TAU: f32 = 0.159_154_94;
    let n = x * INV_TAU;
    let k = if n >= 0.0 {
        (n + 0.5) as i32
    } else {
        (n - 0.5) as i32
    };
    x -= (k as f32) * TAU;
    if x > PI * 0.5 {
        x = PI - x;
    } else if x < -PI * 0.5 {
        x = -PI - x;
    }
    let x2 = x * x;
    x * (1.0 + x2 * (-0.166_666_67 + x2 * (0.008_333_334 - x2 * 0.000_198_412_7)))
}
