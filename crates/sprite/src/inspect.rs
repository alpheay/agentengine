//! A picture as data: what is where in it, and what lies at a point.
use crate::cells::{FLIP_X, FLIP_Y, MISSING_SET, TURN, number_of, set_of};
use crate::gather::{Gathered, Item, Pool, WHITE, WHOLE, around, flag, gather};
use crate::tilemap::Tiles;
use crate::{Form, Shape2, Shot, Sprite, Text2, Tilemap};
use agentengine_core::{Rect2, Transform2D, Vec2};
use agentengine_reflect::Reflect;
use agentengine_world::Entity;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::fmt;

/// Something that is in a picture, or could be.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Seen {
    pub entity: Entity,
    pub name: String,
    /// Which component shows it, and what: `sprite hero.png 3`.
    pub shows: String,
    /// In pixels of the picture, from its upper left corner.
    pub rect: Rect2,
    pub layer: i32,
    pub order: f32,
    pub sight: Sight,
    /// How much of it nothing else covers, from 0 to 1. It is measured on a grid of points.
    pub free: f32,
    /// The names of what covers it, those that cover most first.
    pub behind: Vec<String>,
}

/// Whether something can be seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Sight {
    Visible,
    /// Something else covers a part, or it is partly outside.
    Partly,
    /// Something else covers it.
    Hidden,
    Outside,
    /// `visible` is off, or its colour or image is transparent.
    Invisible,
}

impl fmt::Display for Seen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [x, y] = [self.rect.position.x, self.rect.position.y].map(|v| v.round());
        let [w, h] = [self.rect.size.x, self.rect.size.y].map(|v| v.round());
        write!(f, "{}: {} at {x},{y} size {w}x{h} layer {}", self.name, self.shows, self.layer)?;
        if self.order != 0. {
            write!(f, " order {}", self.order)?;
        }
        match self.sight {
            Sight::Visible => Ok(()),
            Sight::Outside => f.write_str(", outside of the picture"),
            Sight::Invisible => f.write_str(", invisible"),
            Sight::Hidden => write!(f, ", hidden behind {}", self.behind.join(", ")),
            Sight::Partly if self.behind.is_empty() => f.write_str(", partly outside"),
            Sight::Partly => write!(f, ", {:.0} % free, behind {}", self.free * 100., self.behind.join(", ")),
        }
    }
}

/// What lies at a point of a picture.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Picked {
    pub entity: Entity,
    pub name: String,
    pub shows: String,
    /// Of a tile map: the cell, and its tile as in a file.
    pub cell: Option<[i32; 2]>,
    pub tile: Option<String>,
}

impl fmt::Display for Picked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.name, self.shows)?;
        if let (Some([x, y]), Some(tile)) = (self.cell, &self.tile) {
            write!(f, ", cell {x},{y} is {tile}")?;
        }
        Ok(())
    }
}

