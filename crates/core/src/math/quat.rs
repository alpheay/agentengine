use super::scalar::{CMP_EPSILON, single};
use super::vector::{float_storage, lengths, negate};
use super::{Basis, EulerOrder, Vec3, real};
use std::ops::{Add, AddAssign, Div, DivAssign, Index, IndexMut, Mul, MulAssign, Neg, Sub, SubAssign};

float_storage!(
    /// A rotation, when it has unit length.
    Quat, quat, 4, x 0, y 1, z 2, w 3
);
negate!(Quat, x, y, z, w);
lengths!(Quat, x, y, z, w);

impl Default for Quat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Quat {
    pub const IDENTITY: Self = Self::new(0.0, 0.0, 0.0, 1.0);

    /// Identity if `axis` is not a unit vector.
    pub fn from_axis_angle(axis: Vec3, angle: f64) -> Self {
        if !axis.is_normalized() {
            return Self::IDENTITY;
        }
        let half = angle as f32 * 0.5;
        let (sine, cosine) = real::sincosf(half);
        let s = sine / axis.length_single();
        Self::new(axis.x * s, axis.y * s, axis.z * s, cosine)
    }
    /// The shortest turn from one direction to the other. Identity if either is zero.
    pub fn from_vectors(from: Vec3, to: Vec3) -> Self {
        const ALMOST_ONE: f32 = 0.99999975;
        if from.is_zero_approx() || to.is_zero_approx() {
            return Self::IDENTITY;
        }
        let (from, to) = (from.normalized(), to.normalized());
        let d = from.dot_single(to);
        if d.abs() > ALMOST_ONE {
            if d >= 0.0 {
                return Self::IDENTITY;
            }
            let axis = from.get_any_perpendicular();
            return Self::new(axis.x, axis.y, axis.z, 0.0).normalized();
        }
        let c = from.cross(to);
        let s = ((1.0 + d) * 2.0).sqrt();
        let rs = 1.0 / s;
        Self::new(c.x * rs, c.y * rs, c.z * rs, s * 0.5).normalized()
    }
    /// Angles about x, y and z, applied in the order z, x, y.
    pub fn from_euler(euler: Vec3) -> Self {
        let (a1, a2, a3) = (euler.y * 0.5, euler.x * 0.5, euler.z * 0.5);
        let (sin_a1, cos_a1) = real::sincosf(a1);
        let (sin_a2, cos_a2) = real::sincosf(a2);
        let (sin_a3, cos_a3) = real::sincosf(a3);
        Self::new(
            sin_a1 * cos_a2 * sin_a3 + cos_a1 * sin_a2 * cos_a3,
            sin_a1 * cos_a2 * cos_a3 - cos_a1 * sin_a2 * sin_a3,
            -sin_a1 * sin_a2 * cos_a3 + cos_a1 * cos_a2 * sin_a3,
            sin_a1 * sin_a2 * sin_a3 + cos_a1 * cos_a2 * cos_a3,
        )
    }
    /// Zero if this is not a unit quaternion.
    pub fn get_euler(self) -> Vec3 {
        self.get_euler_order(EulerOrder::Yxz)
    }
    pub fn get_euler_order(self, order: EulerOrder) -> Vec3 {
        if self.is_normalized() { Basis::from(self).get_euler_order(order) } else { Vec3::ZERO }
    }
    pub fn normalized(self) -> Self {
        self / self.length()
    }
    /// Identity if this is not a unit quaternion.
    pub fn inverse(self) -> Self {
        if self.is_normalized() { Self::new(-self.x, -self.y, -self.z, self.w) } else { Self::IDENTITY }
    }
    pub fn angle_to(self, to: Self) -> f64 {
        let d = self.dot_single(to);
        real::acosf(d * d * 2.0 - 1.0) as f64
    }
    pub fn get_axis(self) -> Vec3 {
        let v = Vec3::new(self.x, self.y, self.z);
        if self.w.abs() as f64 > 1.0 - CMP_EPSILON {
            return v;
        }
        v.scale(1.0 / (1.0 - self.w * self.w).sqrt())
    }
    fn angle_single(self) -> f32 {
        2.0 * real::acosf(self.w)
    }
    pub fn get_angle(self) -> f64 {
        self.angle_single() as f64
    }
    pub fn log(self) -> Self {
        let v = self.get_axis().scale(self.angle_single());
        Self::new(v.x, v.y, v.z, 0.0)
    }
    pub fn exp(self) -> Self {
        let v = Vec3::new(self.x, self.y, self.z);
        let theta = v.length();
        let v = v.normalized();
        if theta < CMP_EPSILON || !v.is_normalized() {
            return Self::IDENTITY;
        }
        Self::from_axis_angle(v, theta)
    }
    /// The shortest way between two rotations. Identity if either is not a unit quaternion.
    pub fn slerp(self, to: Self, weight: f64) -> Self {
        if !self.is_normalized() || !to.is_normalized() {
            return Self::IDENTITY;
        }
        let weight = weight as f32;
        let mut cosom = self.dot_single(to);
        let mut to = to;
        if cosom < 0.0 {
            cosom = -cosom;
            to = -to;
        }
        let (scale0, scale1) = if (1.0 - cosom) > CMP_EPSILON as f32 {
            let omega = real::acosf(cosom);
            let sinom = real::sinf(omega);
            // The reference computes only this first sine in 64-bit.
            let start = real::sin((1.0 - weight as f64) * omega as f64) / sinom as f64;
            (start as f32, real::sinf(weight * omega) / sinom)
        } else {
            // Very close: a straight line is good enough and does not divide by zero.
            (1.0 - weight, weight)
        };
        self.blend(scale0, to, scale1)
    }
    /// Like `slerp`, but may take the long way round.
    pub fn slerpni(self, to: Self, weight: f64) -> Self {
        if !self.is_normalized() || !to.is_normalized() {
            return Self::IDENTITY;
        }
        let dot = self.dot_single(to);
        if dot.abs() > 0.9999 {
            return self;
        }
        let weight = weight as f32;
        let theta = real::acosf(dot);
        let inverse_sine = 1.0 / real::sinf(theta);
        let new = real::sinf(weight * theta) * inverse_sine;
        let old = real::sinf((1.0 - weight) * theta) * inverse_sine;
        self.blend(old, to, new)
    }
    fn blend(self, a: f32, to: Self, b: f32) -> Self {
        Self::new(a * self.x + b * to.x, a * self.y + b * to.y, a * self.z + b * to.z, a * self.w + b * to.w)
    }
    pub fn spherical_cubic_interpolate(self, b: Self, pre_a: Self, post_b: Self, weight: f64) -> Self {
        let w = weight as f32;
        self.squad(b, pre_a, post_b, weight, |from, to, pre, post| single::cubic_interpolate(from, to, pre, post, w))
    }
    pub fn spherical_cubic_interpolate_in_time(
        self,
        b: Self,
        pre_a: Self,
        post_b: Self,
        weight: f64,
        b_t: f64,
        pre_a_t: f64,
        post_b_t: f64,
    ) -> Self {
        let (w, b_t, pre_a_t, post_b_t) = (weight as f32, b_t as f32, pre_a_t as f32, post_b_t as f32);
        self.squad(b, pre_a, post_b, weight, |from, to, pre, post| {
            single::cubic_interpolate_in_time(from, to, pre, post, w, b_t, pre_a_t, post_b_t)
        })
    }
    /// Interpolates logarithms with `curve(from, to, pre, post)`, seen from both
    /// ends, and blends the two results to cancel the error of the logarithm.
    fn squad(self, b: Self, pre_a: Self, post_b: Self, weight: f64, curve: impl Fn(f32, f32, f32, f32) -> f32) -> Self {
        if !self.is_normalized() || !b.is_normalized() {
            return Self::IDENTITY;
        }
        let align = |q: Self| Basis::from(q).get_rotation_quaternion();
        let flip = |q: Self, flip: bool| if flip { -q } else { q };
        let from = align(self);
        let pre = align(pre_a);
        let pre = flip(pre, from.dot_single(pre).is_sign_negative());
        let to = align(b);
        let flip_to = from.dot_single(to).is_sign_negative();
        let to = flip(to, flip_to);
        let post = align(post_b);
        let turn = to.dot_single(post);
        let post = flip(post, if flip_to { turn <= 0.0 } else { turn.is_sign_negative() });

        let zero = Self::ZERO;
        let mix = |a: Self, b: Self, pre: Self, post: Self| {
            Self::new(
                curve(a.x, b.x, pre.x, post.x),
                curve(a.y, b.y, pre.y, post.y),
                curve(a.z, b.z, pre.z, post.z),
                0.0,
            )
        };
        let ln = |base: Self, q: Self| (base.inverse() * q).log();
        let q1 = from * mix(zero, ln(from, to), ln(from, pre), ln(from, post)).exp();
        let q2 = to * mix(ln(to, from), zero, ln(to, pre), ln(to, post)).exp();
        q1.slerp(q2, weight)
    }
}

