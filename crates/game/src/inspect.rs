//! What is in a picture, as data. For somebody who cannot look at it, or has to be sure.
//!
//! The scene is drawn once more into a small grid, by hand and only with names, so it needs no graphics card.
use crate::picture::{Composed, Composer};
use crate::places::Places;
use crate::plane;
use crate::session::Live;
use crate::stage::{Shell, Stage};
use crate::view::Eye;
use crate::{Flat, frame::fonts};
use agentengine_canvas::{Align, Draw};
use agentengine_core::{Aabb, Transform2D, Transform3D, Vec2, Vec3};
use agentengine_reflect::{Value, json};
use agentengine_world::{Entity, Transform2, World};

const ROWS: usize = 180;
const NOBODY: u32 = u32::MAX;

struct Grid {
    width: usize,
    height: usize,
    /// Larger is nearer.
    depth: Vec<f32>,
    owner: Vec<u32>,
}

/// A corner in the grid, with its nearness.
type Corner = [f32; 3];

impl Grid {
    fn new(size: [u32; 2]) -> Self {
        let aspect = f64::from(size[0]) / f64::from(size[1].max(1));
        let (width, height) = (((ROWS as f64 * aspect) as usize).clamp(1, 1024), ROWS);
        let cells = width * height;
        Self { width, height, depth: vec![f32::NEG_INFINITY; cells], owner: vec![NOBODY; cells] }
    }

    /// Every cell whose middle lies in the triangle.
    fn fill([a, b, c]: [Corner; 3], width: usize, height: usize, mut visit: impl FnMut(usize, f32)) {
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area == 0. || !area.is_finite() {
            return;
        }
        let span = |i: usize, most: usize| {
            let (low, high) = (a[i].min(b[i]).min(c[i]), a[i].max(b[i]).max(c[i]));
            ((low - 0.5).ceil().max(0.) as usize, ((high - 0.5).floor() + 1.).clamp(0., most as f32) as usize)
        };
        let ((left, right), (top, bottom)) = (span(0, width), span(1, height));
        let edge = |p: Corner, q: Corner, x: f32, y: f32| (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0]);
        for row in top..bottom {
            for column in left..right {
                let (x, y) = (column as f32 + 0.5, row as f32 + 0.5);
                let weights = [edge(b, c, x, y) / area, edge(c, a, x, y) / area, edge(a, b, x, y) / area];
                if weights.iter().all(|w| *w >= 0.) {
                    let depth = weights[0] * a[2] + weights[1] * b[2] + weights[2] * c[2];
                    visit(row * width + column, depth);
                }
            }
        }
    }
}

/// What was found out about one entity.
#[derive(Clone)]
pub struct Seen {
    /// Left, top, right, bottom, in pixels.
    pub rect: [f32; 4],
    pub covered: u32,
    pub visible: u32,
    /// Who stands in front, and in how many cells.
    pub before: Vec<(u32, u32)>,
    pub behind: bool,
}

struct Lens<'a> {
    eye: &'a Eye,
    into: Transform3D,
    grid: Vec2,
}