/// Everything that a picture shows, from front to back, with what cannot be seen and why. Each entry
/// prints as one line.
pub fn inspect(shot: &Shot<'_>) -> Vec<Seen> {
    let view = shot.look();
    let found = gather(shot, view, true, &Pool::default());
    let lookup = Lookup::new(shot, &found);
    let size = Vec2::new(view.size[0] as f32, view.size[1] as f32);
    let picture = Rect2::new(Vec2::ZERO, size);
    // A grid of points is enough to know what covers what.
    let step = (size.x.max(size.y) / 256.).max(1.);
    let (columns, rows) = ((size.x / step).ceil() as usize, (size.y / step).ceil() as usize);
    let mut covers: Vec<Option<u32>> = vec![None; columns * rows];
    let point = |i: usize| (i as f32 + 0.5) * step;

    let mut seen = Vec::new();
    for (_, place) in found.order.iter().rev() {
        let item = found.item(*place);
        let mut entry = lookup.entry(*place);
        let rect = entry.rect;
        let inside = rect.intersection(picture);
        let covering = item.flags & (flag::BLEND | flag::ADD) == 0;
        if item.flags & flag::INVISIBLE != 0 || item.tint[3] == 0 && item.extra == 0 {
            entry.sight = Sight::Invisible;
        } else if !inside.has_area() {
            entry.sight = Sight::Outside;
        } else {
            let range = |low: f32, high: f32, count: usize| {
                let from = (low / step - 0.5).ceil().max(0.) as usize;
                from..((high / step - 0.5).ceil().max(0.) as usize).min(count).max(from)
            };
            let (own, free) = (Cell::new(0_u32), Cell::new(0_u32));
            let mut behind: BTreeMap<u32, u32> = BTreeMap::new();
            let mut look = |pixel: Vec2, cover: &mut Option<u32>| {
                let alpha = lookup.alpha(*place, pixel);
                if alpha < 0.05 {
                    return;
                }
                own.set(own.get() + 1);
                match cover {
                    Some(other) => *behind.entry(*other).or_default() += 1,
                    None => free.set(free.get() + 1),
                }
                if alpha > 0.9 && covering {
                    cover.get_or_insert(*place);
                }
            };
            for row in range(inside.position.y, inside.end().y, rows) {
                for column in range(inside.position.x, inside.end().x, columns) {
                    look(Vec2::new(point(column), point(row)), &mut covers[row * columns + column]);
                }
            }
            if own.get() == 0 {
                // Too small for the grid, so its middle has to do. It covers nothing.
                let middle = inside.get_center();
                let near = [middle.x, middle.y].map(|v| (v / step) as usize);
                let mut cover = covers[near[1].min(rows - 1) * columns + near[0].min(columns - 1)];
                cover = cover.filter(|other| lookup.alpha(*other, middle) > 0.9);
                look(middle, &mut cover);
            }
            let (own, free) = (own.get(), free.get());
            entry.free = if own > 0 { free as f32 / own as f32 } else { 0. };
            let mut behind: Vec<(u32, u32)> = behind.into_iter().collect();
            behind.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
            for (other, _) in behind {
                let name = shot.world.label(found.item(other).entity);
                if entry.behind.len() < 3 && !entry.behind.contains(&name) {
                    entry.behind.push(name);
                }
            }
            entry.sight = match (own, free) {
                (0, _) => Sight::Invisible,
                (_, 0) => Sight::Hidden,
                _ if free < own || !picture.grow(1.).encloses(rect) => Sight::Partly,
                _ => Sight::Visible,
            };
        }
        seen.push(entry);
    }
    seen
}

/// What lies at a point of the picture, in pixels from its upper left corner, from front to back.
/// Transparent pixels of an image do not count. Text counts with its whole rectangle.
pub fn pick(shot: &Shot<'_>, pixel: Vec2) -> Vec<Picked> {
    let view = shot.look();
    let found = gather(shot, view, true, &Pool::default());
    let lookup = Lookup::new(shot, &found);
    let mut picked = Vec::new();
    for (_, place) in found.order.iter().rev() {
        let item = found.item(*place);
        if item.flags & flag::INVISIBLE != 0 || lookup.alpha(*place, pixel) < 0.05 {
            continue;
        }
        let entry = lookup.entry(*place);
        let mut answer = Picked { entity: item.entity, name: entry.name, shows: entry.shows, cell: None, tile: None };
        if item.flags & flag::KIND == flag::TILES
            && let Some((cell, _)) = lookup.cell(*place, pixel)
        {
            let at = found.layers[item.frame as usize];
            let tile = shot.world.get::<Tilemap>(item.entity).and_then(|map| map.get(at.layer, cell));
            (answer.cell, answer.tile) = (Some(cell), tile.map(|tile| tile.to_string()));
        }
        picked.push(answer);
    }
    picked
}

