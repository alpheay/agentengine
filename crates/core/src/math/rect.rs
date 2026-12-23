//! Axis-aligned rectangles.
use super::{Vec2, Vec2i};

/// A side of a rectangle, for `grow_side`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Top,
    Right,
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
#[repr(C)]
pub struct Rect2 {
    pub position: Vec2,
    pub size: Vec2,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
#[repr(C)]
pub struct Rect2i {
    pub position: Vec2i,
    pub size: Vec2i,
}

#[inline]
pub const fn rect2(x: f64, y: f64, width: f64, height: f64) -> Rect2 {
    Rect2 { position: super::vec2(x, y), size: super::vec2(width, height) }
}
#[inline]
pub const fn rect2i(x: i32, y: i32, width: i32, height: i32) -> Rect2i {
    Rect2i { position: Vec2i::new(x, y), size: Vec2i::new(width, height) }
}

/// What both rectangles share. They expect a size that is not negative; `abs`
/// makes one.
macro_rules! rectangle {
    ($name:ident, $vector:ident, $zero:literal, $minimum:ident) => {
        impl $name {
            #[inline]
            pub const fn new(position: $vector, size: $vector) -> Self {
                Self { position, size }
            }
            /// The corner opposite to `position`.
            #[inline]
            pub fn end(self) -> $vector {
                self.position + self.size
            }
            /// Moves the end and keeps the position.
            #[inline]
            pub fn set_end(&mut self, end: $vector) {
                self.size = end - self.position;
            }
            #[inline]
            pub fn has_area(self) -> bool {
                self.size.x > $zero && self.size.y > $zero
            }
            /// The left and top edges belong to the rectangle, the right and bottom ones do not.
            #[inline]
            pub fn has_point(self, point: $vector) -> bool {
                let end = self.end();
                !(point.x < self.position.x || point.y < self.position.y || point.x >= end.x || point.y >= end.y)
            }
            /// Touching edges do not count.
            #[inline]
            pub fn intersects(self, b: Self) -> bool {
                let (end, b_end) = (self.end(), b.end());
                !(self.position.x >= b_end.x
                    || end.x <= b.position.x
                    || self.position.y >= b_end.y
                    || end.y <= b.position.y)
            }
            pub fn encloses(self, b: Self) -> bool {
                let (end, b_end) = (self.end(), b.end());
                b.position.x >= self.position.x
                    && b.position.y >= self.position.y
                    && b_end.x <= end.x
                    && b_end.y <= end.y
            }
            /// Empty at the origin when the two do not overlap.
            pub fn intersection(self, b: Self) -> Self {
                if !self.intersects(b) {
                    return Self::default();
                }
                let position = b.position.max(self.position);
                Self { position, size: b.end().min(self.end()) - position }
            }
            /// The smallest rectangle around both.
            pub fn merge(self, b: Self) -> Self {
                let position = b.position.min(self.position);
                Self { position, size: b.end().max(self.end()) - position }
            }
            /// The smallest rectangle around this one and a point.
            pub fn expand(self, to: $vector) -> Self {
                let position = to.min(self.position);
                Self { position, size: to.max(self.end()) - position }
            }
            fn grow_corners(self, near: $vector, far: $vector) -> Self {
                Self { position: self.position - near, size: self.size + (near + far) }
            }
            /// The same area with a size that is not negative.
            pub fn abs(self) -> Self {
                Self { position: self.position + self.size.$minimum($zero), size: self.size.abs() }
            }
        }
    };
}
rectangle!(Rect2, Vec2, 0.0, minf);
rectangle!(Rect2i, Vec2i, 0, mini);

impl Rect2 {
    pub fn get_center(self) -> Vec2 {
        self.position + self.size.scale(0.5)
    }
    pub fn get_area(self) -> f64 {
        (self.size.x * self.size.y) as f64
    }
    /// GDScript's `intersects(b, true)`: touching edges count.
    pub fn intersects_or_touches(self, b: Self) -> bool {
        let (end, b_end) = (self.end(), b.end());
        !(self.position.x > b_end.x || end.x < b.position.x || self.position.y > b_end.y || end.y < b.position.y)
    }
    /// Larger by `amount` on every side.
    pub fn grow(self, amount: f64) -> Self {
        self.grow_individual(amount, amount, amount, amount)
    }
    pub fn grow_individual(self, left: f64, top: f64, right: f64, bottom: f64) -> Self {
        self.grow_corners(super::vec2(left, top), super::vec2(right, bottom))
    }
    pub fn grow_side(self, side: Side, amount: f64) -> Self {
        let on = |s| if side == s { amount } else { 0.0 };
        self.grow_individual(on(Side::Left), on(Side::Top), on(Side::Right), on(Side::Bottom))
    }
    /// The corner furthest in a direction.
    pub fn get_support(self, direction: Vec2) -> Vec2 {
        let reach = |along: f32, position: f32, size: f32| {
            if along > 0.0 { position + size } else { position }
        };
        Vec2::new(reach(direction.x, self.position.x, self.size.x), reach(direction.y, self.position.y, self.size.y))
    }
    pub fn is_equal_approx(self, o: Self) -> bool {
        self.position.is_equal_approx(o.position) && self.size.is_equal_approx(o.size)
    }
    pub fn is_finite(self) -> bool {
        self.position.is_finite() && self.size.is_finite()
    }
}

impl Rect2i {
    /// Rounded toward the position for an odd size.
    pub fn get_center(self) -> Vec2i {
        self.position + self.size / 2
    }
    pub fn get_area(self) -> i64 {
        self.size.x.wrapping_mul(self.size.y) as i64
    }
    /// Larger by `amount` on every side.
    pub fn grow(self, amount: i32) -> Self {
        self.grow_individual(amount, amount, amount, amount)
    }
    pub fn grow_individual(self, left: i32, top: i32, right: i32, bottom: i32) -> Self {
        self.grow_corners(Vec2i::new(left, top), Vec2i::new(right, bottom))
    }
    pub fn grow_side(self, side: Side, amount: i32) -> Self {
        let on = |s| if side == s { amount } else { 0 };
        self.grow_individual(on(Side::Left), on(Side::Top), on(Side::Right), on(Side::Bottom))
    }
}

impl From<Rect2i> for Rect2 {
    fn from(r: Rect2i) -> Self {
        Self { position: r.position.into(), size: r.size.into() }
    }
}
impl From<Rect2> for Rect2i {
    fn from(r: Rect2) -> Self {
        Self { position: r.position.into(), size: r.size.into() }
    }
}