impl Lens<'_> {
    /// The triangles of a surface in the grid, cut off in front of the eye.
    fn triangles(&self, shell: &Shell, mut visit: impl FnMut([Corner; 3])) {
        let place = self.into * shell.place;
        let surface = shell.surface;
        let points: Vec<Vec3> = shell.points.iter().map(|p| place * *p).collect();
        // The coarsest mesh has the same outline, nearly.
        let indices = surface.lods.last().map_or(&surface.indices, |lod| &lod.indices);
        let near = f64::from(self.eye.lens.near);
        let ortho = self.eye.lens.ortho.is_some();
        let corner = |p: Vec3| {
            let at = self.eye.flatten(p, self.grid)?;
            let depth = if ortho { p.z } else { -1. / p.z };
            Some([at.x, at.y, depth])
        };
        let mut one = |a: Vec3, b: Vec3, c: Vec3| {
            let ahead = [a, b, c].map(|p| -p.z() >= near);
            if ahead == [true; 3] {
                if let (Some(a), Some(b), Some(c)) = (corner(a), corner(b), corner(c)) {
                    visit([a, b, c]);
                }
            } else if ahead != [false; 3] {
                let mut cut = Vec::with_capacity(4);
                for (p, q) in [(a, b), (b, c), (c, a)] {
                    if -p.z() >= near {
                        cut.push(p);
                    }
                    if (-p.z() >= near) != (-q.z() >= near) {
                        let t = (-near * 1.001 - p.z()) / (q.z() - p.z());
                        cut.push(p.lerp(q, t.clamp(0., 1.)));
                    }
                }
                let cut: Vec<Corner> = cut.into_iter().filter_map(corner).collect();
                (2..cut.len()).for_each(|i| visit([cut[0], cut[i - 1], cut[i]]));
            }
        };
        if indices.is_empty() {
            points.chunks_exact(3).for_each(|t| one(t[0], t[1], t[2]));
        } else {
            let get = |i: u32| points.get(i as usize).copied().unwrap_or_default();
            indices.chunks_exact(3).for_each(|t| one(get(t[0]), get(t[1]), get(t[2])));
        }
    }
}

/// How much of each item of the stage can be seen, and how many cells the picture has.
pub fn look(stage: &Stage, eye: &Eye, size: [u32; 2]) -> (Vec<Seen>, usize) {
    let mut grid = Grid::new(size);
    let (width, height) = (grid.width, grid.height);
    let lens = Lens { eye, into: eye.place.orthonormalized().inverse(), grid: Vec2::new(width as f32, height as f32) };
    let nothing = Seen {
        rect: [f32::MAX, f32::MAX, f32::MIN, f32::MIN],
        covered: 0,
        visible: 0,
        before: Vec::new(),
        behind: true,
    };
    let mut all = vec![nothing; stage.items.len()];
    let mut parts = stage.surfaces();
    // One entity after the other, so that a cell is counted once for each.
    parts.sort_by_key(|part| part.owner);
    for part in &parts {
        lens.triangles(part, |triangle| {
            let seen = &mut all[part.owner];
            seen.behind = false;
            for [x, y, _] in triangle {
                seen.rect = [seen.rect[0].min(x), seen.rect[1].min(y), seen.rect[2].max(x), seen.rect[3].max(y)];
            }
            if !part.glass {
                Grid::fill(triangle, width, height, |cell, depth| {
                    if depth > grid.depth[cell] {
                        (grid.depth[cell], grid.owner[cell]) = (depth, part.owner as u32);
                    }
                });
            }
        });
    }
    let mut counted = vec![(NOBODY, false); width * height];
    for part in &parts {
        let name = part.owner as u32;
        let seen = &mut all[part.owner];
        lens.triangles(part, |triangle| {
            Grid::fill(triangle, width, height, |cell, depth| {
                let shows = grid.owner[cell] == name || part.glass && depth > grid.depth[cell];
                let first = counted[cell].0 != name;
                if first {
                    seen.covered += 1;
                    counted[cell] = (name, false);
                }
                if shows && !counted[cell].1 {
                    seen.visible += 1;
                    counted[cell].1 = true;
                } else if first && !shows {
                    let other = grid.owner[cell];
                    match seen.before.iter_mut().find(|(who, _)| *who == other) {
                        Some((_, cells)) => *cells += 1,
                        None => seen.before.push((other, 1)),
                    }
                }
            });
        });
    }
    let scale = f64::from(size[1]) / height as f64;
    for seen in &mut all {
        seen.rect = seen.rect.map(|v| (f64::from(v) * scale) as f32);
    }
    (all, width * height)
}

