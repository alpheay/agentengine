use super::{Aabb, Basis, Plane, Vec3};
use std::ops::{Div, Mul, MulAssign};

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
#[repr(C)]
pub struct Transform3D {
    pub basis: Basis,
    pub origin: Vec3,
}

impl Transform3D {
    pub const IDENTITY: Self = Self::new(Basis::IDENTITY, Vec3::ZERO);
    pub const FLIP_X: Self = Self::new(Basis::FLIP_X, Vec3::ZERO);
    pub const FLIP_Y: Self = Self::new(Basis::FLIP_Y, Vec3::ZERO);
    pub const FLIP_Z: Self = Self::new(Basis::FLIP_Z, Vec3::ZERO);

    #[inline]
    pub const fn new(basis: Basis, origin: Vec3) -> Self {
        Self { basis, origin }
    }
    /// GDScript's `Transform3D(x, y, z, origin)`.
    #[inline]
    pub const fn from_columns(x: Vec3, y: Vec3, z: Vec3, origin: Vec3) -> Self {
        Self { basis: Basis::from_columns(x, y, z), origin }
    }
    /// The inverse of a pure rotation and translation.
    pub fn inverse(self) -> Self {
        let basis = self.basis.transposed();
        Self { basis, origin: basis * -self.origin }
    }
    /// The inverse of any transform. If the determinant is 0, only the origin changes.
    pub fn affine_inverse(self) -> Self {
        let basis = self.basis.inverse();
        Self { basis, origin: basis * -self.origin }
    }
    pub fn orthonormalized(self) -> Self {
        Self { basis: self.basis.orthonormalized(), ..self }
    }
    /// A turn about the outer origin. No turn if `axis` is not a unit vector.
    pub fn rotated(self, axis: Vec3, angle: f64) -> Self {
        let turn = Basis::from_axis_angle(axis, angle);
        Self { basis: turn * self.basis, origin: turn * self.origin }
    }
    /// A turn about its own origin and axes.
    pub fn rotated_local(self, axis: Vec3, angle: f64) -> Self {
        Self { basis: self.basis * Basis::from_axis_angle(axis, angle), ..self }
    }
    /// Scaled about the outer origin.
    pub fn scaled(self, scale: Vec3) -> Self {
        Self { basis: self.basis.scaled(scale), origin: self.origin * scale }
    }
    /// Scaled about its own origin and axes.
    pub fn scaled_local(self, scale: Vec3) -> Self {
        Self { basis: self.basis.scaled_local(scale), ..self }
    }
    pub fn translated(self, offset: Vec3) -> Self {
        Self { origin: self.origin + offset, ..self }
    }
    /// Moved along its own axes.
    pub fn translated_local(self, offset: Vec3) -> Self {
        Self { origin: self.origin + self.basis * offset, ..self }
    }
    /// Turned so that -z points at `target`. Identity if the target is where it stands.
    pub fn looking_at(self, target: Vec3, up: Vec3) -> Self {
        self.looking_at_front(target, up, false)
    }
    /// With `use_model_front`, +z points at `target`.
    pub fn looking_at_front(self, target: Vec3, up: Vec3, use_model_front: bool) -> Self {
        if self.origin.is_equal_approx(target) {
            return Self::IDENTITY;
        }
        Self { basis: Basis::looking_at_front(target - self.origin, up, use_model_front), ..self }
    }
    /// Interpolates scale, rotation and origin separately.
    pub fn interpolate_with(self, to: Self, weight: f64) -> Self {
        let rotation = self.basis.get_rotation_quaternion().slerp(to.basis.get_rotation_quaternion(), weight);
        let scale = self.basis.get_scale().lerp(to.basis.get_scale(), weight);
        Self {
            basis: Basis::from(rotation.normalized()) * Basis::from_scale(scale),
            origin: self.origin.lerp(to.origin, weight),
        }
    }
    pub fn is_equal_approx(self, o: Self) -> bool {
        self.basis.is_equal_approx(o.basis) && self.origin.is_equal_approx(o.origin)
    }
    pub fn is_finite(self) -> bool {
        self.basis.is_finite() && self.origin.is_finite()
    }
}

/// `a * b` applies `b` first.
impl Mul for Transform3D {
    type Output = Self;
    #[inline]
    fn mul(self, o: Self) -> Self {
        Self { basis: self.basis * o.basis, origin: self * o.origin }
    }
}
impl MulAssign for Transform3D {
    #[inline]
    fn mul_assign(&mut self, o: Self) {
        *self = *self * o
    }
}
impl Mul<Vec3> for Transform3D {
    type Output = Vec3;
    #[inline]
    fn mul(self, v: Vec3) -> Vec3 {
        self.basis * v + self.origin
    }
}
/// The inverse of a pure rotation and translation.
impl Mul<Transform3D> for Vec3 {
    type Output = Vec3;
    #[inline]
    fn mul(self, t: Transform3D) -> Vec3 {
        (self - t.origin) * t.basis
    }
}
impl Mul<&[Vec3]> for Transform3D {
    type Output = Vec<Vec3>;
    fn mul(self, points: &[Vec3]) -> Vec<Vec3> {
        points.iter().map(|p| self * *p).collect()
    }
}
/// The smallest upright box around the transformed one.
impl Mul<Aabb> for Transform3D {
    type Output = Aabb;
    fn mul(self, b: Aabb) -> Aabb {
        let end = b.end();
        let (mut min, mut max) = (self.origin, self.origin);
        for i in 0..3 {
            for j in 0..3 {
                let e = self.basis.rows[i][j] * b.position[j];
                let f = self.basis.rows[i][j] * end[j];
                let (low, high) = if e < f { (e, f) } else { (f, e) };
                min[i] += low;
                max[i] += high;
            }
        }
        Aabb::new(min, max - min)
    }
}
impl Mul<Transform3D> for Aabb {
    type Output = Aabb;
    fn mul(self, t: Transform3D) -> Aabb {
        let first = Aabb::new(self.get_endpoint(7) * t, Vec3::ZERO);
        (0..7).rev().fold(first, |b, i| b.expand(self.get_endpoint(i) * t))
    }
}
/// The plane through a transformed point. `turn` maps the normal.
fn carry(plane: Plane, points: Transform3D, turn: Basis) -> Plane {
    Plane::from_point((turn * plane.normal).normalized(), points * plane.get_center())
}
impl Mul<Plane> for Transform3D {
    type Output = Plane;
    fn mul(self, plane: Plane) -> Plane {
        // The inverse transpose keeps the normal upright under uneven scaling.
        carry(plane, self, self.basis.inverse().transposed())
    }
}
/// Unlike for points, correct for every transform with an inverse.
impl Mul<Transform3D> for Plane {
    type Output = Plane;
    fn mul(self, t: Transform3D) -> Plane {
        carry(self, t.affine_inverse(), t.basis.transposed())
    }
}
impl Mul<f64> for Transform3D {
    type Output = Self;
    fn mul(self, s: f64) -> Self {
        Self { basis: self.basis * s, origin: self.origin * s }
    }
}
impl Div<f64> for Transform3D {
    type Output = Self;
    fn div(self, s: f64) -> Self {
        Self { basis: self.basis / s, origin: self.origin / s }
    }
}
