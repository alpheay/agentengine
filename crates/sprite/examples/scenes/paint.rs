//! Small helpers to paint images in code.
use agentengine_core::{Color, Vec2};
use agentengine_reflect::Component;
use agentengine_world::{Entity, Transform2, World};

pub fn hex(color: &str) -> Color {
    Color::html(color)
}
pub fn mix(a: Color, b: Color, weight: f32) -> Color {
    let mix = |a: f32, b: f32| a + (b - a) * weight.clamp(0., 1.);
    Color::new(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b), mix(a.a, b.a))
}
/// Darker below 1, brighter above.
pub fn lit(color: Color, by: f32) -> Color {
    Color::new((color.r * by).min(1.), (color.g * by).min(1.), (color.b * by).min(1.), color.a)
}
/// Always the same value from 0 to 1 for a pixel.
pub fn grain(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    ((h ^ (h >> 15)) >> 8) as f32 / 16_777_216.
}
/// Soft hills of this length, from 0 to 1.
pub fn hills(x: f32, y: f32, length: f32) -> f32 {
    let (x, y) = (x / length, y / length);
    let (x0, y0) = (x.floor(), y.floor());
    let smooth = |t: f32| t * t * (3. - 2. * t);
    let (fx, fy) = (smooth(x - x0), smooth(y - y0));
    let at = |dx: i32, dy: i32| grain(x0 as i32 + dx, y0 as i32 + dy);
    let row = |dy| at(0, dy) + (at(1, dy) - at(0, dy)) * fx;
    row(0) + (row(1) - row(0)) * fy
}
/// An entity with a name, a place and one component.
pub fn put(world: &mut World, name: &str, x: f32, y: f32, shown: impl Component) -> Entity {
    let entity = world.spawn(name);
    world.with(entity, Transform2::at(Vec2::new(x, y))).with(entity, shown);
    entity
}
/// The sums that the 47 tiles of a `Blob` terrain stand for, in order.
pub fn blob() -> Vec<u8> {
    let valid = |sum: &u8| {
        let has = |bit: u8| sum & bit != 0;
        [(2, 1, 4), (8, 4, 16), (32, 16, 64), (128, 64, 1)]
            .iter()
            .all(|(corner, a, b)| !has(*corner) || has(*a) && has(*b))
    };
    (0..=255).filter(valid).collect()
}
