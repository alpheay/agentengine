use super::scalar::{UNIT_EPSILON, single};
use super::{Quat, Vec3, real};
use std::f64::consts::FRAC_PI_2;
use std::ops::{Div, Mul, MulAssign};

/// Three rows, as Godot stores a basis. `column(i)` is the image of axis `i`.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
#[repr(C)]
pub struct Basis {
    pub rows: [Vec3; 3],
}

/// The order of the matrix product, so the last axis turns first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EulerOrder {
    Xyz,
    Xzy,
    /// The default of every function that takes no order.
    #[default]
    Yxz,
    Yzx,
    Zxy,
    Zyx,
}

impl Default for Basis {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Basis {
    pub const IDENTITY: Self = Self::from_rows(Vec3::RIGHT, Vec3::UP, Vec3::BACK);
    pub const FLIP_X: Self = Self::from_rows(Vec3::LEFT, Vec3::UP, Vec3::BACK);
    pub const FLIP_Y: Self = Self::from_rows(Vec3::RIGHT, Vec3::DOWN, Vec3::BACK);
    pub const FLIP_Z: Self = Self::from_rows(Vec3::RIGHT, Vec3::UP, Vec3::FORWARD);

    #[inline]
    pub const fn from_rows(x: Vec3, y: Vec3, z: Vec3) -> Self {
        Self { rows: [x, y, z] }
    }
    /// GDScript's `Basis(x, y, z)`: the images of the three axes.
    #[inline]
    pub const fn from_columns(x: Vec3, y: Vec3, z: Vec3) -> Self {
        Self::from_rows(x, y, z).transposed()
    }
    /// Identity if `axis` is not a unit vector.
    pub fn from_axis_angle(axis: Vec3, angle: f64) -> Self {
        if !axis.is_normalized() {
            return Self::IDENTITY;
        }
        let (sine, cosine) = real::sincosf(angle as f32);
        let t = 1.0 - cosine;
        let diagonal = |v: f32| v * v + cosine * (1.0 - v * v);
        let (xy, zs) = (axis.x * axis.y * t, axis.z * sine);
        let (xz, ys) = (axis.x * axis.z * t, axis.y * sine);
        let (yz, xs) = (axis.y * axis.z * t, axis.x * sine);
        Self::from_rows(
            Vec3::new(diagonal(axis.x), xy - zs, xz + ys),
            Vec3::new(xy + zs, diagonal(axis.y), yz - xs),
            Vec3::new(xz - ys, yz + xs, diagonal(axis.z)),
        )
    }
    /// Angles about x, y and z, applied in the order z, x, y.
    pub fn from_euler(euler: Vec3) -> Self {
        Self::from_euler_order(euler, EulerOrder::Yxz)
    }
    pub fn from_euler_order(euler: Vec3, order: EulerOrder) -> Self {
        let (s, c) = real::sincosf(euler.x);
        let x = Self::from_rows(Vec3::RIGHT, Vec3::new(0.0, c, -s), Vec3::new(0.0, s, c));
        let (s, c) = real::sincosf(euler.y);
        let y = Self::from_rows(Vec3::new(c, 0.0, s), Vec3::UP, Vec3::new(-s, 0.0, c));
        let (s, c) = real::sincosf(euler.z);
        let z = Self::from_rows(Vec3::new(c, -s, 0.0), Vec3::new(s, c, 0.0), Vec3::BACK);
        match order {
            EulerOrder::Xyz => x * (y * z),
            EulerOrder::Xzy => x * z * y,
            EulerOrder::Yxz => y * x * z,
            EulerOrder::Yzx => y * z * x,
            EulerOrder::Zxy => z * x * y,
            EulerOrder::Zyx => z * y * x,
        }
    }
    pub const fn from_scale(scale: Vec3) -> Self {
        Self::from_rows(Vec3::new(scale.x, 0.0, 0.0), Vec3::new(0.0, scale.y, 0.0), Vec3::new(0.0, 0.0, scale.z))
    }
    /// -z points along `target`. Identity if either argument is zero.
    pub fn looking_at(target: Vec3, up: Vec3) -> Self {
        Self::looking_at_front(target, up, false)
    }
    /// With `use_model_front`, +z points along `target`.
    pub fn looking_at_front(target: Vec3, up: Vec3, use_model_front: bool) -> Self {
        if target.is_zero_approx() || up.is_zero_approx() {
            return Self::IDENTITY;
        }
        let z = target.normalized();
        let z = if use_model_front { z } else { -z };
        let x = up.cross(z);
        // Any side will do when looking straight up or down.
        let x = if x.is_zero_approx() { up.get_any_perpendicular() } else { x }.normalized();
        Self::from_columns(x, z.cross(x), z)
    }