/// A surface with the box around it in the world, for somebody who looks at it from many places.
pub struct Solid<'a> {
    pub shell: Shell<'a>,
    around: Aabb,
}
impl<'a> Solid<'a> {
    pub fn new(shell: Shell<'a>) -> Self {
        let points = shell.points.iter().map(|point| shell.place * *point).filter(|point| point.is_finite());
        let around = points.map(|at| [at, at]).reduce(|[low, high], [at, _]| [low.min(at), high.max(at)]);
        let [low, high] = around.unwrap_or([Vec3::ZERO; 2]);
        Self { shell, around: Aabb::new(low, high - low) }
    }

    /// Whether some of it may be in the picture, and nearer than this.
    fn is_before(&self, lens: &Lens, distance: f64) -> bool {
        let up = lens.eye.lens.half();
        let aside = up * lens.grid.x() / lens.grid.y();
        // How far each corner lies beyond every side of what is seen.
        let sides = |at: Vec3| {
            let (x, y, z) = (at.x(), at.y(), at.z());
            [x + aside * z, -x + aside * z, y + up * z, -y + up * z, z, -distance - z]
        };
        let least = (0..8).map(|i| sides(lens.into * self.around.get_endpoint(i)));
        let least = least.fold([f64::INFINITY; 6], |least, one| std::array::from_fn(|i| least[i].min(one[i])));
        least.iter().all(|side| *side <= 0.)
    }
}

/// How well something can be seen from a place.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clear {
    /// The part of it that nothing hides, of what lies in the picture.
    pub seen: f64,
    /// The part of the picture that things cover which are less than half as far away as it is.
    pub near: f64,
    /// The item that hides the most.
    pub by: Option<usize>,
}

/// Look from an eye with perspective at `own` between all `others`. What lies on the ground, below `floor`, may be near.
/// Glass hides nothing.
pub fn clear(own: &[Solid], others: &[Solid], eye: &Eye, size: [u32; 2], floor: f64) -> Clear {
    let mut eye = *eye;
    // Whoever stands in a wall sees nothing, also if a picture would cut it off there.
    eye.lens.near = eye.lens.near.min(0.01);
    let mut grid = Grid::new(size);
    let (width, height) = (grid.width, grid.height);
    let lens =
        Lens { eye: &eye, into: eye.place.orthonormalized().inverse(), grid: Vec2::new(width as f32, height as f32) };
    let mut mine = vec![f32::NEG_INFINITY; grid.depth.len()];
    for one in own {
        lens.triangles(&one.shell, |triangle| {
            Grid::fill(triangle, width, height, |cell, depth| mine[cell] = mine[cell].max(depth));
        });
    }
    let away = |depth: f32| 1. / f64::from(depth);
    let covered = || mine.iter().copied().filter(|depth| depth.is_finite());
    let count = covered().count();
    if count == 0 {
        return Clear::default();
    }
    let farthest = covered().map(away).fold(0., f64::max);
    let half = covered().map(away).sum::<f64>() / count as f64 * 0.5;
    for one in others.iter().filter(|one| !one.shell.glass && one.is_before(&lens, farthest)) {
        lens.triangles(&one.shell, |triangle| {
            Grid::fill(triangle, width, height, |cell, depth| {
                if depth > grid.depth[cell] {
                    (grid.depth[cell], grid.owner[cell]) = (depth, one.shell.owner as u32);
                }
            });
        });
    }
    // The height of what a cell shows one metre away.
    let up = eye.place.orthonormalized().basis.transposed() * Vec3::UP;
    let scale = lens.eye.lens.half() / (height as f64 * 0.5);
    let higher = |cell: usize, distance: f64| {
        let (x, y) = ((cell % width) as f64 + 0.5, (cell / width) as f64 + 0.5);
        let (x, y) = ((x - width as f64 * 0.5) * scale, (height as f64 * 0.5 - y) * scale);
        eye.place.origin.y() + (up.x() * x + up.y() * y - up.z()) * distance > floor
    };
    let (mut hidden, mut near) = (std::collections::BTreeMap::<u32, usize>::new(), 0usize);
    for (cell, depth) in grid.depth.iter().enumerate().filter(|(_, depth)| depth.is_finite()) {
        if mine[cell].is_finite() && *depth > mine[cell] {
            *hidden.entry(grid.owner[cell]).or_default() += 1;
        }
        near += usize::from(away(*depth) < half && higher(cell, away(*depth)));
    }
    let all: usize = hidden.values().sum();
    Clear {
        seen: 1. - all as f64 / count as f64,
        near: near as f64 / mine.len() as f64,
        by: hidden.iter().max_by_key(|(who, cells)| (**cells, std::cmp::Reverse(**who))).map(|(who, _)| *who as usize),
    }
}

