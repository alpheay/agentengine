//! What lies behind a picture, drawn on top of it: names, borders, pivots, cells and lamps.
use crate::gather::{By, Gathered, Lens, Part, Pool, around, finish, flag, gather};
use crate::text::Lettering;
use crate::{Form, Light2, Occluder2, Shot, Text2, Tilemap, View2};
use agentengine_core::{Color, Fault, Rect2, Result, Transform2D, Vec2};
use agentengine_reflect::closest;
use agentengine_world::Entity;
use std::collections::BTreeSet;

/// What to draw on top of a picture. All of it is off without a change.
///
/// ```
/// # use agentengine_sprite::Overlay;
/// let overlay = Overlay::parse("names, grid").unwrap();
/// assert!(overlay.names && overlay.grid && !overlay.pivots);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Overlay {
    /// The name of every entity that shows something.
    pub names: bool,
    /// The border of every quad: green sprites, blue shapes, yellow text.
    pub bounds: bool,
    /// The place of every entity, with its axes: red is X and green is Y.
    pub pivots: bool,
    /// Lines with the units of the world.
    pub grid: bool,
    /// The cells of tile maps, with their numbers.
    pub cells: bool,
    /// The rectangles of all tags of tiles, as `Tilemap::rects` gives them.
    pub collision: bool,
    /// The reach of lamps, and what stops them.
    pub lights: bool,
}

impl Overlay {
    pub const ALL: Self =
        Self { names: true, bounds: true, pivots: true, grid: true, cells: true, collision: true, lights: true };

    /// Names with commas between them, or `all`.
    pub fn parse(text: &str) -> Result<Self> {
        let mut read = Self::default();
        for name in text.split([',', ' ']).filter(|name| !name.is_empty()) {
            match name {
                "names" => read.names = true,
                "bounds" => read.bounds = true,
                "pivots" => read.pivots = true,
                "grid" => read.grid = true,
                "cells" => read.cells = true,
                "collision" => read.collision = true,
                "lights" => read.lights = true,
                "all" => read = Self::ALL,
                other => {
                    let known = ["names", "bounds", "pivots", "grid", "cells", "collision", "lights", "all"];
                    let fix = closest(other, known.into_iter());
                    return Err(Fault::new(format!("there is no overlay `{other}`")).fix(fix));
                }
            }
        }
        Ok(read)
    }
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

struct Pen<'a> {
    part: Part,
    letters: &'a mut Lettering,
    lens: Lens,
    picture: Rect2,
    /// Where labels are already.
    labels: Vec<Rect2>,
    /// For how many there was no place.
    lost: usize,
    /// For what does not belong to an entity.
    nobody: Entity,
}

const TEXT: f32 = 12.;
const NOTHING: Color = Color::new(0., 0., 0., 0.);

impl Pen<'_> {
    /// A border along whole pixels.
    fn frame(&mut self, rect: Rect2, color: Color, fill: Color) {
        let (from, to) = (rect.position.round(), rect.end().round());
        let size = (to - from).max(Vec2::ONE);
        let rect = Rect2::new(from, size);
        if self.picture.intersects(rect) {
            self.part.drawn(self.nobody, &Form::Rect { size, corner: 0. }, rect.get_center(), fill, color, 1.);
        }
    }
    fn line(&mut self, points: Vec<Vec2>, color: Color, width: f32) {
        self.part.drawn(self.nobody, &Form::Line { points, width }, Vec2::ZERO, color, NOTHING, 0.);
    }
    /// With the first of some places that is free.
    fn label(&mut self, text: &str, color: Color, places: &[Vec2], must: bool) {
        let text = Text2 { color, outline_width: 1.5, ..Text2::new(text, TEXT) };
        let Ok(written) = self.letters.write(&text, 1.) else { return };
        let inside = |place: Vec2| {
            let end = self.picture.end() - written.size - Vec2::ONE;
            place.max(self.picture.position + Vec2::ONE).min(end)
        };
        let free = places.iter().map(|place| Rect2::new(inside(*place), written.size));
        let free = free.clone().find(|rect| self.labels.iter().all(|other| !other.intersects(*rect)));
        let Some(rect) = free.or(must.then(|| Rect2::new(inside(places[0]), written.size))) else {
            self.lost += 1;
            return;
        };
        self.part.written(self.nobody, &text, rect.position, self.letters);
        self.labels.push(rect);
    }
}

