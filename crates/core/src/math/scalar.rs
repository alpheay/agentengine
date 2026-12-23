//! The scalar functions of GDScript's global scope.
//!
//! The functions of this module work in `f64`, as GDScript does. [`single`] has
//! the same formulas in `f32`, which the vector types use for their components.
use super::real;
pub use super::real::{acos, asin, atan, atan2, cos, exp, fmod, log, pow, sin, sqrt, tan, tanh};

pub const PI: f64 = std::f64::consts::PI;
pub const TAU: f64 = std::f64::consts::TAU;
/// The tolerance of every `is_equal_approx` and `is_zero_approx`.
pub const CMP_EPSILON: f64 = 0.00001;
/// How far a squared length may be from 1 for a vector to count as normalized.
pub const UNIT_EPSILON: f64 = 0.001;

/// Formulas that exist in both precisions. Each operation rounds in type `$t`.
macro_rules! formulas {
    ($t:ident, $fmod:path, $exp:path, $log:path) => {
        /// The smaller of two values. `b` when either is NaN or they are equal.
        #[inline]
        pub fn minf(a: $t, b: $t) -> $t {
            if a < b { a } else { b }
        }
        /// The larger of two values. `b` when either is NaN or they are equal.
        #[inline]
        pub fn maxf(a: $t, b: $t) -> $t {
            if a > b { a } else { b }
        }
        /// Unlike `f64::clamp`, accepts `min > max` and then prefers `min`.
        #[inline]
        pub fn clampf(value: $t, min: $t, max: $t) -> $t {
            if value < min {
                min
            } else if value > max {
                max
            } else {
                value
            }
        }
        /// 1, -1, or 0 for zero and NaN.
        #[inline]
        pub fn signf(value: $t) -> $t {
            if value > 0.0 {
                1.0
            } else if value < 0.0 {
                -1.0
            } else {
                0.0
            }
        }
        #[inline]
        pub fn lerp(from: $t, to: $t, weight: $t) -> $t {
            from + (to - from) * weight
        }
        #[inline]
        pub fn inverse_lerp(from: $t, to: $t, value: $t) -> $t {
            (value - from) / (to - from)
        }
        #[inline]
        pub fn remap(value: $t, istart: $t, istop: $t, ostart: $t, ostop: $t) -> $t {
            lerp(ostart, ostop, inverse_lerp(istart, istop, value))
        }
        #[inline]
        pub fn deg_to_rad(degrees: $t) -> $t {
            degrees * (PI as $t / 180.0)
        }
        #[inline]
        pub fn rad_to_deg(radians: $t) -> $t {
            radians * (180.0 / PI as $t)
        }
        #[inline]
        pub fn linear_to_db(linear: $t) -> $t {
            $log(linear) * 8.6858896380650365530225783783321
        }
        #[inline]
        pub fn db_to_linear(db: $t) -> $t {
            $exp(db * 0.11512925464970228420089957273422)
        }
        /// The remainder with the sign of `y`.
        pub fn fposmod(x: $t, y: $t) -> $t {
            let mut value = $fmod(x, y);
            if (value < 0.0 && y > 0.0) || (value > 0.0 && y < 0.0) {
                value += y;
            }
            // Turns -0 into 0.
            value + 0.0
        }
        /// Equal, or closer than 0.00001 times `|a|` (at least 0.00001).
        pub fn is_equal_approx(a: $t, b: $t) -> bool {
            // Exact equality first, for infinities.
            if a == b {
                return true;
            }
            let mut tolerance = CMP_EPSILON as $t * a.abs();
            if tolerance < CMP_EPSILON as $t {
                tolerance = CMP_EPSILON as $t;
            }
            (a - b).abs() < tolerance
        }
        #[inline]
        pub fn is_equal_approx_within(a: $t, b: $t, tolerance: $t) -> bool {
            a == b || (a - b).abs() < tolerance
        }
        #[inline]
        pub fn is_zero_approx(value: $t) -> bool {
            value.abs() < CMP_EPSILON as $t
        }
        /// Equal, or both NaN.
        #[inline]
        pub fn is_same(a: $t, b: $t) -> bool {
            a == b || (a.is_nan() && b.is_nan())
        }
        pub fn smoothstep(from: $t, to: $t, value: $t) -> $t {
            if is_equal_approx(from, to) {
                return if from <= to {
                    if value <= from { 0.0 } else { 1.0 }
                } else if value <= to {
                    1.0
                } else {
                    0.0
                };
            }
            let s = clampf((value - from) / (to - from), 0.0, 1.0);
            s * s * (3.0 - 2.0 * s)
        }
        #[inline]
        pub fn move_toward(from: $t, to: $t, delta: $t) -> $t {
            if (to - from).abs() <= delta { to } else { from + signf(to - from) * delta }
        }
        /// The shortest signed turn from one angle to the other.
        #[inline]
        pub fn angle_difference(from: $t, to: $t) -> $t {
            let difference = $fmod(to - from, TAU as $t);
            $fmod(2.0 * difference, TAU as $t) - difference
        }
        #[inline]
        pub fn lerp_angle(from: $t, to: $t, weight: $t) -> $t {
            from + angle_difference(from, to) * weight
        }
        /// With a negative `delta` turns away, but never past the opposite angle.
        pub fn rotate_toward(from: $t, to: $t, delta: $t) -> $t {
            let difference = angle_difference(from, to);
            let distance = difference.abs();
            let sign = if difference >= 0.0 { 1.0 } else { -1.0 };
            from + clampf(delta, distance - PI as $t, distance) * sign
        }
        pub fn wrapf(value: $t, min: $t, max: $t) -> $t {
            let range = max - min;
            if is_zero_approx(range) {
                return min;
            }
            let result = value - (range * ((value - min) / range).floor());
            if is_equal_approx(result, max) { min } else { result }
        }
        #[inline]
        pub fn fract(value: $t) -> $t {
            value - value.floor()
        }
        pub fn pingpong(value: $t, length: $t) -> $t {
            if length != 0.0 { (fract((value - length) / (length * 2.0)) * length * 2.0 - length).abs() } else { 0.0 }
        }
        pub fn cubic_interpolate(from: $t, to: $t, pre: $t, post: $t, weight: $t) -> $t {
            0.5 * ((from * 2.0)
                + (-pre + to) * weight
                + (2.0 * pre - 5.0 * from + 4.0 * to - post) * (weight * weight)
                + (-pre + 3.0 * from - 3.0 * to + post) * (weight * weight * weight))
        }
        /// The Barry-Goldman method, for keys that are not evenly spaced.
        pub fn cubic_interpolate_in_time(
            from: $t,
            to: $t,
            pre: $t,
            post: $t,
            weight: $t,
            to_t: $t,
            pre_t: $t,
            post_t: $t,
        ) -> $t {
            let t = lerp(0.0, to_t, weight);
            let a1 = lerp(pre, from, if pre_t == 0.0 { 0.0 } else { (t - pre_t) / -pre_t });
            let a2 = lerp(from, to, if to_t == 0.0 { 0.5 } else { t / to_t });
            let a3 = lerp(to, post, if post_t - to_t == 0.0 { 1.0 } else { (t - to_t) / (post_t - to_t) });
            let b1 = lerp(a1, a2, if to_t - pre_t == 0.0 { 0.0 } else { (t - pre_t) / (to_t - pre_t) });
            let b2 = lerp(a2, a3, if post_t == 0.0 { 1.0 } else { t / post_t });
            lerp(b1, b2, if to_t == 0.0 { 0.5 } else { t / to_t })
        }
        /// The turns that make the four angles of a cubic interpolation continuous.
        fn unwind(from: $t, to: $t, pre: $t, post: $t) -> [$t; 4] {
            let near = |base: $t, angle: $t| {
                let difference = $fmod(angle - base, TAU as $t);
                base + $fmod(2.0 * difference, TAU as $t) - difference
            };
            let from = $fmod(from, TAU as $t);
            let to = near(from, to);
            [from, to, near(from, pre), near(to, post)]
        }
        pub fn cubic_interpolate_angle(from: $t, to: $t, pre: $t, post: $t, weight: $t) -> $t {
            let [from, to, pre, post] = unwind(from, to, pre, post);
            cubic_interpolate(from, to, pre, post, weight)
        }
        pub fn cubic_interpolate_angle_in_time(
            from: $t,
            to: $t,
            pre: $t,
            post: $t,
            weight: $t,
            to_t: $t,
            pre_t: $t,
            post_t: $t,
        ) -> $t {
            let [from, to, pre, post] = unwind(from, to, pre, post);
            cubic_interpolate_in_time(from, to, pre, post, weight, to_t, pre_t, post_t)
        }
        pub fn bezier_interpolate(start: $t, control_1: $t, control_2: $t, end: $t, t: $t) -> $t {
            let omt = 1.0 - t;
            let omt2 = omt * omt;
            let omt3 = omt2 * omt;
            let t2 = t * t;
            let t3 = t2 * t;
            start * omt3 + control_1 * omt2 * t * 3.0 + control_2 * omt * t2 * 3.0 + end * t3
        }
        pub fn bezier_derivative(start: $t, control_1: $t, control_2: $t, end: $t, t: $t) -> $t {
            let omt = 1.0 - t;
            let omt2 = omt * omt;
            let t2 = t * t;
            (control_1 - start) * 3.0 * omt2 + (control_2 - control_1) * 6.0 * omt * t + (end - control_2) * 3.0 * t2
        }
    };
}

