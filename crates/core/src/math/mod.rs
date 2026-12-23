//! Vector types and scalar helpers with the storage, rounding and edge cases of
//! the reference game.
//!
//! Components are stored as `f32`. Scalars are `f64`: read a component with
//! `v.x()` to continue in 64-bit, build a vector from 64-bit scalars with
//! `vec3(x, y, z)`. Methods take `f64` scalars and round them to `f32` where the
//! reference does. `dot`, `length` and other scalar results are computed in `f32`
//! and returned as `f64`.
//!
//! Like the reference, a method that requires a unit vector or a rotation returns
//! a neutral value (zero, identity or its input) when it does not get one.
mod aabb;
mod basis;
mod color;
mod color_names;
mod plane;
mod quat;
pub mod real;
mod rect;
pub mod scalar;
mod transform2d;
mod transform3d;
mod vector;

pub use aabb::Aabb;
pub use basis::{Basis, EulerOrder};
pub use color::{Color, color};
pub use plane::{Plane, plane};
pub use quat::{Quat, quat};
pub use rect::{Rect2, Rect2i, Side, rect2, rect2i};
pub use transform2d::Transform2D;
pub use transform3d::Transform3D;
pub use vector::{Vec2, Vec2i, Vec3, Vec3i, Vec4, Vec4i, vec2, vec2i, vec3, vec3i, vec4, vec4i};
