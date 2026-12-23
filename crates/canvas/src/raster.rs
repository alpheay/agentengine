//! Straight-alpha RGBA8 reference raster. Samples at pixel centres and rounds
//! after every blend, just like an unmultisampled canvas render target.
use super::*;
use agentengine_core::{Fault, Result};

#[derive(Clone, Copy)]
pub struct Pixels<'a> {
    pub width: usize,
    pub height: usize,
    pub rgba: &'a [u8],
}
#[derive(Clone, Copy)]
enum Source<'a> {
    White,
    Color(Pixels<'a>),
    Mask(&'a Atlas),
}
impl Source<'_> {
    fn sample(&self, mut uv: Vec2, b: &Batch) -> Color {
        let (w, h) = match self {
            Self::White => return WHITE,
            Self::Color(p) => (p.width, p.height),
            Self::Mask(a) => (a.side, a.side),
        };
        let extent = Vec2::new(w as f32, h as f32);
        if let Some(r) = b.uv_clip {
            for i in 0..2 {
                let half = 0.5 / extent[i];
                uv[i] = uv[i].max(r.position[i] + half).min(r.position[i] + r.size[i] - half)
            }
        }
        let xy = uv * extent - Vec2::splat(0.5);
        let coord = |p: i32, n: usize| {
            if b.tile { p.rem_euclid(n as i32) as usize } else { p.clamp(0, n as i32 - 1) as usize }
        };
        let get = |x, y| {
            let i = coord(y, h) * w + coord(x, w);
            match self {
                Self::White => WHITE,
                Self::Color(p) => {
                    let rgba = &p.rgba[i * 4..];
                    Color::new(rgba[0] as f32, rgba[1] as f32, rgba[2] as f32, rgba[3] as f32) / 255.
                }
                Self::Mask(a) => Color { a: a.pixels[i] as f32 / 255., ..WHITE },
            }
        };
        let x = xy.x.floor() as i32;
        let y = xy.y.floor() as i32;
        let (u, v) = ((xy.x - x as f32) as f64, (xy.y - y as f32) as f64);
        let row = |y| get(x, y) * (1. - u) + get(x + 1, y) * u;
        row(y) * (1. - v) + row(y + 1) * v
    }
}
fn edge(a: Vec2, b: Vec2, p: Vec2) -> f64 {
    (b.x() - a.x()) * (p.y() - a.y()) - (b.y() - a.y()) * (p.x() - a.x())
}
fn top_left(a: Vec2, b: Vec2) -> bool {
    a.y > b.y || a.y == b.y && a.x < b.x
}
/// Composite into a caller-provided, tightly packed buffer. No implicit clear.
pub fn rasterize<'a>(
    g: &Geometry,
    width: usize,
    height: usize,
    rgba: &mut [u8],
    atlases: &[Atlas],
    mut images: impl FnMut(&Image) -> Option<Pixels<'a>>,
) -> Result<()> {
    if width.checked_mul(height).and_then(|n| n.checked_mul(4)) != Some(rgba.len()) {
        return Err(Fault::new("canvas target has the wrong length"));
    }
    for b in &g.batches {
        let source = match &b.texture {
            Texture::Atlas => Source::White,
            Texture::Image(id) => Source::Color(
                images(id)
                    .filter(|p| {
                        p.width > 0
                            && p.height > 0
                            && p.width.checked_mul(p.height).and_then(|n| n.checked_mul(4)) == Some(p.rgba.len())
                    })
                    .ok_or_else(|| Fault::new("missing or malformed texture").at(id.path.to_string(), 0))?,
            ),
        };
        let clip = b.scissor.unwrap_or(Rect2 { position: Vec2::ZERO, size: Vec2::new(width as f32, height as f32) });
        for tri in g.indices[b.indices.start as usize..b.indices.end as usize].as_chunks::<3>().0 {
            let [a, mut d, mut c] = [0, 1, 2].map(|i| g.vertices[tri[i] as usize]);
            let source = if matches!(b.texture, Texture::Atlas) && a.uv != Vec2::splat(0.5 / ATLAS_SIDE as f32) {
                Source::Mask(atlases.get(a.layer as usize).ok_or_else(|| Fault::new("missing glyph atlas"))?)
            } else {
                source
            };
            let mut area = edge(a.position, d.position, c.position);
            if area == 0. || !area.is_finite() {
                continue;
            }
            if area < 0. {
                std::mem::swap(&mut d, &mut c);
                area = -area
            }
            let [p, q, r] = [a.position, d.position, c.position];
            let bounds = |i: usize, max: usize| {
                let min = p[i].min(q[i]).min(r[i]).max(clip.position[i]);
                let end = p[i].max(q[i]).max(r[i]).min(clip.position[i] + clip.size[i]);
                (min.floor() as usize)..(end.ceil() as usize).min(max)
            };
            let include = [top_left(q, r), top_left(r, p), top_left(p, q)];
            for y in bounds(1, height) {
                for x in bounds(0, width) {
                    let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    if at.x < clip.position.x
                        || at.y < clip.position.y
                        || at.x >= clip.position.x + clip.size.x
                        || at.y >= clip.position.y + clip.size.y
                    {
                        continue;
                    }
                    let weights = [edge(q, r, at), edge(r, p, at), edge(p, q, at)];
                    if (0..3).any(|i| weights[i] < 0. || weights[i] == 0. && !include[i]) {
                        continue;
                    }
                    let [u, v, w] = weights.map(|n| n / area);
                    let src =
                        (a.color * u + d.color * v + c.color * w) * source.sample(a.uv * u + d.uv * v + c.uv * w, b);
                    let dst = &mut rgba[(y * width + x) * 4..][..4];
                    let alpha = src.a.clamp(0., 1.);
                    for i in 0..4 {
                        let val = if i == 3 { 1. } else { src[i].clamp(0., 1.) };
                        dst[i] = (val * alpha * 255. + dst[i] as f32 * (1. - alpha)).round() as u8;
                    }
                }
            }
        }
    }
    Ok(())
}
