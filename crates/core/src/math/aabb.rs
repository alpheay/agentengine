use super::{Plane, Vec3};

/// An axis-aligned box. It expects a size that is not negative; `abs` makes one.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
#[repr(C)]
pub struct Aabb {
    pub position: Vec3,
    pub size: Vec3,
}

const AXES: [Vec3; 3] = [Vec3::RIGHT, Vec3::UP, Vec3::BACK];

impl Aabb {
    #[inline]
    pub const fn new(position: Vec3, size: Vec3) -> Self {
        Self { position, size }
    }
    /// The corner opposite to `position`.
    #[inline]
    pub fn end(self) -> Vec3 {
        self.position + self.size
    }
    /// Moves the end and keeps the position.
    #[inline]
    pub fn set_end(&mut self, end: Vec3) {
        self.size = end - self.position;
    }
    #[inline]
    pub fn get_center(self) -> Vec3 {
        self.position + self.size.scale(0.5)
    }
    pub fn get_volume(self) -> f64 {
        (self.size.x * self.size.y * self.size.z) as f64
    }
    pub fn has_volume(self) -> bool {
        self.size.x > 0.0 && self.size.y > 0.0 && self.size.z > 0.0
    }
    pub fn has_surface(self) -> bool {
        self.size.x > 0.0 || self.size.y > 0.0 || self.size.z > 0.0
    }
    /// All faces belong to the box, unlike the far edges of a rectangle.
    #[inline]
    pub fn has_point(self, point: Vec3) -> bool {
        let end = self.end();
        !(0..3).any(|i| point[i] < self.position[i] || point[i] > end[i])
    }
    /// Touching faces do not count.
    #[inline]
    pub fn intersects(self, with: Self) -> bool {
        let (end, with_end) = (self.end(), with.end());
        !(0..3).any(|i| self.position[i] >= with_end[i] || end[i] <= with.position[i])
    }
    pub fn encloses(self, with: Self) -> bool {
        let (end, with_end) = (self.end(), with.end());
        (0..3).all(|i| self.position[i] <= with.position[i] && end[i] >= with_end[i])
    }
    /// Empty at the origin when the two are apart. Touching boxes give a flat box.
    pub fn intersection(self, with: Self) -> Self {
        let (end, with_end) = (self.end(), with.end());
        if (0..3).any(|i| self.position[i] > with_end[i] || end[i] < with.position[i]) {
            return Self::default();
        }
        let position = self.position.max(with.position);
        Self { position, size: end.min(with_end) - position }
    }
    /// The smallest box around both.
    pub fn merge(self, with: Self) -> Self {
        let position = self.position.min(with.position);
        Self { position, size: self.end().max(with.end()) - position }
    }
    /// The smallest box around this one and a point.
    pub fn expand(self, to: Vec3) -> Self {
        let position = to.min(self.position);
        Self { position, size: to.max(self.end()) - position }
    }
    /// Larger by `by` on every side.
    pub fn grow(self, by: f64) -> Self {
        let by = Vec3::splat(by as f32);
        Self { position: self.position - by, size: self.size + by.scale(2.0) }
    }
    /// The same space with a size that is not negative.
    pub fn abs(self) -> Self {
        Self { position: self.position + self.size.minf(0.0), size: self.size.abs() }
    }
    /// The corner furthest in a direction.
    pub fn get_support(self, direction: Vec3) -> Vec3 {
        let reach = |i: usize| {
            if direction[i] > 0.0 { self.position[i] + self.size[i] } else { self.position[i] }
        };
        Vec3::new(reach(0), reach(1), reach(2))
    }
    /// Corner 0 to 7: bit 2 is the far x, bit 1 the far y, bit 0 the far z. Zero for other numbers.
    pub fn get_endpoint(self, i: i64) -> Vec3 {
        if !(0..8).contains(&i) {
            return Vec3::ZERO;
        }
        let end = self.end();
        let pick = |bit: i64, axis: usize| {
            if i & bit != 0 { end[axis] } else { self.position[axis] }
        };
        Vec3::new(pick(4, 0), pick(2, 1), pick(1, 2))
    }
    /// The first of the longest axes.
    pub fn get_longest_axis_index(self) -> usize {
        (1..3).fold(0, |best, i| if self.size[i] > self.size[best] { i } else { best })
    }
    pub fn get_longest_axis(self) -> Vec3 {
        AXES[self.get_longest_axis_index()]
    }
    pub fn get_longest_axis_size(self) -> f64 {
        self.size[self.get_longest_axis_index()] as f64
    }
    /// The first of the shortest axes.
    pub fn get_shortest_axis_index(self) -> usize {
        (1..3).fold(0, |best, i| if self.size[i] < self.size[best] { i } else { best })
    }
    pub fn get_shortest_axis(self) -> Vec3 {
        AXES[self.get_shortest_axis_index()]
    }
    pub fn get_shortest_axis_size(self) -> f64 {
        self.size[self.get_shortest_axis_index()] as f64
    }
    /// Corners on both sides of the plane.
    pub fn intersects_plane(self, plane: Plane) -> bool {
        let over = (0..8).filter(|i| plane.distance_single(self.get_endpoint(*i)) > 0.0).count();
        over > 0 && over < 8
    }
    /// Where a ray enters the box, or `from` when it starts inside.
    pub fn intersects_ray(self, from: Vec3, dir: Vec3) -> Option<Vec3> {
        let end = self.end();
        let (mut near, mut far) = (-1e20f32, 1e20f32);
        let mut axis = 0;
        for i in 0..3 {
            if dir[i] == 0.0 {
                if from[i] < self.position[i] || from[i] > end[i] {
                    return None;
                }
                continue;
            }
            let mut t1 = (self.position[i] - from[i]) / dir[i];
            let mut t2 = (end[i] - from[i]) / dir[i];
            if t1 > t2 {
                (t1, t2) = (t2, t1);
            }
            if t1 >= near {
                near = t1;
                axis = i;
            }
            if t2 < far {
                if t2 < 0.0 {
                    return None;
                }
                far = t2;
            }
            if near > far {
                return None;
            }
        }
        if near < 0.0 {
            return Some(from);
        }
        let mut point = from + dir.scale(near);
        // Exactly on the face, whatever the rounding did.
        point[axis] = if dir[axis] >= 0.0 { self.position[axis] } else { end[axis] };
        Some(point)
    }
    /// Where a segment enters the box, or `from` when it starts inside.
    pub fn intersects_segment(self, from: Vec3, to: Vec3) -> Option<Vec3> {
        let end = self.end();
        let (mut min, mut max) = (0.0f32, 1.0f32);
        for i in 0..3 {
            let (a, b, begin, end) = (from[i], to[i], self.position[i], end[i]);
            let length = b - a;
            let (near, far) = if a < b {
                if a > end || b < begin {
                    return None;
                }
                (if a < begin { (begin - a) / length } else { 0.0 }, if b > end { (end - a) / length } else { 1.0 })
            } else {
                if b > end || a < begin {
                    return None;
                }
                (if a > end { (end - a) / length } else { 0.0 }, if b < begin { (begin - a) / length } else { 1.0 })
            };
            if near > min {
                min = near;
            }
            if far < max {
                max = far;
            }
            if max < min {
                return None;
            }
        }
        Some(from + (to - from).scale(min))
    }
    pub fn is_equal_approx(self, o: Self) -> bool {
        self.position.is_equal_approx(o.position) && self.size.is_equal_approx(o.size)
    }
    pub fn is_finite(self) -> bool {
        self.position.is_finite() && self.size.is_finite()
    }
}