    #[inline]
    pub const fn column(&self, i: usize) -> Vec3 {
        let [a, b, c] = &self.rows;
        match i {
            0 => Vec3::new(a.x, b.x, c.x),
            1 => Vec3::new(a.y, b.y, c.y),
            2 => Vec3::new(a.z, b.z, c.z),
            _ => panic!("a basis has three columns"),
        }
    }
    #[inline]
    pub fn set_column(&mut self, i: usize, v: Vec3) {
        self.rows[0][i] = v.x;
        self.rows[1][i] = v.y;
        self.rows[2][i] = v.z;
    }
    /// The image of the x axis: GDScript's `basis.x`.
    #[inline]
    pub const fn x(&self) -> Vec3 {
        self.column(0)
    }
    #[inline]
    pub const fn y(&self) -> Vec3 {
        self.column(1)
    }
    #[inline]
    pub const fn z(&self) -> Vec3 {
        self.column(2)
    }
    fn columns(&self) -> [Vec3; 3] {
        [self.x(), self.y(), self.z()]
    }
    #[inline]
    pub const fn transposed(self) -> Self {
        Self::from_rows(self.column(0), self.column(1), self.column(2))
    }
    fn determinant_single(&self) -> f32 {
        let [a, b, c] = self.rows;
        a.x * (b.y * c.z - c.y * b.z) - b.x * (a.y * c.z - c.y * a.z) + c.x * (a.y * b.z - b.y * a.z)
    }
    pub fn determinant(&self) -> f64 {
        self.determinant_single() as f64
    }
    /// Unchanged if the determinant is 0.
    pub fn inverse(self) -> Self {
        let m = &self.rows;
        let cofactor = |r1: usize, c1: usize, r2: usize, c2: usize| m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1];
        let co = [cofactor(1, 1, 2, 2), cofactor(1, 2, 2, 0), cofactor(1, 0, 2, 1)];
        let det = m[0].x * co[0] + m[0].y * co[1] + m[0].z * co[2];
        if det == 0.0 {
            return self;
        }
        let s = 1.0 / det;
        Self::from_rows(
            Vec3::new(co[0] * s, cofactor(0, 2, 2, 1) * s, cofactor(0, 1, 1, 2) * s),
            Vec3::new(co[1] * s, cofactor(0, 0, 2, 2) * s, cofactor(0, 2, 1, 0) * s),
            Vec3::new(co[2] * s, cofactor(0, 1, 2, 0) * s, cofactor(0, 0, 1, 1) * s),
        )
    }
    /// Straightened with the Gram-Schmidt process: x keeps its direction.
    pub fn orthonormalized(self) -> Self {
        let [x, y, z] = self.columns();
        let x = x.normalized();
        let y = (y - x.scale(x.dot_single(y))).normalized();
        let z = (z - x.scale(x.dot_single(z)) - y.scale(y.dot_single(z))).normalized();
        Self::from_columns(x, y, z)
    }
    /// A turn after this one. No turn if `axis` is not a unit vector.
    pub fn rotated(self, axis: Vec3, angle: f64) -> Self {
        Self::from_axis_angle(axis, angle) * self
    }
    /// Scaled along the outer axes.
    pub fn scaled(self, scale: Vec3) -> Self {
        let [a, b, c] = self.rows;
        Self::from_rows(a.scale(scale.x), b.scale(scale.y), c.scale(scale.z))
    }
    /// Scaled along its own axes.
    pub fn scaled_local(self, scale: Vec3) -> Self {
        Self { rows: self.rows.map(|row| row * scale) }
    }
    /// The lengths of the columns, negative for a mirrored basis.
    pub fn get_scale(&self) -> Vec3 {
        let [x, y, z] = self.columns();
        Vec3::new(x.length_single(), y.length_single(), z.length_single())
            .scale(single::signf(self.determinant_single()))
    }
    pub fn get_euler(&self) -> Vec3 {
        self.get_euler_order(EulerOrder::Yxz)
    }
    pub fn get_euler_order(&self, order: EulerOrder) -> Vec3 {
        // Angles within 0.04 degrees of a pole are treated as the pole.
        const LIMIT: f32 = 1.0 - 0.00000025;
        const QUARTER: f32 = FRAC_PI_2 as f32;
        use real::{asinf, atan2f};
        let [a, b, c] = self.rows;
        // Each first test is `<` with the pole in `else`, which is where NaN goes too.
        match order {
            EulerOrder::Xyz => {
                if a.z < LIMIT {
                    if a.z > -LIMIT {
                        if b.x == 0.0 && a.y == 0.0 && b.z == 0.0 && c.y == 0.0 && b.y == 1.0 {
                            // A pure turn about y gets the simplest form.
                            Vec3::new(0.0, atan2f(a.z, a.x), 0.0)
                        } else {
                            Vec3::new(atan2f(-b.z, c.z), asinf(a.z), atan2f(-a.y, a.x))
                        }
                    } else {
                        Vec3::new(atan2f(c.y, b.y), -QUARTER, 0.0)
                    }
                } else {
                    Vec3::new(atan2f(c.y, b.y), QUARTER, 0.0)
                }
            }
            EulerOrder::Xzy => {
                if a.y < LIMIT {
                    if a.y > -LIMIT {
                        Vec3::new(atan2f(c.y, b.y), atan2f(a.z, a.x), asinf(-a.y))
                    } else {
                        Vec3::new(-atan2f(b.z, c.z), 0.0, QUARTER)
                    }
                } else {
                    Vec3::new(-atan2f(b.z, c.z), 0.0, -QUARTER)
                }
            }
            EulerOrder::Yxz => {
                if b.z < LIMIT {
                    if b.z > -LIMIT {
                        if b.x == 0.0 && a.y == 0.0 && a.z == 0.0 && c.x == 0.0 && a.x == 1.0 {
                            // A pure turn about x gets the simplest form.
                            Vec3::new(atan2f(-b.z, b.y), 0.0, 0.0)
                        } else {
                            Vec3::new(asinf(-b.z), atan2f(a.z, c.z), atan2f(b.x, b.y))
                        }
                    } else {
                        Vec3::new(QUARTER, atan2f(a.y, a.x), 0.0)
                    }
                } else {
                    Vec3::new(-QUARTER, -atan2f(a.y, a.x), 0.0)
                }
            }
            EulerOrder::Yzx => {
                if b.x < LIMIT {
                    if b.x > -LIMIT {
                        Vec3::new(atan2f(-b.z, b.y), atan2f(-c.x, a.x), asinf(b.x))
                    } else {
                        Vec3::new(atan2f(c.y, c.z), 0.0, -QUARTER)
                    }
                } else {
                    Vec3::new(atan2f(c.y, c.z), 0.0, QUARTER)
                }
            }
            EulerOrder::Zxy => {
                if c.y < LIMIT {
                    if c.y > -LIMIT {
                        Vec3::new(asinf(c.y), atan2f(-c.x, c.z), atan2f(-a.y, b.y))
                    } else {
                        Vec3::new(-QUARTER, atan2f(a.z, a.x), 0.0)
                    }
                } else {
                    Vec3::new(QUARTER, atan2f(a.z, a.x), 0.0)
                }
            }
            EulerOrder::Zyx => {
                if c.x < LIMIT {
                    if c.x > -LIMIT {
                        Vec3::new(atan2f(c.y, c.z), asinf(-c.x), atan2f(b.x, a.x))
                    } else {
                        Vec3::new(0.0, QUARTER, -atan2f(a.y, b.y))
                    }
                } else {
                    Vec3::new(0.0, -QUARTER, -atan2f(a.y, b.y))
                }
            }
        }
    }
    /// Orthogonal and scaled evenly, so angles are preserved.
    pub fn is_conformal(&self) -> bool {
        let [x, y, z] = self.columns();
        let squared = x.dot_single(x);
        single::is_equal_approx(squared, y.dot_single(y))
            && single::is_equal_approx(squared, z.dot_single(z))
            && single::is_zero_approx(x.dot_single(y))
            && single::is_zero_approx(x.dot_single(z))
            && single::is_zero_approx(y.dot_single(z))
    }
    fn is_rotation(&self) -> bool {
        self.is_conformal() && single::is_equal_approx_within(self.determinant_single(), 1.0, UNIT_EPSILON as f32)
    }
    pub(super) fn get_quaternion(&self) -> Quat {
        if !self.is_rotation() {
            return Quat::IDENTITY;
        }
        let m = &self.rows;
        let trace = m[0].x + m[1].y + m[2].z;
        if trace > 0.0 {
            let s = (trace + 1.0).sqrt();
            let w = s * 0.5;
            let s = 0.5 / s;
            return Quat::new((m[2].y - m[1].z) * s, (m[0].z - m[2].x) * s, (m[1].x - m[0].y) * s, w);
        }
        let i = if m[0].x < m[1].y {
            if m[1].y < m[2].z { 2 } else { 1 }
        } else if m[0].x < m[2].z {
            2
        } else {
            0
        };
        let j = (i + 1) % 3;
        let k = (i + 2) % 3;
        let s = (m[i][i] - m[j][j] - m[k][k] + 1.0).sqrt();
        let mut q = Quat::ZERO;
        q[i] = s * 0.5;
        let s = 0.5 / s;
        q.w = (m[k][j] - m[j][k]) * s;
        q[j] = (m[j][i] + m[i][j]) * s;
        q[k] = (m[k][i] + m[i][k]) * s;
        q
    }
    /// The rotation left after removing scale, shear and mirroring.
    pub fn get_rotation_quaternion(&self) -> Quat {
        let m = self.orthonormalized();
        let m = if m.determinant_single() < 0.0 { m.scaled(Vec3::splat(-1.0)) } else { m };
        m.get_quaternion()
    }
    /// Between two rotations. A basis that is not a pure rotation counts as identity.
    pub fn slerp(self, to: Self, weight: f64) -> Self {
        let mut b = Self::from(Quat::from(self).slerp(Quat::from(to), weight));
        for i in 0..3 {
            let length = single::lerp(self.rows[i].length_single(), to.rows[i].length_single(), weight as f32);
            b.rows[i] = b.rows[i].scale(length);
        }
        b
    }
    /// The dot product of a column with `with`.
    pub fn tdotx(&self, with: Vec3) -> f64 {
        self.x().dot(with)
    }
    pub fn tdoty(&self, with: Vec3) -> f64 {
        self.y().dot(with)
    }
    pub fn tdotz(&self, with: Vec3) -> f64 {
        self.z().dot(with)
    }
    pub fn is_equal_approx(&self, o: Self) -> bool {
        (0..3).all(|i| self.rows[i].is_equal_approx(o.rows[i]))
    }
    pub fn is_finite(&self) -> bool {
        self.rows.iter().all(|row| row.is_finite())
    }
}

