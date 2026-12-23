use super::scalar::single;
use super::{Rect2, Vec2, real};
use std::f32::consts::PI;
use std::ops::{Div, Mul, MulAssign};

/// Columns x, y and origin.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
#[repr(C)]
pub struct Transform2D {
    pub x: Vec2,
    pub y: Vec2,
    pub origin: Vec2,
}

impl Default for Transform2D {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform2D {
    pub const IDENTITY: Self = Self::new(Vec2::RIGHT, Vec2::DOWN, Vec2::ZERO);
    pub const FLIP_X: Self = Self::new(Vec2::LEFT, Vec2::DOWN, Vec2::ZERO);
    pub const FLIP_Y: Self = Self::new(Vec2::RIGHT, Vec2::UP, Vec2::ZERO);

    #[inline]
    pub const fn new(x: Vec2, y: Vec2, origin: Vec2) -> Self {
        Self { x, y, origin }
    }
    /// GDScript's `Transform2D(rotation, position)`.
    pub fn from_rotation(rotation: f64, position: Vec2) -> Self {
        Self::from_rotation_single(rotation as f32, position)
    }
    fn from_rotation_single(rotation: f32, position: Vec2) -> Self {
        let (s, c) = real::sincosf(rotation);
        Self::new(Vec2::new(c, s), Vec2::new(-s, c), position)
    }
    /// GDScript's `Transform2D(rotation, scale, skew, position)`.
    pub fn from_rotation_scale_skew(rotation: f64, scale: Vec2, skew: f64, position: Vec2) -> Self {
        let rotation = rotation as f32;
        let leaning = rotation + skew as f32;
        let (sin_x, cos_x) = real::sincosf(rotation);
        let (sin_y, cos_y) = real::sincosf(leaning);
        Self::new(Vec2::new(cos_x * scale.x, sin_x * scale.x), Vec2::new(-sin_y * scale.y, cos_y * scale.y), position)
    }
    fn determinant_single(self) -> f32 {
        self.x.x * self.y.y - self.x.y * self.y.x
    }
    pub fn determinant(self) -> f64 {
        self.determinant_single() as f64
    }
    /// The inverse of a pure rotation and translation.
    pub fn inverse(self) -> Self {
        let inverse = Self { x: Vec2::new(self.x.x, self.y.x), y: Vec2::new(self.x.y, self.y.y), ..self };
        Self { origin: inverse.basis_xform(-self.origin), ..inverse }
    }
    /// The inverse of any transform. Unchanged if the determinant is 0.
    pub fn affine_inverse(self) -> Self {
        let det = self.determinant_single();
        if det == 0.0 {
            return self;
        }
        let d = 1.0 / det;
        let inverse = Self {
            x: Vec2::new(self.y.y * d, self.x.y * -d),
            y: Vec2::new(self.y.x * -d, self.x.x * d),
            origin: Vec2::ZERO,
        };
        Self { origin: inverse.basis_xform(-self.origin), ..inverse }
    }
    fn rotation_single(self) -> f32 {
        self.x.angle_single()
    }
    pub fn get_rotation(self) -> f64 {
        self.rotation_single() as f64
    }
    /// The lengths of the columns; y is negative for a mirrored transform.
    pub fn get_scale(self) -> Vec2 {
        let sign = single::signf(self.determinant_single());
        Vec2::new(self.x.length_single(), sign * self.y.length_single())
    }
    fn skew_single(self) -> f32 {
        let y = self.y.normalized().scale(single::signf(self.determinant_single()));
        real::acosf(self.x.normalized().dot_single(y)) - PI * 0.5
    }
    pub fn get_skew(self) -> f64 {
        self.skew_single() as f64
    }
    /// Straightened with the Gram-Schmidt process: x keeps its direction.
    pub fn orthonormalized(self) -> Self {
        let x = self.x.normalized();
        let y = (self.y - x.scale(x.dot_single(self.y))).normalized();
        Self { x, y, ..self }
    }
    /// A turn after this transform.
    pub fn rotated(self, angle: f64) -> Self {
        Self::from_rotation(angle, Vec2::ZERO) * self
    }
    /// A turn before this transform.
    pub fn rotated_local(self, angle: f64) -> Self {
        self * Self::from_rotation(angle, Vec2::ZERO)
    }
    /// Scaled about the outer origin.
    pub fn scaled(self, scale: Vec2) -> Self {
        Self::new(self.x * scale, self.y * scale, self.origin * scale)
    }
    /// Scaled about its own origin.
    pub fn scaled_local(self, scale: Vec2) -> Self {
        Self::new(self.x.scale(scale.x), self.y.scale(scale.y), self.origin)
    }
    pub fn translated(self, offset: Vec2) -> Self {
        Self { origin: self.origin + offset, ..self }
    }
    /// Moved along its own axes.
    pub fn translated_local(self, offset: Vec2) -> Self {
        Self { origin: self.origin + self.basis_xform(offset), ..self }
    }
    /// `v` without the translation.
    #[inline]
    pub fn basis_xform(self, v: Vec2) -> Vec2 {
        Vec2::new(self.x.x * v.x + self.y.x * v.y, self.x.y * v.x + self.y.y * v.y)
    }
    /// The transposed product, which is the inverse for a rotation.
    #[inline]
    pub fn basis_xform_inv(self, v: Vec2) -> Vec2 {
        Vec2::new(self.x.dot_single(v), self.y.dot_single(v))
    }
    pub fn interpolate_with(self, to: Self, weight: f64) -> Self {
        let w = weight as f32;
        Self::from_rotation_scale_skew(
            single::lerp_angle(self.rotation_single(), to.rotation_single(), w) as f64,
            self.get_scale().lerp(to.get_scale(), weight),
            single::lerp_angle(self.skew_single(), to.skew_single(), w) as f64,
            self.origin.lerp(to.origin, weight),
        )
    }
    /// Turned so that x points at `target`, without scale.
    pub fn looking_at(self, target: Vec2) -> Self {
        let flat = Self::from_rotation_single(self.rotation_single(), self.origin);
        let way = self.affine_inverse() * target * self.get_scale();
        let scale = flat.get_scale();
        let turned = Self::from_rotation_single(flat.rotation_single() + way.angle_single(), flat.origin);
        Self::new(turned.x.normalized().scale(scale.x), turned.y.normalized().scale(scale.y), flat.origin)
    }
    /// Orthogonal and scaled evenly, so angles are preserved.
    pub fn is_conformal(self) -> bool {
        let same = single::is_equal_approx;
        (same(self.x.x, self.y.y) && same(self.x.y, -self.y.x))
            || (same(self.x.x, -self.y.y) && same(self.x.y, self.y.x))
    }
    pub fn is_equal_approx(self, o: Self) -> bool {
        self.x.is_equal_approx(o.x) && self.y.is_equal_approx(o.y) && self.origin.is_equal_approx(o.origin)
    }
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.origin.is_finite()
    }
}

