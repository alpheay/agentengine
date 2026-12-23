use super::*;
use agentengine_core::{Fault, Result};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
#[derive(bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: Vec2,
    pub uv: Vec2,
    pub color: Color,
    pub layer: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Texture {
    Atlas,
    Image(Image),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Batch {
    pub indices: Range<u32>,
    pub texture: Texture,
    pub scissor: Option<Rect2>,
    pub anchor: Option<[f64; 3]>,
    pub tile: bool,
    pub uv_clip: Option<Rect2>,
}
#[derive(Default)]
pub struct Geometry {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub batches: Vec<Batch>,
    transform: Transform2D,
    modulate: Color,
    anchor: Option<[f64; 3]>,
    pub(super) layer: u32,
    pub atlas_generation: Option<u64>,
}
#[derive(Default)]
pub struct Tessellator {
    output: Geometry,
    arc: Vec<Vec2>,
    ears: Vec<usize>,
    groups: Vec<(Color, Option<[f64; 3]>)>,
}

fn point(t: Transform2D, p: Vec2) -> Vec2 {
    t * p
}
fn cross(a: Vec2, b: Vec2) -> f32 {
    a.cross(b) as f32
}
fn length(v: Vec2) -> f32 {
    v.length() as f32
}
fn unit(v: Vec2) -> Vec2 {
    v.normalized()
}
fn normal(v: Vec2) -> Vec2 {
    v.orthogonal()
}
fn close(a: Vec2, b: Vec2) -> bool {
    a.is_equal_approx(b)
}
fn color_at(colors: &[Color], i: usize) -> Color {
    colors.get(i).or(colors.last()).copied().unwrap_or(WHITE)
}
pub(super) fn fade(c: Color) -> Color {
    Color { a: 0., ..c }
}
fn feather(w: f32) -> f64 {
    if (0.0..1.).contains(&w) { 1.25 * w as f64 } else { 1.25 }
}
fn joint(a: Vec2, b: Vec2) -> Vec2 {
    let bisect = unit(a * length(b) as f64 - b * length(a) as f64);
    let sin = cross(bisect, a);
    if sin.abs() < 1e-5 || close(a, b) { normal(b) } else { bisect * (1. / sin).clamp(-3., 3.) as f64 }
}
pub(super) fn corners(r: Rect2) -> [Vec2; 4] {
    let p = r.position;
    let e = p + r.size;
    [p, Vec2::new(e.x, p.y), e, Vec2::new(p.x, e.y)]
}
fn positive(mut r: Rect2) -> Rect2 {
    for i in 0..2 {
        if r.size[i] < 0. {
            r.position[i] += r.size[i];
            r.size[i] = -r.size[i];
        }
    }
    r
}

impl Tessellator {
    /// Reuses mesh, scratch and batch capacity. The returned mesh is in pixels.
    pub fn tessellate(
        &mut self,
        canvas: &Canvas,
        view: Transform2D,
        mut fonts: Option<&mut Fonts>,
    ) -> Result<&Geometry> {
        let g = &mut self.output;
        g.vertices.clear();
        g.indices.clear();
        g.batches.clear();
        g.transform = view;
        let scale = length(view.x).max(length(view.y)).max(0.01);
        g.modulate = WHITE;
        g.anchor = None;
        g.layer = 0;
        self.groups.clear();
        g.atlas_generation = fonts.as_deref_mut().map(|f| {
            f.prepare(scale, &[canvas]);
            f.generation()
        });
        let mut scissor = None;
        for cmd in &canvas.commands {
            let mut texture = Texture::Atlas;
            let mut tile = false;
            let mut uv_clip = None;
            let first = g.indices.len();
            let vertex_start = g.vertices.len();
            match *cmd {
                Draw::Group { modulate, anchor } => {
                    self.groups.push((g.modulate, g.anchor));
                    g.modulate *= modulate;
                    g.anchor = anchor.or(g.anchor);
                    continue;
                }
                Draw::EndGroup => {
                    (g.modulate, g.anchor) = self.groups.pop().ok_or_else(|| Fault::new("canvas group underflow"))?;
                    continue;
                }
                Draw::Transform(t) => {
                    g.transform = view * t;
                    continue;
                }
                Draw::Clip(r) => {
                    scissor = r.map(|r| {
                        positive(Rect2 { position: point(view, r.position), size: point(view, r.size) - view.origin })
                    });
                    continue;
                }
                Draw::Rect { rect, color, filled, width, antialiased } => {
                    g.rect(positive(rect), color, filled, width, antialiased)
                }
                Draw::Line { from, to, color, width, antialiased, dash } => {
                    if let Some((step, aligned)) = dash {
                        g.dashed(from, to, color, width, step, aligned, antialiased)
                    } else {
                        g.line(from, to, color, width, antialiased)
                    }
                }
                Draw::Polyline { ref points, ref colors, width, antialiased, separate } => {
                    let p = &canvas.points[points.clone()];
                    let c = &canvas.colors[colors.clone()];
                    if !separate {
                        g.path(p, c, width, antialiased)
                    } else if p.len().is_multiple_of(2) && (c.len() == 1 || c.len() == p.len() / 2) {
                        for (i, pair) in p.as_chunks::<2>().0.iter().enumerate() {
                            g.line(pair[0], pair[1], color_at(c, i), width, antialiased && width >= 0.)
                        }
                    }
                }
                Draw::Arc { center, radius, start, end, points, color, width, antialiased } => {
                    if points < 2 {
                        continue;
                    }
                    let sweep = (end as f32 - start as f32).clamp(-std::f32::consts::TAU, std::f32::consts::TAU);
                    self.arc.clear();
                    for i in 0..points {
                        let (s, c) = agentengine_core::math::real::sincosf(
                            i as f32 / (points - 1) as f32 * sweep + start as f32,
                        );
                        self.arc.push(center + Vec2::new(c, s) * radius as f64);
                    }
                    g.path(&self.arc, &[color], width, antialiased);
                }
                Draw::Circle { center, radius, color, filled, width, antialiased } => {
                    g.circle(center, radius, color, filled, width, antialiased)
                }
                Draw::Style { style, rect } => g.style(style, rect, scale),
                Draw::Polygon { ref points, ref colors, ref uvs, ref image, primitive } => {
                    if let Some(im) = image {
                        texture = Texture::Image(im.clone());
                    }
                    g.polygon(
                        &canvas.points[points.clone()],
                        &canvas.colors[colors.clone()],
                        &canvas.points[uvs.clone()],
                        primitive,
                        &mut self.ears,
                    );
                }
                Draw::Mesh { ref mesh, ref image, transform, tint } => {
                    if let Some(im) = image {
                        texture = Texture::Image(im.clone());
                    }
                    let base = g.vertices.len() as u32;
                    for v in &mesh.vertices {
                        g.vertex(point(transform, v.position), v.uv, v.color * tint);
                    }
                    if mesh.indices.is_empty() {
                        g.indices.extend(base..base + (mesh.vertices.len() / 3 * 3) as u32);
                    } else {
                        for tri in mesh.indices.as_chunks::<3>().0 {
                            if tri.iter().all(|&i| (i as usize) < mesh.vertices.len()) {
                                g.indices.extend(tri.iter().map(|i| i + base));
                            }
                        }
                    }
                }
                Draw::Image { ref image, mut rect, source, tint, transpose, tile: repeat, clip_uv } => {
                    let extent = image.extent();
                    if extent.x == 0. || extent.y == 0. {
                        continue;
                    }
                    texture = Texture::Image(image.clone());
                    tile = repeat;
                    let mut src = source.unwrap_or(Rect2 {
                        position: Vec2::ZERO,
                        size: if tile { Vec2::new(rect.size.x.abs(), rect.size.y.abs()) } else { extent },
                    });
                    let mut flip = [false; 2];
                    for i in 0..2 {
                        flip[i] = (src.size[i] < 0.) ^ (rect.size[i] < 0.);
                        rect.size[i] = rect.size[i].abs();
                        src.size[i] = src.size[i].abs();
                    }
                    src.position /= extent;
                    src.size /= extent;
                    if clip_uv {
                        uv_clip = Some(src)
                    }
                    if transpose {
                        rect.size = Vec2::new(rect.size.y, rect.size.x)
                    }
                    let mut uv = corners(src);
                    if flip[0] {
                        uv.swap(0, 1);
                        uv.swap(2, 3)
                    }
                    if flip[1] {
                        uv.swap(0, 3);
                        uv.swap(1, 2)
                    }
                    if transpose {
                        uv.swap(1, 3)
                    }
                    g.quad(corners(rect), uv, [tint; 4]);
                }
                Draw::Text { font, position, ref text, align, width, size, color, outline, mode, options } => {
                    let f = fonts.as_deref_mut().ok_or_else(|| Fault::new("text needs a loaded font"))?;
                    f.draw(
                        g,
                        font,
                        position,
                        &canvas.strings[text.clone()],
                        align,
                        width,
                        size,
                        color,
                        outline,
                        mode,
                        options,
                        scale,
                        scissor,
                    )?;
                    continue;
                }
            }
            if texture == Texture::Atlas {
                for vertex in &mut g.vertices[vertex_start..] {
                    vertex.uv = Vec2::splat(0.5 / ATLAS_SIDE as f32);
                }
            }
            g.batch(first, texture, scissor, tile, uv_clip);
        }
        if !self.groups.is_empty() {
            return Err(Fault::new("unclosed canvas group"));
        }
        Ok(g)
    }
}
impl Geometry {
    pub(super) fn batch(
        &mut self,
        start: usize,
        texture: Texture,
        scissor: Option<Rect2>,
        tile: bool,
        uv_clip: Option<Rect2>,
    ) {
        let end = self.indices.len();
        if start == end {
            return;
        }
        if let Some(b) = self.batches.last_mut()
            && b.anchor == self.anchor
            && b.texture == texture
            && b.scissor == scissor
            && b.tile == tile
            && b.uv_clip == uv_clip
        {
            b.indices.end = end as u32;
        } else {
            self.batches.push(Batch {
                indices: start as u32..end as u32,
                anchor: self.anchor,
                texture,
                scissor,
                tile,
                uv_clip,
            })
        }
    }
    pub(super) fn vertex(&mut self, p: Vec2, uv: Vec2, color: Color) {
        self.vertices.push(Vertex {
            position: point(self.transform, p),
            uv,
            color: color * self.modulate,
            layer: self.layer,
        })
    }
    pub(super) fn quad(&mut self, p: [Vec2; 4], uv: [Vec2; 4], colors: [Color; 4]) {
        let n = self.vertices.len() as u32;
        for i in 0..4 {
            self.vertex(p[i], uv[i], colors[i])
        }
        self.indices.extend([n, n + 1, n + 2, n, n + 2, n + 3]);
    }
    fn solid(&mut self, p: [Vec2; 4], colors: [Color; 4]) {
        self.quad(p, [Vec2::ZERO; 4], colors)
    }
    fn rect(&mut self, mut r: Rect2, c: Color, filled: bool, w: f32, aa: bool) {
        if !filled {
            if w < r.size.x.min(r.size.y) {
                let [a, b, d, e] = corners(r);
                self.path(&[a, b, d, e, a], &[c], w, aa);
                return;
            }
            r.position -= Vec2::splat(w * 0.5);
            r.size += Vec2::splat(w);
        }
        let p = corners(r);
        self.solid(p, [c; 4]);
        if aa {
            let f = feather(r.size.x.min(r.size.y)) as f32;
            self.fringe(p, [Vec2::new(0., -f), Vec2::new(f, 0.), Vec2::new(0., f), Vec2::new(-f, 0.)], c);
        }
    }
    fn fringe(&mut self, p: [Vec2; 4], edges: [Vec2; 4], c: Color) {
        let t = fade(c);
        for i in 0..4 {
            let a = p[i];
            let b = p[(i + 1) % 4];
            let off = edges[i];
            let prev = edges[(i + 3) % 4];
            self.solid([a, a + off, b + off, b], [c, t, t, c]);
            self.solid([a, a + off, a + off + prev, a + prev], [c, t, t, t]);
        }
    }
    fn dashed(&mut self, a: Vec2, b: Vec2, c: Color, w: f32, dash: f32, aligned: bool, aa: bool) {
        let len = length(b - a);
        if len < dash {
            self.line(a, b, c, w, aa);
            return;
        }
        let dir = unit(b - a);
        let step = dir * dash as f64;
        let count = if aligned { (len / dash).ceil() } else { (len / dash).floor() } as i32;
        let steps = count - i32::from(count % 2 == 0);
        let mut pos = if aligned { a + dir * ((len - steps as f32 * dash) * 0.5) as f64 } else { a };
        for i in (0..steps).step_by(2) {
            self.line(
                if i == 0 { a } else { pos },
                if aligned && i == steps - 1 { b } else { pos + step },
                c,
                w,
                aa && w >= 0.,
            );
            pos += step * 2.;
        }
    }
    fn line(&mut self, a: Vec2, b: Vec2, c: Color, w: f32, aa: bool) {
        let dir = unit(b - a);
        let side = normal(dir);
        let off = side * (w.max(0.) as f64 * 0.5);
        let p = [a + off, b + off, b - off, a - off];
        if w < 0. {
            self.hairline(a, b, c, c)
        } else {
            self.solid(p, [c; 4])
        }
        if aa {
            let f = feather(w);
            self.fringe(p, [side * f, dir * f, -side * f, -dir * f], c);
        }
    }
    // Negative widths are one device pixel even under a local scale.
    fn hairline(&mut self, a: Vec2, b: Vec2, c: Color, d: Color) {
        let transform = self.transform;
        let a = point(transform, a);
        let b = point(transform, b);
        let v = b - a;
        let offset = if v.x.abs() > v.y.abs() { Vec2::new(0., 0.5) } else { Vec2::new(0.5, 0.) };
        self.transform = Transform2D::IDENTITY;
        self.solid([a - offset, b - offset, b + offset, a + offset], [c, d, d, c]);
        self.transform = transform;
    }
    fn path(&mut self, p: &[Vec2], colors: &[Color], width: f32, aa: bool) {
        if p.len() < 2 {
            return;
        }
        if width < 0. {
            for (i, pair) in p.windows(2).enumerate() {
                self.hairline(pair[0], pair[1], color_at(colors, i), color_at(colors, i + 1))
            }
            return;
        }
        let last = p.len() - 1;
        let closed = close(p[0], p[last]);
        let mut dirs = p.windows(2).filter(|w| w[0] != w[1]).map(|w| unit(w[1] - w[0]));
        let Some(first_dir) = dirs.next() else { return };
        let last_dir = dirs.next_back().unwrap_or(first_dir);
        let mut prev = if closed { last_dir } else { first_dir };
        let f = feather(width);
        let base = self.vertices.len() as u32;
        let stride = if aa { 4 } else { 2 };
        for i in 0..p.len() {
            let v = if i == last {
                if closed { first_dir } else { last_dir }
            } else if p[i] == p[i + 1] {
                prev
            } else {
                unit(p[i + 1] - p[i])
            };
            let edge = joint(prev, v);
            let c = color_at(colors, i);
            let off = edge * (width as f64 * 0.5);
            let border = edge * f;
            let (a, b) = (p[i] + off, p[i] - off);
            self.vertex(a, Vec2::ZERO, c);
            self.vertex(b, Vec2::ZERO, c);
            if aa {
                self.vertex(a + border, Vec2::ZERO, fade(c));
                self.vertex(b - border, Vec2::ZERO, fade(c));
            }
            prev = v;
        }
        // Draw the middle strip before either outer strip, including at tight turns.
        for &(i, j) in &[(0, 1), (0, 2), (1, 3)][..if aa { 3 } else { 1 }] {
            for k in 0..last as u32 {
                let a = base + stride * k + i;
                let b = base + stride * k + j;
                self.indices.extend([a, b, a + stride, b, a + stride, b + stride]);
            }
        }
        if aa && !closed {
            for (i, dir) in [(0, -first_dir), (last, last_dir)] {
                let off = normal(dir) * (width as f64 * 0.5);
                let end = dir * f;
                let a = p[i] + off;
                let b = p[i] - off;
                let c = color_at(colors, i);
                let t = fade(c);
                self.solid([a, a + end, b + end, b], [c, t, t, c]);
                for (pt, side) in [(a, normal(dir) * f), (b, -normal(dir) * f)] {
                    self.solid([pt, pt + end, pt + end + side, pt + side], [c, t, t, t]);
                }
            }
        }
    }
    fn circle(&mut self, o: Vec2, mut r: f32, c: Color, filled: bool, w: f32, aa: bool) {
        let dirs: [Vec2; 65] = std::array::from_fn(|i| {
            let (s, c) = agentengine_core::math::real::sincosf(i as f32 * (std::f32::consts::TAU / 64.));
            Vec2::new(c, s)
        });
        if !filled && w < 2. * r {
            let mut p = dirs.map(|v| o + v * r as f64);
            p[64] = p[0];
            self.path(&p, &[c], w, aa);
            return;
        }
        if !filled {
            r += w * 0.5
        }
        let base = self.vertices.len() as u32;
        self.vertex(o, Vec2::ZERO, c);
        let outer = r + if (0.0..0.5).contains(&r) { 1.25 * r } else { 1.25 };
        for d in dirs {
            self.vertex(o + d * r as f64, Vec2::ZERO, c);
            if aa {
                self.vertex(o + d * outer as f64, Vec2::ZERO, fade(c))
            }
        }
        let stride = if aa { 2 } else { 1 };
        for i in 0..64 {
            let a = base + 1 + i * stride;
            self.indices.extend([base, a, a + stride]);
            if aa {
                self.indices.extend([a, a + 1, a + 2, a + 1, a + 2, a + 3]);
            }
        }
    }
    fn polygon(&mut self, p: &[Vec2], c: &[Color], uv: &[Vec2], primitive: bool, ears: &mut Vec<usize>) {
        if primitive {
            match p {
                [a] => {
                    self.rect(
                        Rect2 { position: *a - Vec2::splat(0.5), size: Vec2::ONE },
                        color_at(c, 0),
                        true,
                        -1.,
                        false,
                    );
                    return;
                }
                [a, b] => {
                    self.hairline(*a, *b, color_at(c, 0), color_at(c, 1));
                    return;
                }
                _ if p.len() > 4 => return,
                _ => {}
            }
        }
        if p.len() < 3 {
            return;
        }
        let base = self.vertices.len() as u32;
        for (i, &pos) in p.iter().enumerate() {
            self.vertex(pos, uv.get(i).copied().unwrap_or_default(), color_at(c, i))
        }
        if primitive {
            self.indices.extend([base, base + 1, base + 2]);
            if p.len() == 4 {
                self.indices.extend([base, base + 2, base + 3])
            }
            return;
        }
        let area: f32 = (0..p.len()).map(|i| cross(p[i], p[(i + 1) % p.len()])).sum();
        ears.clear();
        ears.extend(0..p.len());
        if area <= 0. {
            ears.reverse()
        }
        let start = self.indices.len();
        let mut cursor = ears.len() - 1;
        let mut misses = 0;
        let mut relaxed = false;
        while ears.len() > 2 {
            let n = ears.len();
            let at = |k| ears[(cursor + k) % n];
            let (a, b, d) = (at(0), at(1), at(2));
            let inside = |&i: &usize| {
                i != a
                    && i != b
                    && i != d
                    && [(a, b), (b, d), (d, a)].iter().all(|&(u, v)| {
                        let side = cross(p[v] - p[u], p[i] - p[u]);
                        if relaxed { side > 0. } else { side >= 0. }
                    })
            };
            if cross(p[b] - p[a], p[d] - p[a]) >= (if relaxed { -1e-5 } else { 1e-5 }) && !ears.iter().any(inside) {
                self.indices.extend([a, b, d].map(|i| base + i as u32));
                cursor = (cursor + 1) % n;
                ears.remove(cursor);
                misses = 0;
            } else {
                cursor = (cursor + 1) % n;
                misses += 1;
                if misses >= 2 * n {
                    // Aligned or repeated points can leave only flat ears.
                    // As in Triangulate, allow them only after the strict pass.
                    if !relaxed {
                        relaxed = true;
                        misses = 0;
                        continue;
                    }
                    self.indices.truncate(start);
                    self.vertices.truncate(base as usize);
                    return;
                }
            }
        }
    }
}