/// Whose each pixel is, row by row from the top: the item in front that covers it. Texts and what only shines cover
/// nothing.
pub fn owners(shot: &Shot<'_>) -> Vec<Option<Entity>> {
    let view = shot.look();
    let found = gather(shot, view, true, &Pool::default());
    let lookup = Lookup::new(shot, &found);
    let [w, h] = view.size.map(|side| side as usize);
    let mut whose = vec![None; w * h];
    for (_, place) in found.order.iter().rev() {
        let item = found.item(*place);
        if item.flags & (flag::INVISIBLE | flag::BLEND | flag::ADD) != 0 {
            continue;
        }
        let rect = around(item.corner, item.x, item.y);
        let range = |low: f32, high: f32, side: usize| {
            let from = low.floor().max(0.) as usize;
            from..(high.ceil().max(0.) as usize).min(side).max(from)
        };
        for row in range(rect.position.y, rect.end().y, h) {
            for column in range(rect.position.x, rect.end().x, w) {
                let own = &mut whose[row * w + column];
                if own.is_none() && lookup.alpha(*place, Vec2::new(column as f32 + 0.5, row as f32 + 0.5)) > 0.5 {
                    *own = Some(item.entity);
                }
            }
        }
    }
    whose
}

/// Answers for the items of a picture.
struct Lookup<'a> {
    shot: &'a Shot<'a>,
    found: &'a Gathered,
    layers: Vec<Option<Tiles<'a>>>,
}

impl<'a> Lookup<'a> {
    fn new(shot: &'a Shot<'a>, found: &'a Gathered) -> Self {
        let tiles = |at: &crate::gather::TilesAt| {
            let map = shot.world.get::<Tilemap>(at.entity)?;
            Some(Tiles::new(map, map.layers.get(at.layer)?, shot.art))
        };
        let layers = found.layers.iter().map(tiles).collect();
        Self { shot, found, layers }
    }

    fn entry(&self, place: u32) -> Seen {
        let (world, item) = (self.shot.world, self.found.item(place));
        let mut rect = around(item.corner, item.x, item.y);
        let (mut shows, mut layer, mut order) = (String::new(), 0, 0.);
        match item.flags & flag::KIND {
            flag::TILES => {
                let index = self.found.layers[item.frame as usize].layer;
                if let Some(own) = world.get::<Tilemap>(item.entity).and_then(|map| map.layers.get(index)) {
                    shows = format!("tilemap layer {index}");
                    if !own.name.is_empty() {
                        shows += &format!(" `{}`", own.name);
                    }
                    (layer, order) = (own.layer, own.order);
                    // The quad has whole chunks, and only the tiles in it count.
                    if let (Some([x, y, w, h]), Some(extra)) = (own.cells.bounds(), self.found.extra(place)) {
                        let [left, top] = [extra.colors[0], extra.colors[1]].map(i32::from_le_bytes);
                        let (cell_x, cell_y) = (item.x / f64::from(extra.a[0]), item.y / f64::from(extra.a[1]));
                        let corner = item.corner + cell_x * f64::from(x - left) + cell_y * f64::from(top - y - h);
                        rect = around(corner, cell_x * f64::from(w), cell_y * f64::from(h));
                    }
                }
            }
            flag::LETTER => {
                if let Some(text) = world.get::<Text2>(item.entity) {
                    let short: String = text.text.chars().take(40).collect();
                    let more = if short.len() < text.text.len() { "..." } else { "" };
                    shows = format!("text2 {:?}", short + more);
                    (layer, order) = (text.layer, text.order);
                }
            }
            _ if item.picture == WHITE => {
                if let Some(shape) = world.get::<Shape2>(item.entity) {
                    let form = match shape.form {
                        Form::Rect { .. } => "rect",
                        Form::Circle { .. } => "circle",
                        Form::Capsule { .. } => "capsule",
                        Form::Polygon(_) => "polygon",
                        Form::Line { .. } => "line",
                    };
                    shows = format!("shape2 {form}");
                    (layer, order) = (shape.layer, shape.order);
                }
            }
            _ => {
                if let Some(sprite) = world.get::<Sprite>(item.entity) {
                    let picture = self.found.pictures.get(&item.picture);
                    let part = match (&sprite.region, picture) {
                        (Some(region), _) => format!(" {region:?}"),
                        (_, Some(picture)) if picture.path != sprite.image => ", which is missing".into(),
                        (_, Some(picture)) if picture.frames().len() > 1 => format!(" {}", sprite.frame.to_value()),
                        _ => String::new(),
                    };
                    shows = format!("sprite {}{}", sprite.image, part);
                    (layer, order) = (sprite.layer, sprite.order);
                }
            }
        }
        let name = world.label(item.entity);
        Seen { entity: item.entity, name, shows, rect, layer, order, sight: Sight::Visible, free: 1., behind: vec![] }
    }