/// The box in the picture of all items that are `wanted`: left, top, right and bottom in pixels, also beyond its edges.
/// Nothing is drawn for it, so what stands in front does not matter.
pub fn outline(stage: &Stage, eye: &Eye, size: [u32; 2], wanted: impl Fn(Entity) -> bool) -> Option<[f32; 4]> {
    let grid = Vec2::new(size[0] as f32, size[1] as f32);
    let lens = Lens { eye, into: eye.place.orthonormalized().inverse(), grid };
    let mut all: Option<[f32; 4]> = None;
    for shell in stage.surfaces().iter().filter(|shell| wanted(stage.items[shell.owner].entity)) {
        lens.triangles(shell, |triangle| {
            for [x, y, _] in triangle {
                let [left, top, right, bottom] = all.unwrap_or([x, y, x, y]);
                all = Some([left.min(x), top.min(y), right.max(x), bottom.max(y)]);
            }
        });
    }
    all
}

/// Rounded for people.
pub fn round(value: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    (value * scale).round() / scale
}
fn point(v: Vec3) -> Value {
    json!([round(v.x(), 3), round(v.y(), 3), round(v.z(), 3)])
}
/// Left, top, width and height within the picture.
pub fn rect([left, top, right, bottom]: [f32; 4], size: [u32; 2]) -> Value {
    let [w, h] = size.map(|v| v as f32);
    let (left, top, right, bottom) = (left.clamp(0., w), top.clamp(0., h), right.clamp(0., w), bottom.clamp(0., h));
    json!([left.round() as i32, top.round() as i32, (right - left).round() as i32, (bottom - top).round() as i32])
}

/// The entities and texts of a picture, the largest first and no more than `most`.
pub fn inspect(composer: &mut Composer, picture: &Composed, live: Live, places: &Places, most: usize) -> Value {
    let size = picture.size;
    let mut out = json!({"size": size});
    let world = live.world;
    let art = composer.library.art();
    let shot = picture.plane(live, &art);
    match (&picture.eye, world) {
        (Some(eye), Some(world)) => {
            let place = eye.place.orthonormalized();
            out["camera"] = json!({"position": point(place.origin), "forward": point(place.basis * Vec3::FORWARD)});
            match eye.lens.ortho {
                Some(height) => out["camera"]["height"] = json!(height),
                None => out["camera"]["fov"] = json!(eye.lens.fov),
            }
            let mut lists = space(&composer.stage, world, eye, size, &mut out);
            if let Some(shot) = &shot {
                // In front of the scene.
                let camera = out["camera"].take();
                lists.iter_mut().zip(plane::inspect(shot, &mut out)).for_each(|(all, more)| all.extend(more));
                out["camera2"] = std::mem::replace(&mut out["camera"], camera);
            }
            share(lists, most, &mut out);
        }
        (None, Some(_)) if let Some(shot) = &shot => {
            let lists = plane::inspect(shot, &mut out);
            share(lists, most, &mut out);
        }
        (None, Some(world)) if picture.flat.is_some() => {
            let Some(flat) = picture.flat else { return out };
            out["entities"] = flat_entities(world, places, picture, flat, most);
        }
        _ => {}
    }
    out["texts"] = texts(composer, picture);
    out
}

