//! Numbers in fewer bits, stored like Godot does: it cuts them off instead of rounding.
use agentengine_core::{Color, Vec2, Vec3};

/// A half float. What is too small for a normal one becomes zero.
pub fn half(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = (bits >> 16) as u16 & 0x8000;
    match bits & 0x7f80_0000 {
        0..=0x3800_0000 => 0,
        0x4780_0000.. => sign | if v.is_nan() { 0x7fff } else { 0x7c00 },
        _ => sign | (((bits & 0x7fff_ffff) - 0x3800_0000) >> 13) as u16,
    }
}

/// A unit vector in the square of an unfolded octahedron.
pub fn normal(n: Vec3) -> [u16; 2] {
    let at = n.octahedron_encode();
    stored(at.x, at.y, |[x, y]| n == decode(x, y))
}

/// The same for a tangent, with the side of the binormal in the half of the second number.
pub fn tangent(t: Vec3, side: f32) -> [u16; 2] {
    let at = t.octahedron_encode();
    // Zero would lose the side.
    let y = at.y.max(1.0 / 32767.0) * 0.5 + 0.5;
    let y = if side >= 0.0 { y } else { 1.0 - y };
    let code = stored(at.x, y, |[x, y]| t == decode(x, (y * 2.0 - 1.0).abs()));
    // Both are the same direction, and Godot knows compressed surfaces by the first.
    if code == [0, u16::MAX] { [u16::MAX; 2] } else { code }
}

/// Cut off, unless the vector is exactly one that was in 16 bits before. Models and dumps
/// come like that, and cutting them again would move them a step.
fn stored(x: f32, y: f32, known: impl Fn([f32; 2]) -> bool) -> [u16; 2] {
    let near = [x, y].map(|v| (v * 65535.0).round() as u16);
    if known(near.map(|v| f32::from(v) / 65535.0)) { near } else { [x, y].map(|v| (v * 65535.0) as u16) }
}

fn decode(x: f32, y: f32) -> Vec3 {
    Vec3::octahedron_decode(Vec2::new(x, y))
}

/// The color of a vertex.
pub fn color(c: Color) -> [u8; 4] {
    c.to_array().map(|v| (f64::from(v) * 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_are_cut_and_not_rounded() {
        assert_eq!([0., 1., -2., 65504.].map(half), [0, 0x3c00, 0xc000, 0x7bff]);
        assert_eq!(half(1. + 1.9 / 1024.), 0x3c01);
        assert_eq!([1e-6, f32::INFINITY, f32::NEG_INFINITY].map(half), [0, 0x7c00, 0xfc00]);
        assert!(half(f32::NAN) & 0x7fff > 0x7c00);
        assert_eq!(color(Color::new(0.999, 1., 0., 0.5)), [254, 255, 0, 127]);
    }

    #[test]
    fn a_direction_that_was_stored_before_stays_the_same() {
        for i in 0..4096 {
            let (a, b) = (i as f32 * 0.37, i as f32 * 0.11);
            let n = Vec3::new(a.cos() * b.sin(), b.cos(), a.sin() * b.sin()).normalized();
            let code = normal(n);
            let back = decode(f32::from(code[0]) / 65535., f32::from(code[1]) / 65535.);
            assert!((back - n).length() < 2e-4, "{n:?} became {back:?}");
            // What came from 16 bits before is not cut again.
            assert!(normal(back).iter().zip(code).all(|(a, b)| a.abs_diff(b) <= 1), "{n:?}");
            assert_eq!([1., -1.].map(|side| tangent(n, side)[1] > 32767), [true, false]);
        }
    }
}
