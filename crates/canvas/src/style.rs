//! StyleBoxFlat uses concentric contours. The border and fill have separate
//! fringes, so transparent panels must preserve their drawing order.
use super::{
    geometry::{corners, fade},
    *,
};

fn grow(r: Rect2, [l, t, right, b]: [f32; 4]) -> Rect2 {
    Rect2 { position: r.position - Vec2::new(l, t), size: r.size + Vec2::new(l + right, t + b) }
}
fn fit(v: &mut [f32; 4], raw: [f32; 4], a: usize, b: usize, extent: f32, lo: f32, hi: f32) {
    let scale = (extent / (raw[a] + raw[b])).min(1.);
    v[a] = v[a].min(raw[a] * scale).min(extent - hi);
    v[b] = v[b].min(raw[b] * scale).min(extent - lo);
}
struct Shape {
    bounds: Rect2,
    radii: [f32; 4],
    detail: usize,
}
struct Corner {
    center: Vec2,
    radius: Vec2,
}
impl Shape {
    fn contour(&self, r: Rect2) -> [Corner; 4] {
        let diff = r.position - self.bounds.position;
        let end = self.bounds.size - r.size - diff;
        let inset = [diff.x, diff.y, end.x, end.y];
        let mut radii: [Vec2; 4] =
            std::array::from_fn(|i| Vec2::splat((self.radii[i] - inset[i].min(inset[(i + 1) % 4])).max(0.)));
        // Distribute any overflow between opposing borders, then hand a corner's
        // unused share to its neighbour. Asymmetric borders can produce ellipses.
        for (axis, a, b) in [(0, 0, 1), (0, 3, 2), (1, 0, 3), (1, 1, 2)] {
            let total = inset[axis] + inset[axis + 2];
            let overflow = radii[a][axis] + radii[b][axis] - r.size[axis];
            if total > 0. && overflow > 0. {
                let left = radii[a][axis] - overflow * inset[axis] / total;
                let right = radii[b][axis] - overflow * inset[axis + 2] / total;
                radii[a][axis] = (left + right.min(0.)).max(0.);
                radii[b][axis] = (right + left.min(0.)).max(0.);
            }
        }
        let p = corners(r);
        std::array::from_fn(|i| {
            let sign = [Vec2::ONE, Vec2::new(-1., 1.), -Vec2::ONE, Vec2::new(1., -1.)][i];
            Corner { center: p[i] + sign * radii[i], radius: radii[i] }
        })
    }
    fn layer(&self, g: &mut Geometry, inner: Rect2, c: Color, outer: Option<(Rect2, Color)>) {
        let inside = self.contour(inner);
        let outside = outer.map(|(r, color)| (self.contour(r), color));
        let start = g.vertices.len() as u32;
        for i in 0..4 {
            for j in 0..=self.detail {
                let angle = ((i as f64 + j as f64 / self.detail as f64) * std::f32::consts::FRAC_PI_2 as f64
                    + std::f64::consts::PI) as f32;
                let (sin, cos) = agentengine_core::math::real::sincosf(angle);
                let dir = Vec2::new(cos, sin);
                g.vertex(inside[i].center + inside[i].radius * dir, Vec2::ZERO, c);
                if let Some((ref out, tint)) = outside {
                    g.vertex(out[i].center + out[i].radius * dir, Vec2::ZERO, tint)
                }
            }
        }
        let n = g.vertices.len() as u32 - start;
        if outer.is_some() {
            for i in 0..n {
                g.indices.extend([start + i, start + (i + 2) % n, start + (i + 1) % n])
            }
        } else {
            for i in 0..n / 2 - 1 {
                let a = start + i;
                let b = start + n - 1 - i;
                g.indices.extend([a, b - 1, a + 1, a, b, b - 1])
            }
        }
    }
}
impl Geometry {
    pub(super) fn style(&mut self, s: StyleBox, r: Rect2, scale: f32) {
        let (w, h) = (r.size.x, r.size.y);
        if w <= 0. || h <= 0. {
            return;
        }
        let mut b = s.border_width;
        fit(&mut b, s.border_width, 0, 2, w, 0., 0.);
        fit(&mut b, s.border_width, 1, 3, h, 0., 0.);
        let mut radii = s.radius;
        for (a, d) in [(0, 3), (1, 2)] {
            fit(&mut radii, s.radius, a, d, h, b[1], b[3]);
        }
        for (a, d) in [(0, 1), (3, 2)] {
            fit(&mut radii, s.radius, a, d, w, b[0], b[2]);
        }
        let rounded = s.radius.iter().any(|&v| v > 0.);
        let detail = if rounded { s.corner_detail.clamp(1, 20) as usize } else { 1 };
        let aa = if rounded && s.anti_aliased { s.anti_aliasing_size.clamp(0.01, 10.) / scale } else { 0. };
        let half = b.map(|v| if v > 0. { aa * 0.5 } else { 0. });
        let fill_half = b.map(|v| if v > 0. { 0. } else { aa * 0.5 });
        let bounds = grow(r, half.map(|v| -2. * v));
        let shape = Shape { bounds, radii, detail };
        if s.shadow_size > 0. {
            let bounds = Rect2 { position: r.position + s.shadow_offset, ..r };
            let shadow = Shape { bounds, radii, detail };
            shadow.layer(self, bounds, s.shadow, Some((grow(bounds, [s.shadow_size; 4]), fade(s.shadow))));
            shadow.layer(self, bounds, s.shadow, None);
        }
        let inner = grow(r, b.map(|v| -v));
        let fill = grow(inner, fill_half.map(|v| -v));
        shape.layer(self, fill, s.fill, None);
        if fill_half != [0.; 4] {
            shape.layer(self, fill, s.fill, Some((grow(inner, fill_half), fade(s.fill))))
        }
        if b != [0.; 4] {
            let core = grow(inner, half);
            let edge = grow(bounds, half);
            shape.layer(self, core, s.border, Some((edge, s.border)));
            if aa > 0. {
                shape.layer(self, grow(inner, half.map(|v| -v)), s.fill, Some((core, s.border)));
                shape.layer(self, edge, s.border, Some((grow(r, half), fade(s.border))));
            }
        }
    }
}