/// `a * b` applies `b` first.
impl Mul for Transform2D {
    type Output = Self;
    #[inline]
    fn mul(self, o: Self) -> Self {
        Self::new(self.basis_xform(o.x), self.basis_xform(o.y), self * o.origin)
    }
}
impl MulAssign for Transform2D {
    #[inline]
    fn mul_assign(&mut self, o: Self) {
        *self = *self * o
    }
}
impl Mul<Vec2> for Transform2D {
    type Output = Vec2;
    #[inline]
    #[allow(clippy::suspicious_arithmetic_impl)]
    fn mul(self, v: Vec2) -> Vec2 {
        self.basis_xform(v) + self.origin
    }
}
/// The inverse of a pure rotation and translation.
impl Mul<Transform2D> for Vec2 {
    type Output = Vec2;
    #[inline]
    #[allow(clippy::suspicious_arithmetic_impl)]
    fn mul(self, t: Transform2D) -> Vec2 {
        t.basis_xform_inv(self - t.origin)
    }
}
impl Mul<&[Vec2]> for Transform2D {
    type Output = Vec<Vec2>;
    fn mul(self, points: &[Vec2]) -> Vec<Vec2> {
        points.iter().map(|p| self * *p).collect()
    }
}
/// The smallest upright rectangle around the transformed one.
impl Mul<Rect2> for Transform2D {
    type Output = Rect2;
    fn mul(self, r: Rect2) -> Rect2 {
        let (x, y) = (self.x.scale(r.size.x), self.y.scale(r.size.y));
        let position = self * r.position;
        Rect2::new(position, Vec2::ZERO).expand(position + x).expand(position + y).expand(position + x + y)
    }
}
impl Mul<Transform2D> for Rect2 {
    type Output = Rect2;
    fn mul(self, t: Transform2D) -> Rect2 {
        let (a, b) = (self.position, self.end());
        Rect2::new(a * t, Vec2::ZERO).expand(Vec2::new(a.x, b.y) * t).expand(b * t).expand(Vec2::new(b.x, a.y) * t)
    }
}
impl Mul<f64> for Transform2D {
    type Output = Self;
    fn mul(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s, self.origin * s)
    }
}
impl Div<f64> for Transform2D {
    type Output = Self;
    fn div(self, s: f64) -> Self {
        Self::new(self.x / s, self.y / s, self.origin / s)
    }
}