    /// From 0 at the upper left corner of an item to 1 at the lower right. `None` outside.
    fn within(&self, item: &Item, pixel: Vec2) -> Option<Vec2> {
        let look = Transform2D::new(item.x, item.y, item.corner);
        if look.determinant() == 0. {
            return None;
        }
        let at = look.affine_inverse() * pixel;
        (at.x >= 0. && at.y >= 0. && at.x < 1. && at.y < 1.).then_some(at)
    }

    /// The cell of a tile layer, and the place in it from the upper left.
    fn cell(&self, place: u32, pixel: Vec2) -> Option<([i32; 2], Vec2)> {
        let at = self.within(self.found.item(place), pixel)?;
        let extra = self.found.extra(place)?;
        let (x, y) = (at.x * extra.a[0], at.y * extra.a[1]);
        let [left, top] = [extra.colors[0], extra.colors[1]].map(i32::from_le_bytes);
        Some(([left + x as i32, top - 1 - y as i32], Vec2::new(x.fract(), y.fract())))
    }

    /// How much an item covers at a pixel, from 0 to 1.
    fn alpha(&self, place: u32, pixel: Vec2) -> f32 {
        let item = self.found.item(place);
        let tint = f32::from(item.tint[3]) / 255.;
        let Some(at) = self.within(item, pixel) else { return 0. };
        let extra = self.found.extra(place);
        match (item.flags & flag::KIND, extra) {
            // Letters are full of holes, so text covers nothing.
            (flag::LETTER, _) => tint.min(0.5),
            (flag::SHAPE, Some(extra)) => {
                let size = Vec2::new(item.x.length() as f32, item.y.length() as f32);
                let middle = (at - Vec2::new(0.5, 0.5)) * size;
                let d = distance(extra, middle, &self.found.points);
                let color = if extra.a[3] > 0. && d > -extra.a[3] { 1 } else { 0 };
                if d > 0. { 0. } else { f32::from(extra.colors[color][3]) / 255. }
            }
            (flag::TILES, _) => {
                let Some((cell, at)) = self.cell(place, pixel) else { return 0. };
                let Some(tiles) = &self.layers[item.frame as usize] else { return 0. };
                let code = tiles.at(cell[0], cell[1]);
                if code == 0 || set_of(code) == usize::from(MISSING_SET) {
                    return if code == 0 { 0. } else { tint };
                }
                let picture = &tiles.pictures[set_of(code)];
                let rect = picture.frames()[number_of(code)].rect;
                let has = |bit: u32| code & bit != 0;
                let x = if has(FLIP_X) { 1. - at.x } else { at.x };
                let y = if has(FLIP_Y) { 1. - at.y } else { at.y };
                let (x, y) = if has(TURN) { (y, x) } else { (x, y) };
                let inside = |v: f32, size: i32| ((v * size as f32) as i32).clamp(0, size - 1);
                let alpha = picture.image.pixel(rect[0] + inside(x, rect[2]), rect[1] + inside(y, rect[3]))[3];
                f32::from(alpha) / 255. * tint
            }
            _ if item.picture == WHITE => tint,
            (_, extra) => {
                let Some(picture) = self.found.pictures.get(&item.picture) else { return 0. };
                let mut rect = [0, 0, picture.image.width as i32, picture.image.height as i32];
                if item.frame != WHOLE {
                    rect = picture.frames()[item.frame as usize].rect;
                }
                let mut at = at;
                if let Some(extra) = extra {
                    if item.frame == WHOLE {
                        let region = self.shot.world.get::<Sprite>(item.entity).and_then(|sprite| sprite.region);
                        rect = region.unwrap_or(rect);
                    }
                    let [u, v, end_u, end_v] = extra.b;
                    at = Vec2::new(u + at.x * (end_u - u), v + at.y * (end_v - v));
                    for (axis, bit) in [flag::REPEAT_X, flag::REPEAT_Y].into_iter().enumerate() {
                        if item.flags & bit != 0 {
                            at[axis] -= at[axis].floor();
                        }
                    }
                    if extra.a[1] >= 1. {
                        return 0.;
                    }
                }
                if at.x < 0. || at.y < 0. || at.x >= 1. || at.y >= 1. {
                    // Only its outline can be here.
                    return 0.;
                }
                let x = rect[0] + (at.x * rect[2] as f32) as i32;
                let y = rect[1] + (at.y * rect[3] as f32) as i32;
                f32::from(picture.image.pixel(x, y)[3]) / 255. * tint
            }
        }
    }
}

