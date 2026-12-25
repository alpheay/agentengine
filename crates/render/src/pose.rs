//! The little matrix work a camera and a shadow map need, in 64-bit so that
//! places far from the origin keep their precision.
pub type V3 = [f64; 3];
/// Column by column.
pub type M4 = [[f64; 4]; 4];

pub fn add(a: V3, b: V3) -> V3 {
    std::array::from_fn(|i| a[i] + b[i])
}
pub fn sub(a: V3, b: V3) -> V3 {
    std::array::from_fn(|i| a[i] - b[i])
}
pub fn scale(a: V3, s: f64) -> V3 {
    a.map(|v| v * s)
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn length(a: V3) -> f64 {
    dot(a, a).sqrt()
}
pub fn normalize(a: V3) -> V3 {
    scale(a, 1.0 / length(a).max(1e-300))
}

/// Three axes and an origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub axes: [V3; 3],
    pub origin: V3,
}
impl Pose {
    pub fn new(t: &[f64; 12]) -> Self {
        let v = |i| [t[i], t[i + 1], t[i + 2]];
        Self { axes: [v(0), v(3), v(6)], origin: v(9) }
    }
    pub fn turn(&self, p: V3) -> V3 {
        std::array::from_fn(|r| (0..3).map(|c| self.axes[c][r] * p[c]).sum())
    }
    pub fn apply(&self, p: V3) -> V3 {
        add(self.turn(p), self.origin)
    }
    pub fn mul(&self, o: &Self) -> Self {
        Self { axes: o.axes.map(|a| self.turn(a)), origin: self.apply(o.origin) }
    }
    /// Unit axes at right angles, starting from x.
    pub fn orthonormal(&self) -> Self {
        let x = normalize(self.axes[0]);
        let y = normalize(sub(self.axes[1], scale(x, dot(x, self.axes[1]))));
        let z = self.axes[2];
        let z = sub(sub(z, scale(x, dot(x, z))), scale(y, dot(y, z)));
        Self { axes: [x, y, normalize(z)], origin: self.origin }
    }
    /// Only for unit axes at right angles.
    pub fn inverse(&self) -> Self {
        let axes = std::array::from_fn(|c| std::array::from_fn(|r| self.axes[r][c]));
        let turned = Self { axes, origin: [0.0; 3] };
        Self { origin: scale(turned.turn(self.origin), -1.0), ..turned }
    }
    /// False for a flat one, where rounding alone decides about the sign.
    pub fn mirrored(&self) -> bool {
        let sides: f64 = self.axes.iter().map(|a| length(*a)).product();
        dot(cross(self.axes[0], self.axes[1]), self.axes[2]) < -1e-6 * sides
    }
    pub fn largest_scale(&self) -> f64 {
        self.axes.iter().map(|a| length(*a)).fold(0.0, f64::max)
    }
    pub fn matrix(&self) -> M4 {
        let [x, y, z] = self.axes;
        let o = self.origin;
        [[x[0], x[1], x[2], 0.0], [y[0], y[1], y[2], 0.0], [z[0], z[1], z[2], 0.0], [o[0], o[1], o[2], 1.0]]
    }
    /// Three rows of four, as the shaders read a transform.
    pub fn rows(&self) -> [[f32; 4]; 3] {
        std::array::from_fn(|r| [self.axes[0][r], self.axes[1][r], self.axes[2][r], self.origin[r]].map(|v| v as f32))
    }
}

impl From<agentengine_core::Transform3D> for Pose {
    fn from(t: agentengine_core::Transform3D) -> Self {
        Self {
            axes: std::array::from_fn(|c| t.basis.column(c).to_array().map(f64::from)),
            origin: t.origin.to_array().map(f64::from),
        }
    }
}
impl Default for Pose {
    fn default() -> Self {
        agentengine_core::Transform3D::IDENTITY.into()
    }
}
impl Pose {
    pub fn relative(mut self, eye: V3) -> Self {
        self.origin = sub(self.origin, eye);
        self
    }
}
pub fn mul(a: &M4, b: &M4) -> M4 {
    std::array::from_fn(|c| std::array::from_fn(|r| (0..4).map(|k| a[k][r] * b[c][k]).sum()))
}
pub fn to_f32(m: &M4) -> [[f32; 4]; 4] {
    m.map(|c| c.map(|v| v as f32))
}

