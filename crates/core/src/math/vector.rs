//! `Vec2`, `Vec3`, `Vec4` and their integer versions.
use super::real;
use super::scalar::{self, single};
use std::ops::{Add, AddAssign, Div, DivAssign, Index, IndexMut, Mul, MulAssign, Neg, Rem, RemAssign, Sub, SubAssign};

/// Storage, constructors, accessors and the operators that all `f32` types share.
macro_rules! float_storage {
    ($(#[$meta:meta])* $name:ident, $make:ident, $n:literal, $($f:ident $i:literal),+) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize)]
        #[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
        #[repr(C)]
        pub struct $name { $(pub $f: f32),+ }

        #[inline]
        pub const fn $make($($f: f64),+) -> $name { $name { $($f: $f as f32),+ } }

        impl $name {
            pub const ZERO: Self = Self { $($f: 0.0),+ };
            pub const ONE: Self = Self { $($f: 1.0),+ };
            pub const INF: Self = Self { $($f: f32::INFINITY),+ };
            #[inline]
            pub const fn new($($f: f32),+) -> Self { Self { $($f),+ } }
            #[inline]
            pub const fn splat(v: f32) -> Self { Self { $($f: v),+ } }
            #[inline]
            pub const fn to_array(self) -> [f32; $n] { [$(self.$f),+] }
            $(#[inline] pub const fn $f(self) -> f64 { self.$f as f64 })+
            #[inline]
            pub fn is_finite(self) -> bool { $(self.$f.is_finite())&&+ }
            /// Every component equal within the tolerance of `scalar::is_equal_approx`.
            #[inline]
            pub fn is_equal_approx(self, o: Self) -> bool { $(single::is_equal_approx(self.$f, o.$f))&&+ }
            /// Equal, where NaN counts as equal to NaN.
            #[inline]
            pub fn is_same(self, o: Self) -> bool { $(single::is_same(self.$f, o.$f))&&+ }
            #[inline]
            pub(super) fn scale(self, s: f32) -> Self { Self { $($f: self.$f * s),+ } }
        }
        impl From<[f32; $n]> for $name { fn from(a: [f32; $n]) -> Self { Self { $($f: a[$i]),+ } } }
        impl From<$name> for [f32; $n] { fn from(v: $name) -> Self { v.to_array() } }
        impl Index<usize> for $name {
            type Output = f32;
            #[inline]
            fn index(&self, i: usize) -> &f32 { match i { $($i => &self.$f,)+ _ => panic!("axis {i}") } }
        }
        impl IndexMut<usize> for $name {
            #[inline]
            fn index_mut(&mut self, i: usize) -> &mut f32 { match i { $($i => &mut self.$f,)+ _ => panic!("axis {i}") } }
        }
        impl Add for $name { type Output = Self; #[inline] fn add(self, o: Self) -> Self { Self { $($f: self.$f + o.$f),+ } } }
        impl Sub for $name { type Output = Self; #[inline] fn sub(self, o: Self) -> Self { Self { $($f: self.$f - o.$f),+ } } }
        impl Mul<f64> for $name { type Output = Self; #[inline] fn mul(self, s: f64) -> Self { self.scale(s as f32) } }
        impl Mul<$name> for f64 { type Output = $name; #[inline] fn mul(self, v: $name) -> $name { v * self } }
        impl AddAssign for $name { #[inline] fn add_assign(&mut self, o: Self) { *self = *self + o } }
        impl SubAssign for $name { #[inline] fn sub_assign(&mut self, o: Self) { *self = *self - o } }
        impl MulAssign for $name { #[inline] fn mul_assign(&mut self, o: Self) { *self = *self * o } }
        impl MulAssign<f64> for $name { #[inline] fn mul_assign(&mut self, s: f64) { *self = *self * s } }
        impl DivAssign<f64> for $name { #[inline] fn div_assign(&mut self, s: f64) { *self = *self / s } }
    };
}
/// Multiplication, division and `lerp` by component. Quaternions have their own.
macro_rules! componentwise {
    ($name:ident, $($f:ident),+) => {
        impl $name {
            #[inline]
            pub fn lerp(self, to: Self, weight: f64) -> Self {
                Self { $($f: single::lerp(self.$f, to.$f, weight as f32)),+ }
            }
            /// Unlike `Ord::clamp`, accepts `min > max` and then prefers `min`.
            #[inline]
            pub fn clamp(self, min: Self, max: Self) -> Self {
                Self { $($f: single::clampf(self.$f, min.$f, max.$f)),+ }
            }
        }
        impl Mul for $name { type Output = Self; #[inline] fn mul(self, o: Self) -> Self { Self { $($f: self.$f * o.$f),+ } } }
        impl Div for $name { type Output = Self; #[inline] fn div(self, o: Self) -> Self { Self { $($f: self.$f / o.$f),+ } } }
        impl Div<f64> for $name { type Output = Self; #[inline] fn div(self, s: f64) -> Self { let s = s as f32; Self { $($f: self.$f / s),+ } } }
        impl DivAssign for $name { #[inline] fn div_assign(&mut self, o: Self) { *self = *self / o } }
    };
}
/// `-v`. Negating a colour means something else in the reference.
macro_rules! negate {
    ($name:ident, $($f:ident),+) => {
        impl Neg for $name { type Output = Self; #[inline] fn neg(self) -> Self { Self { $($f: -self.$f),+ } } }
    };
}
/// Dot product and lengths. The sum runs from the first component to the last.
macro_rules! lengths {
    ($name:ident, $first:ident $(, $f:ident)+) => {
        impl $name {
            #[inline]
            pub(super) fn dot_single(self, o: Self) -> f32 { self.$first * o.$first $(+ self.$f * o.$f)+ }
            #[inline]
            pub(super) fn length_single(self) -> f32 { self.dot_single(self).sqrt() }
            #[inline]
            pub fn dot(self, o: Self) -> f64 { self.dot_single(o) as f64 }
            #[inline]
            pub fn length(self) -> f64 { self.length_single() as f64 }
            #[inline]
            pub fn length_squared(self) -> f64 { self.dot(self) }
            /// The squared length is within 0.001 of 1.
            #[inline]
            pub fn is_normalized(self) -> bool {
                single::is_equal_approx_within(self.dot_single(self), 1.0, $crate::math::scalar::UNIT_EPSILON as f32)
            }
        }
    };
}
pub(super) use {componentwise, float_storage, lengths, negate};

macro_rules! float_vector {
    ($name:ident, $make:ident, $n:literal, $($f:ident $i:literal),+) => {
        float_storage!(#[derive(Default)] $name, $make, $n, $($f $i),+);
        componentwise!($name, $($f),+);
        negate!($name, $($f),+);
        lengths!($name, $($f),+);

        impl $name {
            #[inline]
            pub fn is_zero_approx(self) -> bool { $(single::is_zero_approx(self.$f))&&+ }
            #[inline]
            pub fn abs(self) -> Self { Self { $($f: self.$f.abs()),+ } }
            #[inline]
            pub fn sign(self) -> Self { Self { $($f: single::signf(self.$f)),+ } }
            #[inline]
            pub fn floor(self) -> Self { Self { $($f: self.$f.floor()),+ } }
            #[inline]
            pub fn ceil(self) -> Self { Self { $($f: self.$f.ceil()),+ } }
            /// Halves go away from zero.
            #[inline]
            pub fn round(self) -> Self { Self { $($f: self.$f.round()),+ } }
            #[inline]
            pub fn min(self, o: Self) -> Self { Self { $($f: single::minf(self.$f, o.$f)),+ } }
            #[inline]
            pub fn max(self, o: Self) -> Self { Self { $($f: single::maxf(self.$f, o.$f)),+ } }
            #[inline]
            pub fn minf(self, s: f64) -> Self { self.min(Self::splat(s as f32)) }
            #[inline]
            pub fn maxf(self, s: f64) -> Self { self.max(Self::splat(s as f32)) }
            #[inline]
            pub fn clampf(self, min: f64, max: f64) -> Self {
                self.clamp(Self::splat(min as f32), Self::splat(max as f32))
            }
            /// Each component moved to the nearest multiple of `step`; ties go up.
            pub fn snapped(self, step: Self) -> Self { Self { $($f: single::snapped(self.$f, step.$f)),+ } }
            pub fn snappedf(self, step: f64) -> Self { self.snapped(Self::splat(step as f32)) }
            pub fn posmod(self, modulus: f64) -> Self { self.posmodv(Self::splat(modulus as f32)) }
            pub fn posmodv(self, modulus: Self) -> Self { Self { $($f: single::fposmod(self.$f, modulus.$f)),+ } }
            #[inline]
            pub fn distance_to(self, to: Self) -> f64 { (to - self).length() }
            #[inline]
            pub fn distance_squared_to(self, to: Self) -> f64 { (to - self).length_squared() }
            #[inline]
            pub fn direction_to(self, to: Self) -> Self { (to - self).normalized() }
            /// From `self` to `b`, with tangents taken from the neighbours.
            pub fn cubic_interpolate(self, b: Self, pre_a: Self, post_b: Self, weight: f64) -> Self {
                Self { $($f: single::cubic_interpolate(self.$f, b.$f, pre_a.$f, post_b.$f, weight as f32)),+ }
            }
            pub fn cubic_interpolate_in_time(
                self, b: Self, pre_a: Self, post_b: Self, weight: f64, b_t: f64, pre_a_t: f64, post_b_t: f64,
            ) -> Self {
                let (weight, b_t, pre_a_t, post_b_t) = (weight as f32, b_t as f32, pre_a_t as f32, post_b_t as f32);
                Self { $($f: single::cubic_interpolate_in_time(
                    self.$f, b.$f, pre_a.$f, post_b.$f, weight, b_t, pre_a_t, post_b_t,
                )),+ }
            }
        }
        impl std::iter::Sum for $name { fn sum<I: Iterator<Item = Self>>(iter: I) -> Self { iter.fold(Self::ZERO, Add::add) } }
    };
}

/// What `Vec2` and `Vec3` have in common beyond `Vec4`.
macro_rules! spatial {
    ($name:ident, $($f:ident),+) => {
        impl $name {
            pub fn bezier_interpolate(self, control_1: Self, control_2: Self, end: Self, t: f64) -> Self {
                Self { $($f: single::bezier_interpolate(self.$f, control_1.$f, control_2.$f, end.$f, t as f32)),+ }
            }
            pub fn bezier_derivative(self, control_1: Self, control_2: Self, end: Self, t: f64) -> Self {
                Self { $($f: single::bezier_derivative(self.$f, control_1.$f, control_2.$f, end.$f, t as f32)),+ }
            }
            /// The same direction, no longer than `length`.
            pub fn limit_length(self, length: f64) -> Self {
                let (own, length) = (self.length_single(), length as f32);
                if own > 0.0 && length < own { Self { $($f: self.$f / own * length),+ } } else { self }
            }
            pub fn move_toward(self, to: Self, delta: f64) -> Self {
                let delta = delta as f32;
                let way = to - self;
                let length = way.length_single();
                if length <= delta || length < scalar::CMP_EPSILON as f32 {
                    to
                } else {
                    Self { $($f: self.$f + way.$f / length * delta),+ }
                }
            }
            /// The part of the vector along `onto`.
            pub fn project(self, onto: Self) -> Self { onto.scale(self.dot_single(onto) / onto.dot_single(onto)) }
            /// The part of the vector inside the plane with this unit `normal`.
            /// Zero if `normal` is not a unit vector.
            pub fn slide(self, normal: Self) -> Self {
                if normal.is_normalized() { self - normal.scale(self.dot_single(normal)) } else { Self::ZERO }
            }
            /// Mirrored along the line of the unit vector `normal`: the opposite of `bounce`.
            pub fn reflect(self, normal: Self) -> Self {
                if normal.is_normalized() {
                    normal.scale(2.0).scale(self.dot_single(normal)) - self
                } else {
                    Self::ZERO
                }
            }
            /// Thrown back by the plane with this unit `normal`.
            pub fn bounce(self, normal: Self) -> Self { -self.reflect(normal) }
        }
    };
}

/// Integer vectors wrap on overflow and panic on division by zero, where a
/// GDScript function would stop with an error.
macro_rules! int_vector {
    ($name:ident, $make:ident, $float:ident, $n:literal, $($f:ident $i:literal),+) => {
        #[derive(
            Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
        )]
        #[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
        #[repr(C)]
        pub struct $name { $(pub $f: i32),+ }

        #[inline]
        pub const fn $make($($f: i32),+) -> $name { $name { $($f),+ } }

        impl $name {
            pub const ZERO: Self = Self { $($f: 0),+ };
            pub const ONE: Self = Self { $($f: 1),+ };
            pub const MIN: Self = Self { $($f: i32::MIN),+ };
            pub const MAX: Self = Self { $($f: i32::MAX),+ };
            #[inline]
            pub const fn new($($f: i32),+) -> Self { Self { $($f),+ } }
            #[inline]
            pub const fn splat(v: i32) -> Self { Self { $($f: v),+ } }
            #[inline]
            pub const fn to_array(self) -> [i32; $n] { [$(self.$f),+] }
            $(#[inline] pub const fn $f(self) -> i64 { self.$f as i64 })+
            #[inline]
            pub fn length_squared(self) -> i64 { 0i64 $(.wrapping_add(self.$f() * self.$f()))+ }
            /// Computed in `f64`, unlike the length of a float vector. The sum counts as
            /// unsigned, which leaves room for the largest vectors.
            #[inline]
            pub fn length(self) -> f64 { (self.length_squared() as u64 as f64).sqrt() }
            #[inline]
            pub fn abs(self) -> Self { Self { $($f: self.$f.wrapping_abs()),+ } }
            #[inline]
            pub fn sign(self) -> Self { Self { $($f: self.$f.signum()),+ } }
            #[inline]
            pub fn min(self, o: Self) -> Self { Self { $($f: self.$f.min(o.$f)),+ } }
            #[inline]
            pub fn max(self, o: Self) -> Self { Self { $($f: self.$f.max(o.$f)),+ } }
            #[inline]
            pub fn mini(self, s: i32) -> Self { self.min(Self::splat(s)) }
            #[inline]
            pub fn maxi(self, s: i32) -> Self { self.max(Self::splat(s)) }
            /// Unlike `Ord::clamp`, works by component, accepts `min > max` and then prefers `min`.
            #[inline]
            pub fn clamp(self, min: Self, max: Self) -> Self {
                Self { $($f: scalar::clampi(self.$f(), min.$f(), max.$f()) as i32),+ }
            }
            #[inline]
            pub fn clampi(self, min: i32, max: i32) -> Self { self.clamp(Self::splat(min), Self::splat(max)) }
            /// Each component moved to the nearest multiple of `step`; ties go up.
            pub fn snapped(self, step: Self) -> Self {
                Self { $($f: scalar::snapped(self.$f as f64, step.$f as f64) as i32),+ }
            }
            pub fn snappedi(self, step: i32) -> Self { self.snapped(Self::splat(step)) }
        }
        impl From<[i32; $n]> for $name { fn from(a: [i32; $n]) -> Self { Self { $($f: a[$i]),+ } } }
        impl From<$name> for [i32; $n] { fn from(v: $name) -> Self { v.to_array() } }
        impl From<$name> for $float { #[inline] fn from(v: $name) -> Self { Self { $($f: v.$f as f32),+ } } }
        /// Rounds toward zero, like `Vector3i(v)`. Out-of-range values saturate and NaN is 0.
        impl From<$float> for $name { #[inline] fn from(v: $float) -> Self { Self { $($f: v.$f as i32),+ } } }
        impl Index<usize> for $name {
            type Output = i32;
            #[inline]
            fn index(&self, i: usize) -> &i32 { match i { $($i => &self.$f,)+ _ => panic!("axis {i}") } }
        }
        impl IndexMut<usize> for $name {
            #[inline]
            fn index_mut(&mut self, i: usize) -> &mut i32 { match i { $($i => &mut self.$f,)+ _ => panic!("axis {i}") } }
        }
        impl Add for $name { type Output = Self; #[inline] fn add(self, o: Self) -> Self { Self { $($f: self.$f.wrapping_add(o.$f)),+ } } }
        impl Sub for $name { type Output = Self; #[inline] fn sub(self, o: Self) -> Self { Self { $($f: self.$f.wrapping_sub(o.$f)),+ } } }
        impl Mul for $name { type Output = Self; #[inline] fn mul(self, o: Self) -> Self { Self { $($f: self.$f.wrapping_mul(o.$f)),+ } } }
        impl Div for $name { type Output = Self; #[inline] fn div(self, o: Self) -> Self { Self { $($f: self.$f.wrapping_div(o.$f)),+ } } }
        impl Rem for $name { type Output = Self; #[inline] fn rem(self, o: Self) -> Self { Self { $($f: self.$f.wrapping_rem(o.$f)),+ } } }
        impl Mul<i32> for $name { type Output = Self; #[inline] fn mul(self, s: i32) -> Self { self * Self::splat(s) } }
        impl Div<i32> for $name { type Output = Self; #[inline] fn div(self, s: i32) -> Self { self / Self::splat(s) } }
        impl Rem<i32> for $name { type Output = Self; #[inline] fn rem(self, s: i32) -> Self { self % Self::splat(s) } }
        /// An integer vector times or divided by a float is a float vector.
        impl Mul<f64> for $name { type Output = $float; #[inline] fn mul(self, s: f64) -> $float { $float::from(self) * s } }
        impl Div<f64> for $name { type Output = $float; #[inline] fn div(self, s: f64) -> $float { $float::from(self) / s } }
        impl Mul<$name> for i32 { type Output = $name; #[inline] fn mul(self, v: $name) -> $name { v * self } }
        impl Mul<$name> for f64 { type Output = $float; #[inline] fn mul(self, v: $name) -> $float { v * self } }
        impl Neg for $name { type Output = Self; #[inline] fn neg(self) -> Self { Self { $($f: self.$f.wrapping_neg()),+ } } }
        impl AddAssign for $name { #[inline] fn add_assign(&mut self, o: Self) { *self = *self + o } }
        impl SubAssign for $name { #[inline] fn sub_assign(&mut self, o: Self) { *self = *self - o } }
        impl MulAssign for $name { #[inline] fn mul_assign(&mut self, o: Self) { *self = *self * o } }
        impl MulAssign<i32> for $name { #[inline] fn mul_assign(&mut self, s: i32) { *self = *self * s } }
        impl DivAssign<i32> for $name { #[inline] fn div_assign(&mut self, s: i32) { *self = *self / s } }
        impl RemAssign<i32> for $name { #[inline] fn rem_assign(&mut self, s: i32) { *self = *self % s } }
        impl std::iter::Sum for $name { fn sum<I: Iterator<Item = Self>>(iter: I) -> Self { iter.fold(Self::ZERO, Add::add) } }
    };
}

float_vector!(Vec2, vec2, 2, x 0, y 1);
float_vector!(Vec3, vec3, 3, x 0, y 1, z 2);
float_vector!(Vec4, vec4, 4, x 0, y 1, z 2, w 3);
spatial!(Vec2, x, y);
spatial!(Vec3, x, y, z);
int_vector!(Vec2i, vec2i, Vec2, 2, x 0, y 1);
int_vector!(Vec3i, vec3i, Vec3, 3, x 0, y 1, z 2);
int_vector!(Vec4i, vec4i, Vec4, 4, x 0, y 1, z 2, w 3);

/// The difference wraps at 32 bits, which 3D and 4D vectors avoid. The reference has the same split.
impl Vec2i {
    #[inline]
    pub fn distance_to(self, to: Self) -> f64 {
        (to - self).length()
    }
    #[inline]
    pub fn distance_squared_to(self, to: Self) -> i64 {
        (to - self).length_squared()
    }
}
macro_rules! wide_distance {
    ($name:ident, $($f:ident),+) => {
        impl $name {
            #[inline]
            pub fn distance_to(self, to: Self) -> f64 { (self.distance_squared_to(to) as u64 as f64).sqrt() }
            /// The difference does not wrap at 32 bits, unlike in 2D.
            #[inline]
            pub fn distance_squared_to(self, to: Self) -> i64 {
                0i64 $(.wrapping_add((to.$f() - self.$f()).wrapping_mul(to.$f() - self.$f())))+
            }
        }
    };
}
wide_distance!(Vec3i, x, y, z);
wide_distance!(Vec4i, x, y, z, w);

/// The index of the smallest and the largest component. Which one wins a tie
/// depends on the number of components, as in the reference.
macro_rules! axis_index {
    ($n:literal: $($name:ident)+ => $min:expr, $max:expr) => {$(
        impl $name {
            pub fn min_axis_index(self) -> usize { $min(self.to_array()) }
            pub fn max_axis_index(self) -> usize { $max(self.to_array()) }
        }
    )+};
}
axis_index!(2: Vec2 Vec2i => |[x, y]: [_; 2]| if x < y { 0 } else { 1 }, |[x, y]: [_; 2]| if x < y { 1 } else { 0 });
axis_index!(3: Vec3 Vec3i => least_of_3, greatest_of_3);
axis_index!(4: Vec4 Vec4i => least_of_4, greatest_of_4);

fn least_of_3<T: PartialOrd>([x, y, z]: [T; 3]) -> usize {
    if x < y {
        if x < z { 0 } else { 2 }
    } else if y < z {
        1
    } else {
        2
    }
}
fn greatest_of_3<T: PartialOrd>([x, y, z]: [T; 3]) -> usize {
    if x < y {
        if y < z { 2 } else { 1 }
    } else if x < z {
        2
    } else {
        0
    }
}
fn least_of_4<T: PartialOrd>(v: [T; 4]) -> usize {
    (1..4).fold(0, |best, i| if v[i] <= v[best] { i } else { best })
}
fn greatest_of_4<T: PartialOrd>(v: [T; 4]) -> usize {
    (1..4).fold(0, |best, i| if v[i] > v[best] { i } else { best })
}

/// In 2D, y points down.
impl Vec2 {
    pub const UP: Self = Self::new(0.0, -1.0);
    pub const DOWN: Self = Self::new(0.0, 1.0);
    pub const LEFT: Self = Self::new(-1.0, 0.0);
    pub const RIGHT: Self = Self::new(1.0, 0.0);

    /// A vector too short to have a squared length stays as it is, unlike in 3D.
    pub fn normalized(self) -> Self {
        let squared = self.dot_single(self);
        if squared == 0.0 {
            return self;
        }
        let length = squared.sqrt();
        Self::new(self.x / length, self.y / length)
    }
    /// The unit vector at this angle from +x.
    pub fn from_angle(angle: f64) -> Self {
        let (sine, cosine) = real::sincosf(angle as f32);
        Self::new(cosine, sine)
    }
    pub(super) fn angle_single(self) -> f32 {
        real::atan2f(self.y, self.x)
    }
    pub fn angle(self) -> f64 {
        self.angle_single() as f64
    }
    fn angle_to_single(self, to: Self) -> f32 {
        real::atan2f(self.cross_single(to), self.dot_single(to))
    }
    pub fn angle_to(self, to: Self) -> f64 {
        self.angle_to_single(to) as f64
    }
    /// The angle of the line from `self` to `to`.
    pub fn angle_to_point(self, to: Self) -> f64 {
        (to - self).angle()
    }
    #[inline]
    fn cross_single(self, o: Self) -> f32 {
        self.x * o.y - self.y * o.x
    }
    #[inline]
    pub fn cross(self, o: Self) -> f64 {
        self.cross_single(o) as f64
    }
    /// A quarter turn counterclockwise on the screen.
    #[inline]
    pub fn orthogonal(self) -> Self {
        Self::new(self.y, -self.x)
    }
    #[inline]
    pub fn aspect(self) -> f64 {
        (self.x / self.y) as f64
    }
    pub(super) fn rotated_single(self, angle: f32) -> Self {
        let (sine, cosine) = real::sincosf(angle);
        Self::new(self.x * cosine - self.y * sine, self.x * sine + self.y * cosine)
    }
    pub fn rotated(self, angle: f64) -> Self {
        self.rotated_single(angle as f32)
    }
    /// Turns and stretches at a constant rate. Falls back to `lerp` for a zero vector.
    pub fn slerp(self, to: Self, weight: f64) -> Self {
        let (from_squared, to_squared) = (self.dot_single(self), to.dot_single(to));
        if from_squared == 0.0 || to_squared == 0.0 {
            return self.lerp(to, weight);
        }
        let weight = weight as f32;
        let from_length = from_squared.sqrt();
        let length = single::lerp(from_length, to_squared.sqrt(), weight);
        self.rotated_single(self.angle_to_single(to) * weight).scale(length / from_length)
    }
}

impl Vec2i {
    pub const UP: Self = Self::new(0, -1);
    pub const DOWN: Self = Self::new(0, 1);
    pub const LEFT: Self = Self::new(-1, 0);
    pub const RIGHT: Self = Self::new(1, 0);

    #[inline]
    pub fn aspect(self) -> f64 {
        Vec2::from(self).aspect()
    }
}

impl Vec3 {
    pub const UP: Self = Self::new(0.0, 1.0, 0.0);
    pub const DOWN: Self = Self::new(0.0, -1.0, 0.0);
    pub const LEFT: Self = Self::new(-1.0, 0.0, 0.0);
    pub const RIGHT: Self = Self::new(1.0, 0.0, 0.0);
    pub const FORWARD: Self = Self::new(0.0, 0.0, -1.0);
    pub const BACK: Self = Self::new(0.0, 0.0, 1.0);

    /// Zero for a vector too short to have a squared length.
    pub fn normalized(self) -> Self {
        let squared = self.dot_single(self);
        if squared == 0.0 {
            return Self::ZERO;
        }
        let length = squared.sqrt();
        Self::new(self.x / length, self.y / length, self.z / length)
    }
    /// One divided by each component.
    pub fn inverse(self) -> Self {
        Self::ONE / self
    }
    #[inline]
    pub fn cross(self, o: Self) -> Self {
        Self::new((self.y * o.z) - (self.z * o.y), (self.z * o.x) - (self.x * o.z), (self.x * o.y) - (self.y * o.x))
    }
    fn angle_to_single(self, to: Self) -> f32 {
        real::atan2f(self.cross(to).length_single(), self.dot_single(to))
    }
    pub fn angle_to(self, to: Self) -> f64 {
        self.angle_to_single(to) as f64
    }
    /// Positive when the turn is counterclockwise seen from the tip of `axis`.
    pub fn signed_angle_to(self, to: Self, axis: Self) -> f64 {
        let angle = self.angle_to(to);
        if self.cross(to).dot_single(axis) < 0.0 { -angle } else { angle }
    }
    /// Unchanged if `axis` is not a unit vector.
    pub fn rotated(self, axis: Self, angle: f64) -> Self {
        super::Basis::from_axis_angle(axis, angle) * self
    }
    /// Turns and stretches at a constant rate. Falls back to `lerp` for zero and parallel vectors.
    pub fn slerp(self, to: Self, weight: f64) -> Self {
        let (from_squared, to_squared) = (self.dot_single(self), to.dot_single(to));
        let axis = self.cross(to);
        let axis_squared = axis.dot_single(axis);
        if from_squared == 0.0 || to_squared == 0.0 || axis_squared == 0.0 {
            return self.lerp(to, weight);
        }
        let axis_length = axis_squared.sqrt();
        let axis = Self::new(axis.x / axis_length, axis.y / axis_length, axis.z / axis_length);
        let weight = weight as f32;
        let from_length = from_squared.sqrt();
        let length = single::lerp(from_length, to_squared.sqrt(), weight);
        let angle = self.angle_to_single(to) * weight;
        self.rotated(axis, angle as f64).scale(length / from_length)
    }
    /// A unit vector at a right angle to this one. Zero for a zero vector.
    pub fn get_any_perpendicular(self) -> Self {
        if self.is_zero_approx() {
            return Self::ZERO;
        }
        let a = self.abs();
        self.cross(if a.x <= a.y && a.x <= a.z { Self::RIGHT } else { Self::UP }).normalized()
    }
    /// The matrix `self * with^T`.
    pub fn outer(self, with: Self) -> super::Basis {
        super::Basis { rows: [with.scale(self.x), with.scale(self.y), with.scale(self.z)] }
    }
    /// A unit vector packed into two numbers from 0 to 1.
    pub fn octahedron_encode(self) -> Vec2 {
        let sum = self.x.abs() + self.y.abs() + self.z.abs();
        let n = Self::new(self.x / sum, self.y / sum, self.z / sum);
        let side = |v: f32| if v >= 0.0 { 1.0 } else { -1.0 };
        let (x, y) =
            if n.z >= 0.0 { (n.x, n.y) } else { ((1.0 - n.y.abs()) * side(n.x), (1.0 - n.x.abs()) * side(n.y)) };
        Vec2::new(x * 0.5 + 0.5, y * 0.5 + 0.5)
    }
    pub fn octahedron_decode(packed: Vec2) -> Self {
        let (x, y) = (packed.x * 2.0 - 1.0, packed.y * 2.0 - 1.0);
        let z = 1.0 - x.abs() - y.abs();
        let t = single::clampf(-z, 0.0, 1.0);
        let fold = |v: f32| v + if v >= 0.0 { -t } else { t };
        Self::new(fold(x), fold(y), z).normalized()
    }
}

impl Vec3i {
    pub const UP: Self = Self::new(0, 1, 0);
    pub const DOWN: Self = Self::new(0, -1, 0);
    pub const LEFT: Self = Self::new(-1, 0, 0);
    pub const RIGHT: Self = Self::new(1, 0, 0);
    pub const FORWARD: Self = Self::new(0, 0, -1);
    pub const BACK: Self = Self::new(0, 0, 1);
}

impl Vec4 {
    /// Zero for a vector too short to have a squared length.
    pub fn normalized(self) -> Self {
        let squared = self.dot_single(self);
        if squared == 0.0 { Self::ZERO } else { self / squared.sqrt() as f64 }
    }
    /// One divided by each component.
    pub fn inverse(self) -> Self {
        Self::ONE / self
    }
}
