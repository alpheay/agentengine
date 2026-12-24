use crate::Component;
use agentengine_core::{Basis, Quat, Transform2D, Transform3D, Vec2, Vec3};
use agentengine_reflect::Reflect;

/// Where an entity is, relative to its parent.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Transform {
    /// In metres. Y is up, and -Z is forward.
    #[reflect(live)]
    pub position: Vec3,
    /// A quaternion. Files can also give `[x, y, z]` in degrees.
    #[reflect(live)]
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Self { position: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::ONE }
    }
}

impl Transform {
    pub fn at(position: Vec3) -> Self {
        Self { position, ..Self::default() }
    }
    /// Turned around an axis of its own, on top of what it was: `Transform::at(at).turned(Vec3::UP, 90.)`.
    pub fn turned(mut self, axis: Vec3, degrees: f32) -> Self {
        if !axis.is_zero_approx() {
            self.rotation *= Quat::from_axis_angle(axis.normalized(), f64::from(degrees).to_radians());
        }
        self
    }
    pub fn scaled(mut self, scale: Vec3) -> Self {
        self.scale = scale;
        self
    }
    pub fn matrix(&self) -> Transform3D {
        Transform3D { basis: Basis::from(self.rotation).scaled_local(self.scale), origin: self.position }
    }
    /// Turn so that `forward` looks at a point.
    pub fn look_at(mut self, target: Vec3) -> Self {
        if !(target - self.position).is_zero_approx() {
            self.rotation = Basis::looking_at(target - self.position, Vec3::UP).get_rotation_quaternion();
        }
        self
    }
    pub fn forward(&self) -> Vec3 {
        self.rotation * Vec3::FORWARD
    }
    pub fn right(&self) -> Vec3 {
        self.rotation * Vec3::RIGHT
    }
    pub fn up(&self) -> Vec3 {
        self.rotation * Vec3::UP
    }
    /// Between two steps, for a picture.
    pub fn between(&self, next: &Self, weight: f64) -> Self {
        Self {
            position: self.position.lerp(next.position, weight),
            rotation: self.rotation.slerp(next.rotation, weight),
            scale: self.scale.lerp(next.scale, weight),
        }
    }
}

/// Where an entity of a flat game is, relative to its parent.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
#[component(name = "transform2")]
pub struct Transform2 {
    /// X is right and Y is up, in the units of the game.
    #[reflect(live)]
    pub position: Vec2,
    /// Against the clock.
    #[reflect(live)]
    pub degrees: f32,
    pub scale: Vec2,
}

impl Default for Transform2 {
    fn default() -> Self {
        Self { position: Vec2::ZERO, degrees: 0., scale: Vec2::ONE }
    }
}

impl Transform2 {
    pub fn at(position: Vec2) -> Self {
        Self { position, ..Self::default() }
    }
    pub fn matrix(&self) -> Transform2D {
        let angle = f64::from(self.degrees).to_radians();
        Transform2D::from_rotation_scale_skew(angle, self.scale, 0., self.position)
    }
    /// Between two steps, for a picture. It turns the short way.
    pub fn between(&self, next: &Self, weight: f64) -> Self {
        let turn = (f64::from(next.degrees) - f64::from(self.degrees) + 180.).rem_euclid(360.) - 180.;
        Self {
            position: self.position.lerp(next.position, weight),
            degrees: (f64::from(self.degrees) + turn * weight) as f32,
            scale: self.scale.lerp(next.scale, weight),
        }
    }
}