/// A colour that is always the same for a name.
fn color_of(name: &str) -> Color {
    const COLORS: [&str; 6] = ["#ff5d5d", "#ffb84d", "#c792ff", "#4dd2ff", "#ff7ad9", "#b7e05a"];
    if name == "solid" {
        return Color::html(COLORS[0]);
    }
    let sum: usize = name.bytes().map(usize::from).sum();
    Color::html(COLORS[1 + sum % (COLORS.len() - 1)])
}

/// The overlay as quads of its own, in the full size of the picture.
pub(crate) fn overlay(shot: &Shot<'_>, view: View2) -> Gathered {
    let (wanted, world) = (shot.overlay, shot.world);
    let mut found = gather(shot, view, true, &Pool::default());
    let items: Vec<_> = found.order.iter().rev().map(|(_, place)| *found.item(*place)).collect();
    let mut letters = shot.art.letters();
    let picture = Rect2::new(Vec2::ZERO, Vec2::new(view.size[0] as f32, view.size[1] as f32));
    let nobody = world.entities().next();
    let Some(nobody) = nobody else { return Gathered::default() };
    let mut pen = Pen {
        part: Part::default(),
        letters: &mut letters,
        lens: Lens::new(view),
        picture,
        labels: Vec::new(),
        lost: 0,
        nobody,
    };

    if wanted.grid {
        grid(&mut pen, view.matrix(), 1., Color::new(1., 1., 1., 0.25), Color::new(1., 1., 1., 0.9));
    }
    for (entity, map) in world.all::<Tilemap>() {
        let place = shot.place(entity);
        let look = |local: Vec2| pen.lens.point(place * local);
        let corner = look(Vec2::ZERO);
        let cell = map.tile_size;
        let (x, y) = (look(Vec2::new(cell.x, 0.)) - corner, look(Vec2::new(0., cell.y)) - corner);
        if wanted.cells {
            let tint = Color::html("#7fd7ff");
            grid(&mut pen, Transform2D::new(x, y, corner), 1., Color { a: 0.35, ..tint }, tint);
        }
        if wanted.collision {
            let sheets = map.sets.iter().map(|path| shot.art.get(path));
            let tags: BTreeSet<String> = sheets
                .flat_map(|picture| {
                    let contents = &picture.contents;
                    let terrains = contents.terrains.values().flat_map(|ground| ground.tags.iter().cloned());
                    contents.tags.keys().cloned().chain(terrains).collect::<Vec<_>>()
                })
                .collect();
            for tag in tags {
                let color = color_of(&tag);
                let mut named = false;
                for block in map.blocks(shot.art, &tag) {
                    let [left, low, width, height] = block.map(|n| n as f32);
                    let from = corner + x.by(left) + y.by(low);
                    let (x, y) = (x.by(width), y.by(height));
                    let rect = around(from, x, y);
                    if !rect.intersects(picture) {
                        continue;
                    }
                    if x.y == 0. {
                        pen.frame(rect, color, Color { a: 0.18, ..color });
                    } else {
                        pen.line(vec![from, from + x, from + x + y, from + y, from], color, 1.5);
                    }
                    if !named {
                        named = true;
                        pen.label(&tag, color, &[rect.position.max(Vec2::ZERO) + Vec2::splat(3.)], true);
                    }
                }
            }
        }
    }
    if wanted.lights {
        for (entity, occluder) in world.all::<Occluder2>() {
            let place = shot.place(entity);
            let mut points: Vec<Vec2> =
                occluder.form.corners().into_iter().map(|point| pen.lens.point(place * point)).collect();
            points.extend(points.first().copied());
            if points.len() > 1
                && points
                    .iter()
                    .skip(1)
                    .fold(Rect2::new(points[0], Vec2::ZERO), |r, p| r.expand(*p))
                    .intersects(picture)
            {
                pen.line(points, Color::html("#ff9040"), 1.5);
            }
        }
        for (entity, light) in world.all::<Light2>() {
            let place = shot.place(entity);
            let middle = pen.lens.point(place.origin);
            let radius = light.radius * view.scale;
            if !picture.grow(radius.into()).has_point(middle) {
                continue;
            }
            let color = Color { a: 0.9, ..light.color };
            let circle = Form::Circle { radius };
            pen.part.drawn(nobody, &circle, middle, NOTHING, Color { a: 0.5, ..color }, 1.);
            pen.part.drawn(nobody, &Form::Circle { radius: 4. }, middle, color, Color::BLACK, 1.);
            if light.angle < 360. {
                for side in [-0.5, 0.5] {
                    let way = Vec2::from_angle(f64::from(light.angle * side).to_radians());
                    let way = pen.lens.way(place.basis_xform(way)).normalized().by(radius);
                    pen.line(vec![middle, middle + way], Color { a: 0.5, ..color }, 1.);
                }
            }
        }
    }
    if wanted.bounds {
        for item in items.iter().filter(|item| item.flags & (flag::INVISIBLE | flag::KIND) != flag::TILES) {
            let rect = around(item.corner, item.x, item.y);
            let color = match item.flags & flag::KIND {
                flag::LETTER => "#ffe14d",
                _ if item.picture == crate::gather::WHITE => "#5da8ff",
                _ => "#59e07a",
            };
            if rect.intersects(picture) {
                pen.frame(rect, Color::html(color), NOTHING);
            }
        }
    }
    let mut known = BTreeSet::new();
    let first = |entity: Entity, known: &mut BTreeSet<Entity>| known.insert(entity);
    if wanted.pivots {
        for item in items.iter().filter(|item| first(item.entity, &mut known)) {
            let place = shot.place(item.entity);
            let middle = pen.lens.point(place.origin);
            if !picture.grow(12.).has_point(middle) {
                continue;
            }
            for (way, color) in [(place.x, "#ff5050"), (place.y, "#50ff70")] {
                let way = pen.lens.way(way).normalized().by(12.);
                pen.line(vec![middle, middle + way], Color::html(color), 2.);
            }
            pen.part.drawn(nobody, &Form::Circle { radius: 3. }, middle, Color::WHITE, Color::BLACK, 1.);
        }
        known.clear();
    }
    if wanted.names {
        for item in &items {
            let rect = around(item.corner, item.x, item.y);
            // Everybody sees where a map is.
            let map = item.flags & flag::KIND == flag::TILES;
            if map || !rect.intersects(picture) || !first(item.entity, &mut known) {
                continue;
            }
            let (low, high) = (rect.position, rect.end());
            let places = [
                Vec2::new(low.x, low.y - TEXT - 4.),
                Vec2::new(low.x, high.y + 1.),
                Vec2::new(high.x + 3., low.y),
                low + Vec2::splat(2.),
                Vec2::new(low.x, low.y - 2. * TEXT - 6.),
            ];
            pen.label(&world.label(item.entity), Color::WHITE, &places, false);
        }
        if pen.lost > 0 {
            let text = format!("{} more names have no place", pen.lost);
            pen.label(&text, Color::html("#ffb84d"), &[Vec2::splat(4.)], true);
        }
    }
    let part = pen.part;
    drop(letters);
    found = Gathered::default();
    found.parts = part.split();
    finish(&mut found, &mut Vec::new());
    found
}