fn space(stage: &Stage, world: &World, eye: &Eye, size: [u32; 2], out: &mut Value) -> [Vec<Value>; 3] {
    let (seen, cells) = look(stage, eye, size);
    let from = eye.place.origin;
    let name = |item: u32| stage.items.get(item as usize).map(|item| world.label(item.entity));
    let mut order: Vec<usize> = (0..seen.len()).filter(|i| seen[*i].visible > 0).collect();
    order.sort_by_key(|i| (std::cmp::Reverse(seen[*i].visible), *i));
    let mut list: Vec<Value> = Vec::new();
    let mut hidden: Vec<Value> = Vec::new();
    let mut outside: Vec<Value> = Vec::new();
    let distance = |i: usize| {
        let item = &stage.items[i];
        let near = item.place.affine_inverse() * from;
        let (low, high) = (item.bounds.position, item.bounds.end());
        let near = Vec3::new(near.x.clamp(low.x, high.x), near.y.clamp(low.y, high.y), near.z.clamp(low.z, high.z));
        round((item.place * near - from).length(), 2)
    };
    for i in &order {
        let one = &seen[*i];
        let mut entry = json!({
            "entity": name(*i as u32),
            "rect": rect(one.rect, size),
            "distance": distance(*i),
            "share": round(f64::from(one.visible) / cells as f64, 4),
        });
        let part = f64::from(one.visible) / f64::from(one.covered.max(1));
        if part < 0.95 {
            entry["seen"] = json!(round(part, 2));
            entry["hidden_by"] =
                json!(one.before.iter().max_by_key(|(_, cells)| *cells).and_then(|(who, _)| name(*who)));
        }
        list.push(entry);
    }
    let [w, h] = size.map(|v| v as f32);
    for (i, one) in seen.iter().enumerate().filter(|(_, one)| one.visible == 0) {
        let place = if one.behind {
            "behind the camera"
        } else if one.rect[2] <= 0. {
            "left"
        } else if one.rect[0] >= w {
            "right"
        } else if one.rect[3] <= 0. {
            "above"
        } else if one.rect[1] >= h {
            "below"
        } else if one.covered == 0 {
            // Smaller than a cell of the grid.
            hidden.push(json!({"entity": name(i as u32), "rect": rect(one.rect, size), "distance": distance(i),
                "tiny": true}));
            continue;
        } else {
            let who = one.before.iter().max_by_key(|(_, cells)| *cells).and_then(|(who, _)| name(*who));
            hidden.push(json!({"entity": name(i as u32), "rect": rect(one.rect, size), "distance": distance(i),
                "hidden_by": who}));
            continue;
        };
        outside.push(json!({"entity": name(i as u32), "where": place}));
    }
    if list.is_empty() {
        let note = if stage.items.is_empty() {
            "no entity has a mesh"
        } else {
            "nothing of the scene is in this picture; look at it with the view `iso`"
        };
        out["note"] = note.into();
    }
    [list, hidden, outside]
}