/// Points outside have a positive distance.
#[derive(Clone, Copy, Debug)]
pub struct Plane {
    pub normal: V3,
    pub d: f64,
}
impl Plane {
    pub fn through(normal: V3, point: V3) -> Self {
        let normal = normalize(normal);
        Self { normal, d: dot(normal, point) }
    }
}

/// An axis aligned box in the world.
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub min: V3,
    pub max: V3,
}
impl Bounds {
    /// Around a box (corner, then size) that `pose` moved.
    pub fn new(pose: &Pose, b: &[f64; 6], margin: f64) -> Self {
        let half = [b[3] * 0.5, b[4] * 0.5, b[5] * 0.5];
        let center = pose.apply([b[0] + half[0], b[1] + half[1], b[2] + half[2]]);
        let reach: V3 =
            std::array::from_fn(|r| (0..3).map(|c| (pose.axes[c][r] * half[c]).abs()).sum::<f64>() + margin);
        Self { min: sub(center, reach), max: add(center, reach) }
    }
    pub fn center(&self) -> V3 {
        scale(add(self.min, self.max), 0.5)
    }
    pub fn distance(&self, p: V3) -> f64 {
        length(std::array::from_fn(|i| (self.min[i] - p[i]).max(p[i] - self.max[i]).max(0.0)))
    }
    /// Around both.
    pub fn with(&self, o: &Self) -> Self {
        Self {
            min: std::array::from_fn(|i| self.min[i].min(o.min[i])),
            max: std::array::from_fn(|i| self.max[i].max(o.max[i])),
        }
    }
    pub fn touches(&self, o: &Self) -> bool {
        (0..3).all(|i| self.min[i] <= o.max[i] && self.max[i] >= o.min[i])
    }
    /// The space that something left and the one that it came to: one box, unless it went far.
    pub fn and(self, now: Self) -> impl Iterator<Item = Self> {
        let near = self.touches(&now);
        [if near { self.with(&now) } else { self }].into_iter().chain((!near).then_some(now))
    }
    pub fn inside(&self, planes: &[Plane]) -> bool {
        planes.iter().all(|p| {
            let nearest: f64 =
                (0..3).map(|i| p.normal[i] * if p.normal[i] > 0.0 { self.min[i] } else { self.max[i] }).sum();
            nearest <= p.d
        })
    }
}