impl From<Quat> for Basis {
    fn from(q: Quat) -> Self {
        let s = 2.0 / q.dot_single(q);
        let (xs, ys, zs) = (q.x * s, q.y * s, q.z * s);
        let (wx, wy, wz) = (q.w * xs, q.w * ys, q.w * zs);
        let (xx, xy, xz) = (q.x * xs, q.x * ys, q.x * zs);
        let (yy, yz, zz) = (q.y * ys, q.y * zs, q.z * zs);
        Self::from_rows(
            Vec3::new(1.0 - (yy + zz), xy - wz, xz + wy),
            Vec3::new(xy + wz, 1.0 - (xx + zz), yz - wx),
            Vec3::new(xz - wy, yz + wx, 1.0 - (xx + yy)),
        )
    }
}
impl Mul for Basis {
    type Output = Self;
    #[inline]
    fn mul(self, o: Self) -> Self {
        let [x, y, z] = o.columns();
        Self { rows: self.rows.map(|r| Vec3::new(x.dot_single(r), y.dot_single(r), z.dot_single(r))) }
    }
}
impl MulAssign for Basis {
    #[inline]
    fn mul_assign(&mut self, o: Self) {
        *self = *self * o
    }
}
impl Mul<Vec3> for Basis {
    type Output = Vec3;
    #[inline]
    fn mul(self, v: Vec3) -> Vec3 {
        let [a, b, c] = self.rows;
        Vec3::new(a.dot_single(v), b.dot_single(v), c.dot_single(v))
    }
}
/// The transposed product, which is the inverse for a rotation.
impl Mul<Basis> for Vec3 {
    type Output = Vec3;
    #[inline]
    fn mul(self, b: Basis) -> Vec3 {
        b.transposed() * self
    }
}
impl Mul<f64> for Basis {
    type Output = Self;
    #[inline]
    fn mul(self, s: f64) -> Self {
        Self { rows: self.rows.map(|row| row * s) }
    }
}
impl Div<f64> for Basis {
    type Output = Self;
    #[inline]
    fn div(self, s: f64) -> Self {
        Self { rows: self.rows.map(|row| row / s) }
    }
}
