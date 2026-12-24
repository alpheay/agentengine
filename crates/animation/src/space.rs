//! Small, plain arithmetic for the loops over bones. The types of `core` check their input at each
//! step, which is right for a game and too slow here.
use agentengine_core::{Basis, Quat, Transform3D, Vec3};

/// A vector times a number in 32 bits.
pub(crate) trait By {
    fn by(self, factor: f32) -> Self;
}

impl By for Vec3 {
    fn by(self, factor: f32) -> Self {
        Self::new(self.x * factor, self.y * factor, self.z * factor)
    }
}

pub(crate) fn turn(q: Quat, v: Vec3) -> Vec3 {
    let (tx, ty, tz) = (2.0 * (q.y * v.z - q.z * v.y), 2.0 * (q.z * v.x - q.x * v.z), 2.0 * (q.x * v.y - q.y * v.x));
    Vec3::new(
        v.x + q.w * tx + q.y * tz - q.z * ty,
        v.y + q.w * ty + q.z * tx - q.x * tz,
        v.z + q.w * tz + q.x * ty - q.y * tx,
    )
}

pub(crate) fn conjugate(q: Quat) -> Quat {
    Quat::new(-q.x, -q.y, -q.z, q.w)
}

pub(crate) fn unit(q: Quat) -> Quat {
    let size = q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w;
    if size < 1e-20 {
        return Quat::IDENTITY;
    }
    let k = 1.0 / size.sqrt();
    Quat::new(q.x * k, q.y * k, q.z * k, q.w * k)
}

/// Part of the way from one rotation to another, the shorter way round. A straight line whose weight is
/// corrected so that the speed is even: within 0.0012 radians of the exact arc below 120 degrees, without any
/// trigonometry.
pub(crate) fn between(a: Quat, b: Quat, t: f32) -> Quat {
    let mut d = a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w;
    let sign = if d < 0.0 { -1.0 } else { 1.0 };
    d *= sign;
    let first = 1.0904 + d * (-3.2452 + d * (3.55645 - d * 1.43519));
    let second = 0.848013 + d * (-1.06021 + d * 0.215638);
    let k = first * (t - 0.5) * (t - 0.5) + second;
    let t = t + t * (t - 0.5) * (t - 1.0) * k;
    let (u, v) = (1.0 - t, t * sign);
    unit(Quat::new(a.x * u + b.x * v, a.y * u + b.y * v, a.z * u + b.z * v, a.w * u + b.w * v))
}

pub(crate) fn mix(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    Vec3::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.z + (b.z - a.z) * t)
}

pub(crate) fn times(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x * b.x, a.y * b.y, a.z * b.z)
}

pub(crate) fn dot(a: Vec3, b: Vec3) -> f32 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

pub(crate) fn length(v: Vec3) -> f32 {
    dot(v, v).sqrt()
}

/// A direction, or `other` for a vector without one.
pub(crate) fn direction(v: Vec3, other: Vec3) -> Vec3 {
    let size = length(v);
    if size > 1e-6 { v.by(1.0 / size) } else { other }
}

/// The shortest turn that takes one direction to another.
pub(crate) fn turn_to(from: Vec3, to: Vec3) -> Quat {
    Quat::from_vectors(from, to)
}

/// `parent * child`, only the numbers.
pub(crate) fn join(a: &Transform3D, b: &Transform3D) -> Transform3D {
    let (m, n) = (&a.basis.rows, &b.basis.rows);
    let row = |r: Vec3| {
        Vec3::new(
            r.x * n[0].x + r.y * n[1].x + r.z * n[2].x,
            r.x * n[0].y + r.y * n[1].y + r.z * n[2].y,
            r.x * n[0].z + r.y * n[1].z + r.z * n[2].z,
        )
    };
    let o = b.origin;
    Transform3D {
        basis: Basis { rows: [row(m[0]), row(m[1]), row(m[2])] },
        origin: Vec3::new(dot(m[0], o) + a.origin.x, dot(m[1], o) + a.origin.y, dot(m[2], o) + a.origin.z),
    }
}

#[test]
fn between_is_close_to_the_arc() {
    let mut worst = 0.0f64;
    for step in 1..=24 {
        let b = Quat::from_axis_angle(Vec3::new(0.6, 0.0, 0.8), f64::from(step) * std::f64::consts::PI / 36.0);
        for i in 0..=20 {
            let t = i as f32 / 20.0;
            for b in [b, -b] {
                let (near, exact) = (between(Quat::IDENTITY, b, t), Quat::IDENTITY.slerp(b, f64::from(t)));
                let apart = Quat::new(near.x - exact.x, near.y - exact.y, near.z - exact.z, near.w - exact.w);
                let other = Quat::new(near.x + exact.x, near.y + exact.y, near.z + exact.z, near.w + exact.w);
                worst = worst.max(2.0 * apart.length().min(other.length()));
            }
        }
    }
    assert!(worst < 0.0012, "{worst}");
}

#[test]
fn turning_is_that_of_core() {
    let q = Quat::from_euler(Vec3::new(0.3, -1.2, 2.0));
    let v = Vec3::new(1.0, 2.0, -3.0);
    assert!((turn(q, v) - q * v).length() < 1e-5);
}