formulas!(f64, real::fmod, real::exp, real::log);

/// The same formulas computed in `f32`.
pub mod single {
    use super::{CMP_EPSILON, PI, TAU, real};
    formulas!(f32, real::fmodf, real::expf, real::logf);

    /// Computed in `f64` and rounded once, like the reference.
    #[inline]
    pub fn snapped(value: f32, step: f32) -> f32 {
        super::snapped(value as f64, step as f64) as f32
    }
}

pub use self::{lerp as lerpf, snapped as snappedf};

/// The nearest multiple of `step`; a tie goes up. A `step` of 0 changes nothing.
#[inline]
pub fn snapped(value: f64, step: f64) -> f64 {
    if step != 0.0 { (value / step + 0.5).floor() * step } else { value }
}
#[inline]
pub fn snappedi(value: f64, step: i64) -> i64 {
    snapped(value, step as f64) as i64
}
#[inline]
pub fn floorf(value: f64) -> f64 {
    value.floor()
}
#[inline]
pub fn ceilf(value: f64) -> f64 {
    value.ceil()
}
/// Halves go away from zero.
#[inline]
pub fn roundf(value: f64) -> f64 {
    value.round()
}
#[inline]
pub fn floori(value: f64) -> i64 {
    value.floor() as i64
}
#[inline]
pub fn ceili(value: f64) -> i64 {
    value.ceil() as i64
}
/// Halves go away from zero.
#[inline]
pub fn roundi(value: f64) -> i64 {
    value.round() as i64
}
#[inline]
pub fn absf(value: f64) -> f64 {
    value.abs()
}
#[inline]
pub fn absi(value: i64) -> i64 {
    value.wrapping_abs()
}
#[inline]
pub fn signi(value: i64) -> i64 {
    value.signum()
}
#[inline]
pub fn mini(a: i64, b: i64) -> i64 {
    a.min(b)
}
#[inline]
pub fn maxi(a: i64, b: i64) -> i64 {
    a.max(b)
}
/// Unlike `i64::clamp`, accepts `min > max` and then prefers `min`.
#[inline]
pub fn clampi(value: i64, min: i64, max: i64) -> i64 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}
/// The remainder with the sign of `y`, and 0 for a `y` of 0.
#[inline]
pub fn posmod(x: i64, y: i64) -> i64 {
    if y == 0 {
        return 0;
    }
    let value = x.wrapping_rem(y);
    if (value < 0 && y > 0) || (value > 0 && y < 0) { value + y } else { value }
}
#[inline]
pub fn wrapi(value: i64, min: i64, max: i64) -> i64 {
    let range = max.wrapping_sub(min);
    if range == 0 {
        return min;
    }
    min.wrapping_add(value.wrapping_sub(min).wrapping_rem(range).wrapping_add(range).wrapping_rem(range))
}
/// The smallest power of two that is not below `value`; 0 for 0 and for negatives.
#[inline]
pub fn nearest_po2(value: i64) -> i64 {
    (value as u64).checked_next_power_of_two().filter(|_| value != 0).unwrap_or(0) as i64
}
/// An easing curve. Both arguments are rounded to `f32` first, like the reference.
pub fn ease(x: f64, curve: f64) -> f64 {
    let (x, curve) = (x as f32 as f64, curve as f32 as f64);
    #[allow(clippy::manual_clamp)]
    let x = if x < 0.0 {
        0.0
    } else if x > 1.0 {
        1.0
    } else {
        x
    };
    if curve > 0.0 {
        if curve < 1.0 { 1.0 - pow(1.0 - x, 1.0 / curve) } else { pow(x, curve) }
    } else if curve < 0.0 {
        if x < 0.5 { pow(x * 2.0, -curve) * 0.5 } else { (1.0 - pow(1.0 - (x - 0.5) * 2.0, -curve)) * 0.5 + 0.5 }
    } else {
        0.0
    }
}
/// How many decimals a step such as 0.25 needs. Rounds `step` to `f32` first.
pub fn step_decimals(step: f64) -> i64 {
    // Slightly less than each power of ten, to absorb rounding errors.
    const LIMITS: [f64; 10] = [
        0.9999,
        0.09999,
        0.009999,
        0.0009999,
        0.00009999,
        0.000009999,
        0.0000009999,
        0.00000009999,
        0.000000009999,
        0.0000000009999,
    ];
    let step = (step as f32 as f64).abs();
    let decimals = step - step as i32 as f64;
    LIMITS.iter().position(|limit| decimals >= *limit).unwrap_or(0) as i64
}