/// `a * b` turns by `b` first.
impl Mul for Quat {
    type Output = Self;
    #[inline]
    fn mul(self, q: Self) -> Self {
        Self::new(
            self.w * q.x + self.x * q.w + self.y * q.z - self.z * q.y,
            self.w * q.y + self.y * q.w + self.z * q.x - self.x * q.z,
            self.w * q.z + self.z * q.w + self.x * q.y - self.y * q.x,
            self.w * q.w - self.x * q.x - self.y * q.y - self.z * q.z,
        )
    }
}
/// Multiplies by the reciprocal, which rounds differently from a division.
impl Div<f64> for Quat {
    type Output = Self;
    #[inline]
    fn div(self, s: f64) -> Self {
        self.scale(1.0 / s as f32)
    }
}
/// The vector unchanged if this is not a unit quaternion.
impl Mul<Vec3> for Quat {
    type Output = Vec3;
    fn mul(self, v: Vec3) -> Vec3 {
        if !self.is_normalized() {
            return v;
        }
        let u = Vec3::new(self.x, self.y, self.z);
        let uv = u.cross(v);
        v + (uv.scale(self.w) + u.cross(uv)).scale(2.0)
    }
}
/// The inverse rotation.
impl Mul<Quat> for Vec3 {
    type Output = Vec3;
    fn mul(self, q: Quat) -> Vec3 {
        q.inverse() * self
    }
}
/// Identity if the basis is not a pure rotation.
impl From<Basis> for Quat {
    fn from(basis: Basis) -> Self {
        basis.get_quaternion()
    }
}