/// Lines at whole numbers of a grid, with the numbers at the border of the picture. `look` leads from the
/// grid to the picture. If they were too close, only every second, fifth or tenth one is drawn.
fn grid(pen: &mut Pen<'_>, look: Transform2D, least: f32, line: Color, text: Color) {
    let size = look.x.length().min(look.y.length()) as f32;
    if size <= 0. || look.determinant() == 0. {
        return;
    }
    let (mut step, mut next) = (least, [2., 2.5, 2.].into_iter().cycle());
    while step * size < 28. {
        step *= next.next().unwrap_or(2.);
    }
    let seen = look.affine_inverse() * pen.picture;
    for axis in 0..2 {
        let (from, to) = ((seen.position[axis] / step).ceil() as i64, (seen.end()[axis] / step).floor() as i64);
        for i in from..=to {
            let at = i as f32 * step;
            let point = |across: f32| {
                let place = if axis == 0 { Vec2::new(at, across) } else { Vec2::new(across, at) };
                look * place
            };
            let (a, b) = (point(seen.position[1 - axis]), point(seen.end()[1 - axis]));
            let color = if i == 0 { Color { a: (line.a * 2.5).min(1.), ..line } } else { line };
            if a.x == b.x || a.y == b.y {
                // One sharp pixel wide.
                let (a, b) = (a.min(b).floor(), a.max(b).floor());
                let size = (b - a).max(Vec2::ONE);
                let rect = Rect2::new(a, size);
                pen.part.drawn(pen.nobody, &Form::Rect { size, corner: 0. }, rect.get_center(), color, NOTHING, 0.);
            } else {
                pen.line(vec![a, b], color, 1.);
            }
            // The numbers of X stand below, those of Y at the left.
            let end = pen.picture.end();
            let place = if axis == 0 { Vec2::new(a.x + 3., end.y - TEXT - 4.) } else { Vec2::new(3., a.y - TEXT - 4.) };
            if pen.picture.has_point(place) {
                pen.label(&format!("{at}"), text, &[place], false);
            }
        }
    }
    // A number that has no place is no loss.
    pen.lost = 0;
}