/// A camera's view volume between two distances.
pub struct Frustum {
    /// Bit 0 is right, bit 1 is up, bit 2 is far.
    pub corners: [V3; 8],
    /// Near, far, left, right, bottom, top.
    pub planes: [Plane; 6],
}
/// The corners of each plane of a frustum in the order of its planes.
const SIDES: [[usize; 4]; 6] = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5], [0, 1, 5, 4], [2, 3, 7, 6]];
impl Frustum {
    /// `width` and `height` are the half extents at distance 1, and `shift` is the middle there.
    pub fn new(camera: &Pose, width: f64, height: f64, shift: [f64; 2], near: f64, far: f64, parallel: bool) -> Self {
        let corners: [V3; 8] = std::array::from_fn(|i| {
            let z = if i & 4 == 0 { near } else { far };
            let distance = if parallel { 1. } else { z };
            let side = |bit: usize, half: f64, middle: f64| {
                (if i & bit == 0 { middle - half } else { middle + half }) * distance
            };
            camera.apply([side(1, width, shift[0]), side(2, height, shift[1]), -z])
        });
        let center = scale(corners.iter().fold([0.0; 3], |a, c| add(a, *c)), 0.125);
        let planes = SIDES.map(|s| {
            let [a, b, c] = [corners[s[0]], corners[s[1]], corners[s[2]]];
            outward(cross(sub(b, a), sub(c, a)), a, center)
        });
        Self { corners, planes }
    }
    pub fn center(&self) -> V3 {
        scale(self.corners.iter().fold([0.0; 3], |a, c| add(a, *c)), 0.125)
    }
    /// The space from which something can cast a shadow into the frustum:
    /// the frustum stretched towards the light.
    pub fn casters(&self, to_light: V3) -> Vec<Plane> {
        let center = self.center();
        let kept = self.planes.map(|p| dot(p.normal, to_light) <= 0.0);
        let mut planes: Vec<Plane> = (0..6).filter(|i| kept[*i]).map(|i| self.planes[i]).collect();
        for a in 0..6 {
            for b in 0..a {
                let edge: Vec<usize> = SIDES[a].iter().copied().filter(|c| SIDES[b].contains(c)).collect();
                if let [p, q] = edge[..]
                    && kept[a] != kept[b]
                {
                    let (p, q) = (self.corners[p], self.corners[q]);
                    planes.push(outward(cross(sub(q, p), to_light), p, center));
                }
            }
        }
        planes
    }
}
fn outward(normal: V3, point: V3, center: V3) -> Plane {
    let flip = if dot(normal, sub(center, point)) > 0.0 { -1.0 } else { 1.0 };
    Plane::through(scale(normal, flip), point)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn camera() -> Pose {
        Pose { axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], origin: [0.0; 3] }
    }
    fn at(p: V3) -> Bounds {
        Bounds { min: sub(p, [0.1; 3]), max: add(p, [0.1; 3]) }
    }
    #[test]
    fn frustum_keeps_what_the_camera_sees() {
        let f = Frustum::new(&camera(), 1.0, 0.5, [0.0; 2], 0.1, 100.0, false);
        assert!(at([0.0, 0.0, -10.0]).inside(&f.planes));
        assert!(at([9.0, 4.0, -10.0]).inside(&f.planes));
        for p in [[0.0, 0.0, 10.0], [12.0, 0.0, -10.0], [0.0, 6.0, -10.0], [0.0, 0.0, -101.0]] {
            assert!(!at(p).inside(&f.planes), "{p:?}");
        }
    }
    #[test]
    fn casters_lie_between_frustum_and_light() {
        let f = Frustum::new(&camera(), 1.0, 0.5, [0.0; 2], 0.1, 100.0, false);
        let planes = f.casters([0.0, 1.0, 0.0]);
        assert!(at([0.0, 500.0, -10.0]).inside(&planes));
        assert!(!at([0.0, -30.0, -10.0]).inside(&planes));
        assert!(!at([30.0, 500.0, -10.0]).inside(&planes));
        assert!(!at([0.0, 500.0, 10.0]).inside(&planes));
    }
    #[test]
    fn flat_things_are_not_mirrored() {
        let turned = |a: f64| {
            let (s, c) = a.sin_cos();
            Pose { axes: [[c, s * s, s * c], [-s, c * s, c * c], [0.0, -c, s]], origin: [0.0; 3] }
        };
        let sided = |x: f64| Pose { axes: [[x, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], origin: [0.0; 3] };
        for i in 0..1000 {
            let turn = turned(f64::from(i) * 0.01);
            for (x, mirrored) in [(0.0, false), (1e-3, false), (-1e-3, true), (-1.0, true)] {
                assert_eq!(turn.mul(&sided(x)).mul(&turn.mul(&turn)).mirrored(), mirrored, "{i} {x}");
            }
        }
    }
    #[test]
    fn inverse_undoes_a_pose() {
        let p = Pose { axes: [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]], origin: [3.0, 4.0, 5.0] };
        let q = p.inverse().apply(p.apply([7.0, 8.0, 9.0]));
        assert!(length(sub(q, [7.0, 8.0, 9.0])) < 1e-12);
    }
}
