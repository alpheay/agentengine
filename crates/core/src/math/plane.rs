use super::Vec3;
use super::scalar::{CMP_EPSILON, single};
use std::ops::Neg;

/// All points `p` with `normal.dot(p) == d`.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
#[repr(C)]
pub struct Plane {
    pub normal: Vec3,
    pub d: f32,
}

#[inline]
pub const fn plane(a: f64, b: f64, c: f64, d: f64) -> Plane {
    Plane::new(super::vec3(a, b, c), d)
}

impl Plane {
    #[inline]
    pub const fn new(normal: Vec3, d: f64) -> Self {
        Self { normal, d: d as f32 }
    }
    pub fn from_point(normal: Vec3, point: Vec3) -> Self {
        Self { normal, d: normal.dot_single(point) }
    }
    /// Through three points that run clockwise when the normal points at the viewer.
    pub fn from_points(a: Vec3, b: Vec3, c: Vec3) -> Self {
        Self::from_point((a - c).cross(a - b).normalized(), a)
    }
    pub fn normalized(self) -> Self {
        let length = self.normal.length_single();
        if length == 0.0 {
            return Self::default();
        }
        Self { normal: self.normal / length as f64, d: self.d / length }
    }
    /// The point nearest to the origin, for a unit normal.
    pub fn get_center(self) -> Vec3 {
        self.normal.scale(self.d)
    }
    pub(super) fn distance_single(self, point: Vec3) -> f32 {
        self.normal.dot_single(point) - self.d
    }
    /// Positive on the side the normal points to.
    pub fn distance_to(self, point: Vec3) -> f64 {
        self.distance_single(point) as f64
    }
    pub fn is_point_over(self, point: Vec3) -> bool {
        self.normal.dot_single(point) > self.d
    }
    /// Within 0.00001 of the plane.
    pub fn has_point(self, point: Vec3) -> bool {
        self.has_point_within(point, CMP_EPSILON)
    }
    pub fn has_point_within(self, point: Vec3, tolerance: f64) -> bool {
        self.distance_single(point).abs() <= tolerance as f32
    }
    pub fn project(self, point: Vec3) -> Vec3 {
        point - self.normal.scale(self.distance_single(point))
    }
    pub fn intersect_3(self, b: Self, c: Self) -> Option<Vec3> {
        let denominator = self.normal.cross(b.normal).dot_single(c.normal);
        if single::is_zero_approx(denominator) {
            return None;
        }
        let sum = b.normal.cross(c.normal).scale(self.d)
            + c.normal.cross(self.normal).scale(b.d)
            + self.normal.cross(b.normal).scale(c.d);
        Some(sum / denominator as f64)
    }
    /// How far to go along `way` from `from`, negated.
    fn meet(self, from: Vec3, way: Vec3) -> Option<f32> {
        let den = self.normal.dot_single(way);
        if single::is_zero_approx(den) { None } else { Some(self.distance_single(from) / den) }
    }
    pub fn intersects_ray(self, from: Vec3, dir: Vec3) -> Option<Vec3> {
        let distance = self.meet(from, dir)?;
        if distance > CMP_EPSILON as f32 { None } else { Some(from + dir.scale(-distance)) }
    }
    pub fn intersects_segment(self, from: Vec3, to: Vec3) -> Option<Vec3> {
        let way = from - to;
        let distance = self.meet(from, way)?;
        if distance < -CMP_EPSILON as f32 || distance > 1.0 + CMP_EPSILON as f32 {
            None
        } else {
            Some(from + way.scale(-distance))
        }
    }
    pub fn is_equal_approx(self, o: Self) -> bool {
        self.normal.is_equal_approx(o.normal) && single::is_equal_approx(self.d, o.d)
    }
    pub fn is_finite(self) -> bool {
        self.normal.is_finite() && self.d.is_finite()
    }
}
/// The same plane facing the other way.
impl Neg for Plane {
    type Output = Self;
    fn neg(self) -> Self {
        Self { normal: -self.normal, d: -self.d }
    }
}