/// Every entity on the way from the eye through a pixel, the nearest first.
pub fn pick(stage: &Stage, world: &World, eye: &Eye, size: [u32; 2], at: Vec2) -> Vec<Value> {
    let (from, way) = eye.ray(at, Vec2::new(size[0] as f32, size[1] as f32));
    let mut nearest: Vec<Option<f64>> = vec![None; stage.items.len()];
    for shell in stage.surfaces() {
        // In the space of the mesh, where lengths along the ray stay as they are.
        let back = shell.place.affine_inverse();
        let (start, way) = (back * from, back.basis * way);
        let mut triangle = |a: Vec3, b: Vec3, c: Vec3| {
            let (e, f) = (b - a, c - a);
            let across = way.cross(f);
            let area = e.dot(across);
            if area.abs() < 1e-12 {
                return;
            }
            let to = start - a;
            let u = to.dot(across) / area;
            let over = to.cross(e);
            let (v, along) = (way.dot(over) / area, f.dot(over) / area);
            if u >= 0. && v >= 0. && u + v <= 1. && along >= f64::from(eye.lens.near) {
                let known = &mut nearest[shell.owner];
                *known = Some(known.map_or(along, |old| old.min(along)));
            }
        };
        let get = |i: u32| shell.points.get(i as usize).copied().unwrap_or_default();
        if shell.surface.indices.is_empty() {
            shell.points.chunks_exact(3).for_each(|t| triangle(t[0], t[1], t[2]));
        } else {
            shell.surface.indices.chunks_exact(3).for_each(|t| triangle(get(t[0]), get(t[1]), get(t[2])));
        }
    }
    let mut hits: Vec<(f64, usize)> = nearest.iter().enumerate().filter_map(|(i, t)| Some(((*t)?, i))).collect();
    hits.sort_by(|a, b| a.0.total_cmp(&b.0));
    let entry = |(along, i): (f64, usize)| {
        json!({"entity": world.label(stage.items[i].entity), "distance": round(along, 3),
            "at": point(from + way * along)})
    };
    hits.into_iter().map(entry).collect()
}

/// No more than anybody wants to read.
fn share(lists: [Vec<Value>; 3], most: usize, out: &mut Value) {
    for (key, mut all) in ["entities", "hidden", "outside"].into_iter().zip(lists) {
        if all.is_empty() && key != "entities" {
            continue;
        }
        if all.len() > most {
            out["more"][key] = json!(all.len() - most);
            all.truncate(most);
        }
        out[key] = Value::Array(all);
    }
}

fn flat_entities(world: &World, places: &Places, picture: &Composed, flat: Flat, most: usize) -> Value {
    let [w, h] = picture.size.map(|v| v as f32);
    let all = world.all::<Transform2>().map(|(entity, _)| {
        let at = picture.place * flat.to_canvas(places.flat(world, entity, 1.).position);
        let mut entry = json!({"entity": world.label(entity), "at": [at.x.round() as i32, at.y.round() as i32]});
        if at.x < 0. || at.y < 0. || at.x > w || at.y > h {
            entry["outside"] = true.into();
        }
        entry
    });
    all.take(most).collect()
}

/// What can be read, from the first drawn to the last.
pub fn texts(composer: &mut Composer, picture: &Composed) -> Value {
    let Ok(all_fonts) = composer.fonts() else { return Value::Null };
    let mut place = picture.place;
    let mut list = Vec::new();
    for (i, one) in picture.canvas.resolved().enumerate() {
        if i >= picture.own {
            break;
        }
        match one.draw {
            Draw::Transform(own) => place = picture.place * own,
            Draw::Text { font, position, align, width, size, color, .. } if color.a > 0. && !one.text.is_empty() => {
                let measured = all_fonts.get_string_size(font, one.text, Align::Left, -1., size).unwrap_or_default();
                let shift = match align {
                    Align::Center if width > 0. => (width - measured.x) * 0.5,
                    Align::Right if width > 0. => width - measured.x,
                    _ => 0.,
                };
                let ascent = f32::from(size) * 0.95;
                let (from, to) =
                    corners(place, position + Vec2::new(shift, -ascent), Vec2::new(measured.x, measured.y));
                let title = font == fonts::TITLE;
                let mut entry = json!({"text": one.text, "rect": rect([from.x, from.y, to.x, to.y], picture.size)});
                if title {
                    entry["title"] = true.into();
                }
                // Bold letters are drawn twice.
                if list.last() != Some(&entry) {
                    list.push(entry);
                }
            }
            _ => {}
        }
    }
    Value::Array(list)
}

fn corners(place: Transform2D, at: Vec2, size: Vec2) -> (Vec2, Vec2) {
    let (a, b) = (place * at, place * (at + size));
    (Vec2::new(a.x.min(b.x), a.y.min(b.y)), Vec2::new(a.x.max(b.x), a.y.max(b.y)))
}
