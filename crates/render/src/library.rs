//! Materials for the shaders that the engine brings along, and simple meshes.
//!
//! No shader folder needs these files. A game with a file of the same name draws with its own.
use crate::{Mesh, Surface, Texture, params};
use agentengine_core::{Color, Result, Vec2, Vec3, Vec4};

params! {
    /// Metal and roughness, for `Mesh`, `MultiMesh` and `Assembly`.
    pub struct Standard("standard") {
        albedo: Color = Color::WHITE,
        emission: Color = Color::BLACK,
        emission_energy: f32 = 1.,
        metallic: f32 = 0.,
        metallic_specular: f32 = 0.5,
        roughness: f32 = 1.,
        normal_scale: f32 = 1.,
        /// Multiply the colors of the vertices and of the instance.
        vertex_color: bool = false,
        normal_enabled: bool = false,
        albedo_texture: Texture = white,
        normal_texture: Texture = white,
    }
}
params! {
    /// Blended over what is behind, by the alpha of `albedo`.
    pub struct Glass("standard_glass") {
        albedo: Color = Color::new(1., 1., 1., 0.3),
        roughness: f32 = 0.1,
        unshaded: bool = false,
    }
}
params! {
    /// One color that no light changes.
    pub struct Unshaded("standard_unshaded") {
        albedo: Color = Color::WHITE,
    }
}
params! {
    /// For `Environment::sky`.
    pub struct GradientSky("gradient_sky") {
        top: Color = Color::new(0.18, 0.36, 0.68, 1.),
        horizon: Color = Color::new(0.68, 0.79, 0.9, 1.),
        ground: Color = Color::new(0.24, 0.23, 0.22, 1.),
        sun_color: Color = Color::new(1., 0.93, 0.8, 1.),
        /// Points to the sun, like +Z of `Directional::pose`.
        sun: Vec3 = Vec3::UP,
        /// Of the disc, in radians.
        sun_radius: f32 = 0.03,
    }
}
params! {
    /// The background of a view that has air and no sky.
    pub struct EmptySky("empty_sky") {}
}
params! {
    /// For `Environment::lens`. The defaults change nothing.
    pub struct Grade("grade") {
        exposure: f32 = 0.,
        contrast: f32 = 1.,
        saturation: f32 = 1.,
        vignette: f32 = 0.,
        glow: f32 = 0.,
        /// The brightness from which something glows.
        threshold: f32 = 0.8,
        /// Dark places are multiplied with this, and bright ones with the other. White changes nothing.
        dark: Color = Color::WHITE,
        bright: Color = Color::WHITE,
        /// Light around what is as bright as can be, also if it is small. It needs [`crate::Environment::halo`].
        halo: f32 = 0.,
        /// Which part of a larger picture this one is, see [`crate::Projection::part`]: where it begins and how large
        /// it is, from 0 to 1.
        part: Vec4 = Vec4::new(0., 0., 1., 1.),
        /// The grain of film. This and `lut` need [`crate::Range::Scene`].
        grain: f32 = 0.,
        /// Which grain, a whole number. The same has the same.
        tick: f32 = 0.,
        /// A table of colors, 3D and as many along each side as `lut_size` says. It takes the finished color, sRGB from 0
        /// to 1 or what [`crate::Tone::Log`] makes, and gives sRGB. Red runs along the first side.
        lut: Texture = white,
        lut_size: f32 = 0.,
    }
}

/// A flat square around the origin that faces up.
pub fn plane(size: Vec2) -> Result<Mesh> {
    let (x, z) = (size.x / 2., size.y / 2.);
    let mut surface = Surface::default();
    face(&mut surface, [Vec3::new(-x, 0., z), Vec3::new(x, 0., z), Vec3::new(x, 0., -z), Vec3::new(-x, 0., -z)]);
    Mesh::single(surface)
}

/// A box around the origin.
pub fn cuboid(size: Vec3) -> Result<Mesh> {
    let mut surface = Surface::default();
    for (right, up) in [
        (Vec3::RIGHT, Vec3::UP),
        (-Vec3::RIGHT, Vec3::UP),
        (Vec3::new(0., 0., 1.), Vec3::UP),
        (Vec3::new(0., 0., -1.), Vec3::UP),
        (Vec3::RIGHT, Vec3::new(0., 0., 1.)),
        (Vec3::RIGHT, Vec3::new(0., 0., -1.)),
    ] {
        let out = right.cross(up);
        face(&mut surface, [-right - up, right - up, right + up, up - right].map(|corner| (corner + out) * size * 0.5));
    }
    Mesh::single(surface)
}

/// A ball around the origin with this many rings from pole to pole.
pub fn sphere(radius: f32, rings: u32) -> Result<Mesh> {
    let (rings, sectors) = (rings.clamp(3, 256), 2 * rings.clamp(3, 256));
    let mut surface = Surface::default();
    for i in 0..=rings {
        for j in 0..=sectors {
            let uv = Vec2::new(j as f32 / sectors as f32, i as f32 / rings as f32);
            let (around, down) = (uv.x * std::f32::consts::TAU, uv.y * std::f32::consts::PI);
            let normal = Vec3::new(around.sin() * down.sin(), down.cos(), around.cos() * down.sin());
            surface.positions.push(normal * f64::from(radius));
            surface.normals.push(normal);
            surface.uv.push(uv);
        }
    }
    for i in 0..rings {
        for j in 0..sectors {
            let a = i * (sectors + 1) + j;
            let b = a + sectors + 1;
            surface.indices.extend([a, b + 1, b, a, a + 1, b + 1]);
        }
    }
    Mesh::single(surface)
}

/// Four corners against the clock, seen from the front.
fn face(surface: &mut Surface, corners: [Vec3; 4]) {
    let first = surface.positions.len() as u32;
    let normal = (corners[1] - corners[0]).cross(corners[3] - corners[0]).normalized();
    surface.positions.extend(corners);
    surface.normals.extend([normal; 4]);
    surface.uv.extend([Vec2::new(0., 1.), Vec2::new(1., 1.), Vec2::new(1., 0.), Vec2::ZERO]);
    // The renderer takes the clockwise side of a triangle as its front.
    surface.indices.extend([0, 2, 1, 0, 3, 2].map(|i| first + i));
}