/// How far a pixel is outside of a shape. The same as in the shader.
fn distance(extra: &crate::gather::Extra, p: Vec2, points: &[[f32; 2]]) -> f32 {
    let [half_x, half_y, corner, _] = extra.a;
    let [kind, first, count, width] = extra.b;
    let points = || &points[first as usize..(first + count) as usize];
    let point = |p: &[f32; 2]| Vec2::new(p[0], p[1]);
    // To a line between two points.
    let to_line = |a: Vec2, b: Vec2| {
        let (from, line) = (p - a, b - a);
        let along = (from.dot(line) / line.length_squared().max(1e-12)).clamp(0., 1.);
        (from - line * along).length() as f32
    };
    match kind as i32 {
        0 => {
            let (x, y) = (p.x.abs() - half_x + corner, p.y.abs() - half_y + corner);
            Vec2::new(x.max(0.), y.max(0.)).length() as f32 + x.max(y).min(0.) - corner
        }
        1 => {
            let size = Vec2::new(half_x.max(1e-3), half_y.max(1e-3));
            let (near, slope) = ((p / size).length() as f32, (p / (size * size)).length() as f32);
            if slope == 0. { -half_x.min(half_y) } else { near * (near - 1.) / slope }
        }
        2 => {
            let points = points();
            let (mut near, mut inside) = (f32::MAX, false);
            for (i, a) in points.iter().enumerate() {
                let (a, b) = (point(a), point(&points[(i + 1) % points.len()]));
                near = near.min(to_line(a, b));
                if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                    inside = !inside;
                }
            }
            if inside { -near } else { near }
        }
        _ => {
            let points = points();
            let single = to_line(point(&points[0]), point(&points[0]));
            points.windows(2).fold(single, |near, pair| near.min(to_line(point(&pair[0]), point(&pair[1])))) - width
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Art, Camera2, Image, Parallax, Sheet};
    use agentengine_core::Color;
    use agentengine_world::{Transform2, World};

    fn stage() -> (World, Art) {
        let art = Art::default();
        // The left half is transparent.
        let half = Image::from_fn(16, 16, |x, _| if x < 8 { Color::new(0., 0., 0., 0.) } else { Color::WHITE });
        art.insert("half.png", half, Sheet::default()).unwrap();
        art.insert("ground.png", Image::from_fn(32, 16, |_, _| Color::GREEN), Sheet::grid(16, 16)).unwrap();
        let mut world = World::new();
        let eye = world.spawn("eye");
        world.insert(eye, Camera2::new(10.));
        (world, art)
    }
    fn at(x: f32, y: f32) -> Transform2 {
        Transform2::at(Vec2::new(x, y))
    }

    #[test]
    fn what_a_picture_shows() {
        let (mut world, art) = stage();
        let wall = world.spawn("wall");
        world.with(wall, at(0., 0.)).with(wall, Shape2::rect(4., 4.).layer(1));
        let coin = world.spawn("coin");
        world.with(coin, at(0.5, 0.)).with(coin, Sprite::new("half.png"));
        let hero = world.spawn("hero");
        world.with(hero, at(1.5, 0.)).with(hero, Sprite::new("half.png").layer(2));
        let far = world.spawn("far");
        world.with(far, at(50., 0.)).with(far, Shape2::circle(1.));
        let ghost = world.spawn("ghost");
        world.with(ghost, at(-4., 0.)).with(ghost, Sprite { visible: false, ..Sprite::new("half.png") });
        let sign = world.spawn("sign");
        world.with(sign, at(0., 4.)).with(sign, Text2::new("Hello", 1.));

        let shot = Shot::new(&world, &art, [200, 100]);
        let lines: Vec<String> = inspect(&shot).iter().map(Seen::to_string).collect();
        assert_eq!(lines[0], "hero: sprite half.png at 110,45 size 10x10 layer 2");
        assert_eq!(lines[1], "wall: shape2 rect at 80,30 size 40x40 layer 1, 97 % free, behind hero");
        assert!(lines[2].starts_with("sign: text2 \"Hello\" at"), "{}", lines[2]);
        assert_eq!(lines[3], "ghost: sprite half.png at 55,45 size 10x10 layer 0, invisible");
        assert_eq!(lines[4], "coin: sprite half.png at 100,45 size 10x10 layer 0, hidden behind wall");
        assert_eq!(lines[5], "far: shape2 circle at 589,39 size 22x22 layer 0, outside of the picture");

        let names = |x: f32, y: f32| pick(&shot, Vec2::new(x, y)).into_iter().map(|p| p.name).collect::<Vec<_>>();
        assert_eq!(names(117., 50.), ["hero", "wall"]);
        assert_eq!(names(112., 50.), ["wall"], "a transparent pixel is not the hero");
        assert_eq!(names(107., 50.), ["wall", "coin"]);
        assert!(names(5., 5.).is_empty());
        let whose = owners(&shot);
        let front = |x: usize, y: usize| whose[y * 200 + x].map(|entity| world.label(entity));
        assert_eq!([front(117, 50), front(112, 50)].map(Option::unwrap), ["hero", "wall"]);
        assert_eq!([front(5, 5), front(57, 50)], [None, None], "nothing, and somebody who cannot be seen");
    }

    #[test]
    fn a_tile_at_a_point() {
        let (mut world, art) = stage();
        let ground = world.spawn("ground");
        let mut map = Tilemap::new("ground.png");
        map.fill(0, [-3, -2, 6, 1], 1);
        world.with(ground, at(0., 0.)).with(ground, map);
        let bird = world.spawn("bird");
        world.with(bird, at(2.5, -1.5)).with(bird, Shape2::circle(0.2));
        let shot = Shot::new(&world, &art, [200, 100]);
        let picked = pick(&shot, Vec2::new(125., 65.));
        assert_eq!(picked[1].to_string(), "ground: tilemap layer 0, cell 2,-2 is 1");
        assert_eq!((picked.len(), picked[0].name.as_str()), (2, "bird"));
        assert!(pick(&shot, Vec2::new(135., 65.)).is_empty());
    }

    #[test]
    fn a_far_layer_repeats() {
        let (mut world, art) = stage();
        let sky = world.spawn("sky");
        world.with(sky, at(0., 0.)).with(sky, Sprite::new("half.png")).with(sky, Parallax::far(0.));
        world.get_mut::<Camera2>(world.find("eye").unwrap()).unwrap().height = 10.;
        let shot = Shot::new(&world, &art, [200, 100]);
        // Every ten pixels it starts again, and half of it is transparent.
        for (x, there) in [
            (98., false),
            (102., true),
            (107., false),
            (112., true),
            (3., true),
            (6., false),
            (188., false),
            (194., true),
        ] {
            assert_eq!(pick(&shot, Vec2::new(x, 50.)).len(), usize::from(there), "{x}");
        }
    }
}
