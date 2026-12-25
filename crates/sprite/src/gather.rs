//! Everything of a world that a picture shows, as quads in pixels and in the order of drawing. The renderer,
//! `inspect` and `pick` all work with it, so they cannot disagree.
use crate::art::Recent;
use crate::cells::SIDE;
use crate::image::bytes;
use crate::shape::MOST_POINTS;
use crate::text::Lettering;
use crate::{
    Blend, Form, Lighting, Parallax, Picture, PixelPerfect, Shape2, Shot, Sprite, SpriteAnimation, Text2, Tilemap,
    View2,
};
use agentengine_core::{Color, Rect2, Transform2D, Vec2, jobs};
use agentengine_world::Entity;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

/// The lower bits are for the renderer, which writes the page and the mips there.
pub(crate) mod flag {
    pub const SMOOTH: u32 = 1 << 11;
    pub const KIND: u32 = 3 << 12;
    pub const SPRITE: u32 = 0;
    pub const SHAPE: u32 = 1 << 12;
    pub const TILES: u32 = 2 << 12;
    pub const LETTER: u32 = 3 << 12;
    /// Its edges do not lie along the pixels, so they need to be smoothed.
    pub const TURNED: u32 = 1 << 14;
    pub const UNLIT: u32 = 1 << 15;
    pub const SHADOWLESS: u32 = 1 << 16;
    pub const ADD: u32 = 1 << 17;
    pub const REPEAT_X: u32 = 1 << 18;
    pub const REPEAT_Y: u32 = 1 << 19;
    /// No smooth edges at all, for a picture that will be enlarged.
    pub const HARD: u32 = 1 << 21;
    /// For `inspect`: the invisible ones, which are also given when they cannot be seen.
    pub const INVISIBLE: u32 = 1 << 27;
    pub const MULTIPLY: u32 = 1 << 28;
    pub const SCREEN: u32 = 2 << 28;
    pub const BLEND: u32 = 3 << 28;
}

/// The whole image in place of a frame.
pub(crate) const WHOLE: u32 = u32::MAX;
/// A white rectangle without an image.
pub(crate) const WHITE: u32 = u32::MAX;

/// A quad. The corner is the upper left of the image, `x` goes along its width and `y` down its height.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Item {
    pub corner: Vec2,
    pub x: Vec2,
    pub y: Vec2,
    pub entity: Entity,
    pub flags: u32,
    pub tint: [u8; 4],
    /// The `id` of the picture. Of a letter: x and y in the page.
    pub picture: u32,
    /// Of the picture. Of tiles: the place in `Gathered::layers`. Of a letter: the page.
    pub frame: u32,
    /// One more than the place in `extras`. Of a letter: width and height in the page.
    pub extra: u32,
}

/// What only some quads need. See the shader for its meaning.
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(crate) struct Extra {
    pub a: [f32; 4],
    pub b: [f32; 4],
    pub colors: [[u8; 4]; 4],
}

/// Which tiles of the world an item shows.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TilesAt {
    pub entity: Entity,
    pub layer: usize,
}

/// Up to `PART` items that were gathered by one job.
#[derive(Default)]
pub(crate) struct Part {
    pub keys: Vec<u64>,
    pub items: Vec<Item>,
    extras: Vec<Extra>,
    points: Vec<[f32; 2]>,
    /// The extras whose `b[1]` counts points.
    pointed: Vec<u32>,
    /// Pictures of which the whole image is needed, for regions.
    pub whole: Vec<u32>,
    /// Where those of this part begin among all.
    pub first_extra: u32,
    /// It uses the extras of the part before it.
    follows: bool,
}
const PART: usize = 4096;
/// Entities for one job. Fewer than `PART`, because nothing gives two items.
const JOB: usize = 4096;

#[derive(Default)]
pub(crate) struct Gathered {
    pub parts: Vec<Part>,
    /// From back to front: the key, and the part and the place in it.
    pub order: Vec<(u64, u32)>,
    pub extras: Vec<Extra>,
    pub points: Vec<[f32; 2]>,
    pub layers: Vec<TilesAt>,
    pub pictures: BTreeMap<u32, Arc<Picture>>,
}

impl Gathered {
    pub fn part_of(&self, place: u32) -> usize {
        place as usize / PART
    }
    pub fn item(&self, place: u32) -> &Item {
        &self.parts[place as usize / PART].items[place as usize % PART]
    }
    pub fn extra(&self, place: u32) -> Option<&Extra> {
        let part = &self.parts[place as usize / PART];
        let extra = part.items[place as usize % PART].extra;
        (extra > 0).then(|| &self.extras[(part.first_extra + extra - 1) as usize])
    }
}

/// Memory that is used again for the next picture.
#[derive(Default)]
pub(crate) struct Pool(Mutex<Vec<Part>>, Mutex<Vec<Vec<(u64, u32)>>>);

impl Pool {
    fn part(&self) -> Part {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).pop().unwrap_or_default()
    }
    /// Two lists for `sort`.
    fn orders(&self) -> [Vec<(u64, u32)>; 2] {
        let mut kept = self.1.lock().unwrap_or_else(PoisonError::into_inner);
        [kept.pop().unwrap_or_default(), kept.pop().unwrap_or_default()]
    }
    fn keep_order(&self, mut order: Vec<(u64, u32)>) {
        order.clear();
        self.1.lock().unwrap_or_else(PoisonError::into_inner).push(order);
    }
    pub fn give_back(&mut self, gathered: Gathered) {
        let kept = self.0.get_mut().unwrap_or_else(PoisonError::into_inner);
        for mut part in gathered.parts {
            part.keys.clear();
            part.items.clear();
            part.extras.clear();
            part.points.clear();
            part.pointed.clear();
            part.whole.clear();
            part.follows = false;
            kept.push(part);
        }
        self.keep_order(gathered.order);
    }
}

/// From the world to the picture, without losing digits far from the middle of the world.
#[derive(Clone, Copy)]
pub(crate) struct Lens {
    pub view: View2,
    pub middle: Vec2,
    flat: Transform2D,
    center: Vec2,
    /// Pixels of the picture for one of the art, if everything lies on this grid.
    grid: Option<f32>,
}

impl Lens {
    pub fn new(view: View2) -> Self {
        let matrix = view.matrix();
        let snap = view.pixel_perfect == PixelPerfect::Snap;
        Self {
            view,
            middle: view.middle(),
            flat: Transform2D { origin: Vec2::ZERO, ..matrix },
            center: view.middle_of_world(),
            grid: snap.then(|| view.enlarged()),
        }
    }
    pub fn point(&self, place: Vec2) -> Vec2 {
        self.middle + self.flat.basis_xform(place - self.center)
    }
    pub fn way(&self, way: Vec2) -> Vec2 {
        self.flat.basis_xform(way)
    }
    /// On the grid of the art, if there is one.
    fn snap(&self, pixel: Vec2) -> Vec2 {
        self.grid.map_or(pixel, |grid| {
            let step = |pixel: f32, middle: f32| ((pixel - middle) / grid).round() * grid + middle;
            Vec2::new(step(pixel.x, self.middle.x), step(pixel.y, self.middle.y))
        })
    }
}

fn number(layer: i32) -> u64 {
    (layer.clamp(i16::MIN.into(), i16::MAX.into()) - i32::from(i16::MIN)) as u64
}
/// The first key that is in front of everything on a layer.
pub(crate) fn above(layer: i32) -> u64 {
    (number(layer) + 1) << 40
}
fn key(layer: i32, order: f32, by_y: Option<f32>, rank: u64) -> u64 {
    // Without a zero that is less than zero.
    let order = by_y.map_or(order, |y| order - y) + 0.;
    let bits = order.to_bits();
    // The bits of numbers go up with them, except that those below zero go the other way.
    let order = if bits >> 31 == 0 { bits | 1 << 31 } else { !bits };
    number(layer) << 40 | u64::from(order) << 8 | rank
}

/// The flags of what all things have in common.
fn flags(blend: Blend, lighting: Lighting) -> u32 {
    let blend = match blend {
        Blend::Normal => 0,
        Blend::Add => flag::ADD,
        Blend::Multiply => flag::MULTIPLY,
        Blend::Screen => flag::SCREEN,
    };
    let lighting = match lighting {
        Lighting::Lit => 0,
        Lighting::Shadowless => flag::SHADOWLESS,
        Lighting::Unlit => flag::UNLIT,
    };
    blend | lighting
}

/// Two sizes in the place of a colour.
fn pack(a: i32, b: i32) -> [u8; 4] {
    let ([a, b], [c, d]) = ((a as u16).to_le_bytes(), (b as u16).to_le_bytes());
    [a, b, c, d]
}

fn is_turned(x: Vec2, y: Vec2) -> bool {
    const LEAST: f32 = 1e-3;
    x.y.abs() > LEAST || y.x.abs() > LEAST
}

/// `Vec2` multiplies with an `f64` only.
pub(crate) trait By {
    fn by(self, factor: f32) -> Self;
}
impl By for Vec2 {
    #[inline]
    fn by(self, factor: f32) -> Self {
        Self::new(self.x * factor, self.y * factor)
    }
}

/// The smallest rectangle around a quad.
pub(crate) fn around(corner: Vec2, x: Vec2, y: Vec2) -> Rect2 {
    let low = |axis: usize| corner[axis] + x[axis].min(0.) + y[axis].min(0.);
    let position = Vec2::new(low(0), low(1));
    Rect2::new(position, Vec2::new(x.x.abs() + y.x.abs(), x.y.abs() + y.y.abs()))
}

struct Gather<'a> {
    shot: &'a Shot<'a>,
    lens: Lens,
    /// Give also what cannot be seen, and a text as one quad.
    all: bool,
    has_parallax: bool,
    visible: Rect2,
}

/// `all` is for `inspect`: what is outside or invisible comes too, and a text is one quad.
pub(crate) fn gather(shot: &Shot<'_>, view: View2, all: bool, pool: &Pool) -> Gathered {
    let world = shot.world;
    let size = Vec2::new(view.size[0] as f32, view.size[1] as f32);
    let gather = Gather {
        shot,
        lens: Lens::new(view),
        all,
        has_parallax: world.first::<Parallax>().is_some(),
        visible: Rect2::new(Vec2::ZERO, size),
    };
    let mut found = Gathered::default();

    // Tiles, then shapes, then sprites, then text. Within the same layer and order this is what is behind.
    let maps: Vec<(Entity, &Tilemap)> = world.all().collect();
    if !maps.is_empty() {
        let mut part = pool.part();
        for (entity, map) in maps {
            gather.tiles(entity, map, &mut part, &mut found.layers);
        }
        found.parts.extend(part.split());
    }
    let shapes: Vec<(Entity, &Shape2)> = world.all().collect();
    let jobs: Vec<_> = shapes.chunks(JOB).collect();
    found.parts.extend(jobs::map(&jobs, |shapes| {
        let mut part = pool.part();
        shapes.iter().for_each(|(entity, shape)| gather.shape(*entity, shape, &mut part));
        part
    }));
    let sprites: Vec<(Entity, &Sprite)> = world.all().collect();
    let jobs: Vec<_> = sprites.chunks(JOB).collect();
    let made = jobs::map(&jobs, |sprites| {
        let mut part = pool.part();
        let mut recent = Recent::default();
        sprites.iter().for_each(|(entity, sprite)| gather.sprite(*entity, sprite, &mut recent, &mut part));
        (part, recent.pictures())
    });
    for (part, pictures) in made {
        found.parts.push(part);
        found.pictures.extend(pictures.into_iter().map(|picture| (picture.id, picture)));
    }
    let texts: Vec<(Entity, &Text2)> = world.all().collect();
    if !texts.is_empty() {
        let mut letters = shot.art.letters();
        letters.begin();
        let mut part = pool.part();
        texts.iter().for_each(|(entity, text)| gather.text(*entity, text, &mut letters, &mut part));
        found.parts.extend(part.split());
    }
    let [order, mut other] = pool.orders();
    found.order = order;
    finish(&mut found, &mut other);
    pool.keep_order(other);
    found
}

/// Put together what the jobs made, and sort it. `other` is only memory.
pub(crate) fn finish(found: &mut Gathered, other: &mut Vec<(u64, u32)>) {
    let count = found.parts.iter().map(|part| part.items.len()).sum();
    found.order.reserve(count);
    let mut first_extra = 0;
    for (p, part) in found.parts.iter_mut().enumerate() {
        if !part.follows {
            first_extra = found.extras.len() as u32;
        }
        part.first_extra = first_extra;
        let first_point = found.points.len() as f32;
        for extra in part.pointed.drain(..) {
            part.extras[extra as usize].b[1] += first_point;
        }
        found.extras.append(&mut part.extras);
        found.points.append(&mut part.points);
        found.order.extend(part.keys.iter().enumerate().map(|(i, key)| (*key, (p * PART + i) as u32)));
    }
    sort(&mut found.order, other);
}

/// Stable, by the key. A radix sort: most pictures have few layers and orders, and equal bytes cost nothing.
fn sort(order: &mut Vec<(u64, u32)>, other: &mut Vec<(u64, u32)>) {
    if order.is_sorted_by_key(|(key, _)| *key) {
        return;
    }
    if order.len() < 256 {
        return order.sort_by_key(|(key, _)| *key);
    }
    let mut counts = vec![[0_u32; 256]; 7];
    for (key, _) in order.iter() {
        for (byte, counts) in counts.iter_mut().enumerate() {
            counts[(key >> (byte * 8) & 255) as usize] += 1;
        }
    }
    other.resize(order.len(), (0, 0));
    for (byte, counts) in counts.iter_mut().enumerate() {
        if counts.iter().any(|count| *count as usize == order.len()) {
            continue;
        }
        let mut next = 0;
        for count in counts.iter_mut() {
            next += std::mem::replace(count, next);
        }
        for entry in order.iter() {
            let place = &mut counts[(entry.0 >> (byte * 8) & 255) as usize];
            other[*place as usize] = *entry;
            *place += 1;
        }
        std::mem::swap(order, other);
    }
}

impl Part {
    fn push(&mut self, key: u64, item: Item) {
        self.keys.push(key);
        self.items.push(item);
    }
    fn extra(&mut self, extra: Extra) -> u32 {
        self.extras.push(extra);
        self.extras.len() as u32
    }
    /// With no more than `PART` items in each. The extras stay with the first one.
    pub fn split(mut self) -> Vec<Self> {
        let rest = PART.min(self.items.len());
        let (items, keys) = (self.items.split_off(rest), self.keys.split_off(rest));
        let mut parts = vec![self];
        for (items, keys) in items.chunks(PART).zip(keys.chunks(PART)) {
            parts.push(Self { items: items.to_vec(), keys: keys.to_vec(), follows: true, ..Self::default() });
        }
        parts
    }
    /// A shape in pixels, for overlays.
    pub fn drawn(&mut self, entity: Entity, form: &Form, at: Vec2, fill: Color, edge: Color, edge_width: f32) {
        let down = Transform2D::new(Vec2::new(1., 0.), Vec2::new(0., 1.), Vec2::ZERO);
        let made = shape_quad(form, down, at, fill, edge, edge_width, self);
        if let Some((corner, x, y, extra, flags)) = made {
            let tint = if extra == 0 { bytes(fill) } else { [255; 4] };
            let (picture, frame) = (WHITE, 0);
            self.push(0, Item { corner, x, y, entity, flags: flags | flag::UNLIT, tint, picture, frame, extra });
        }
    }
    /// A text in pixels, with its upper left corner at a whole pixel.
    pub fn written(&mut self, entity: Entity, text: &Text2, corner: Vec2, letters: &mut Lettering) -> Vec2 {
        let Ok(written) = letters.write(text, 1.) else { return Vec2::ZERO };
        let ones = (Vec2::new(1., 0.), Vec2::new(0., 1.));
        self.letters(0, entity, text, &written, corner.round(), ones, flag::UNLIT);
        written.size
    }
    fn letters(
        &mut self,
        key: u64,
        entity: Entity,
        text: &Text2,
        written: &crate::text::Written,
        corner: Vec2,
        (right, down): (Vec2, Vec2),
        flags: u32,
    ) {
        for letter in &written.letters {
            let tint = bytes(if letter.outline { text.outline } else { text.color });
            let pack = |a: u16, b: u16| u32::from(a) | u32::from(b) << 16;
            self.push(
                key,
                Item {
                    corner: corner + right.by(letter.place[0]) + down.by(letter.place[1]),
                    x: right.by(letter.size[0]),
                    y: down.by(letter.size[1]),
                    entity,
                    flags: flags | flag::LETTER,
                    tint,
                    picture: pack(letter.cut[0], letter.cut[1]),
                    frame: letter.page,
                    extra: pack(letter.cut[2], letter.cut[3]),
                },
            );
        }
    }
}

/// The quad of a shape: its corner and sides, its extra and its flags. `look` leads to pixels.
fn shape_quad(
    form: &Form,
    look: Transform2D,
    origin: Vec2,
    fill: Color,
    edge: Color,
    edge_width: f32,
    part: &mut Part,
) -> Option<(Vec2, Vec2, Vec2, u32, u32)> {
    if form.problem().is_some() {
        return None;
    }
    let (wide, high) = (look.x.length() as f32, look.y.length() as f32);
    let mean = (look.determinant().abs() as f32).sqrt();
    let turned = is_turned(look.x, look.y);
    let edge_width = edge_width.max(0.) * mean;
    let colors = [bytes(fill), if edge_width > 0. { bytes(edge) } else { bytes(fill) }, [0; 4], [0; 4]];
    // One pixel more at every side, for the smooth edge.
    let around_middle = |half: Vec2, more: f32| {
        let half_x = look.x.by(1. / wide.max(1e-9)).by(half.x + more);
        let half_y = look.y.by(1. / high.max(1e-9)).by(half.y + more);
        (origin - half_x - half_y, half_x * 2., half_y * 2.)
    };
    let (half, radius, kind) = match form {
        Form::Rect { size, corner } => {
            let half = Vec2::new(size.x * 0.5 * wide, size.y * 0.5 * high);
            let radius = (corner.max(0.) * wide.min(high)).min(half.x.min(half.y));
            if radius == 0. && !turned {
                let (corner, x, y) = around_middle(half, 0.);
                if edge_width == 0. {
                    // The same as a white sprite, and its edges are those of the pixels: two that touch
                    // have no line between them.
                    return Some((corner, x, y, 0, flag::SPRITE));
                }
                let a = [half.x, half.y, 0., edge_width];
                let extra = part.extra(Extra { a, b: [0.; 4], colors });
                return Some((corner, x, y, extra, flag::SHAPE | flag::HARD));
            }
            (half, radius, 0.)
        }
        Form::Circle { radius } if (wide - high).abs() > wide * 1e-3 => {
            (Vec2::new(radius * wide, radius * high), 0., 1.)
        }
        Form::Circle { radius } => (Vec2::splat(radius * wide), radius * wide, 0.),
        Form::Capsule { height, radius } => {
            let half = Vec2::new(radius * wide, (height * 0.5 * high).max(radius * wide));
            (half, radius * wide, 0.)
        }
        Form::Polygon(points) | Form::Line { points, .. } => {
            // In pixels at once, so any transform is right.
            let width = if let Form::Line { width, .. } = form { width * 0.5 * mean } else { 0. };
            let points: Vec<Vec2> = points.iter().take(MOST_POINTS).map(|p| look.basis_xform(*p)).collect();
            let first = Rect2::new(points[0], Vec2::ZERO);
            let bounds = points.iter().fold(first, |rect, p| rect.expand(*p)).grow(f64::from(width) + 1.);
            let middle = bounds.get_center();
            let kind = if let Form::Line { .. } = form { 3. } else { 2. };
            let b = [kind, part.points.len() as f32, points.len() as f32, width];
            part.points.extend(points.iter().map(|p| [p.x - middle.x, p.y - middle.y]));
            let half = bounds.size * 0.5;
            part.pointed.push(part.extras.len() as u32);
            let extra = part.extra(Extra { a: [half.x, half.y, 0., edge_width], b, colors });
            let (x, y) = (Vec2::new(bounds.size.x, 0.), Vec2::new(0., bounds.size.y));
            return Some((origin + bounds.position, x, y, extra, flag::SHAPE));
        }
    };
    let extra = Extra { a: [half.x, half.y, radius, edge_width], b: [kind, 0., 0., 0.], colors };
    let (corner, x, y) = around_middle(half, 1.);
    Some((corner, x, y, part.extra(extra), flag::SHAPE))
}

impl Gather<'_> {
    /// Where an entity is shown, which is not where it is if it is far away.
    fn place(&self, entity: Entity) -> (Transform2D, Option<&Parallax>) {
        let mut place = self.shot.place(entity);
        let parallax = if self.has_parallax { self.shot.world.get::<Parallax>(entity) } else { None };
        if let Some(far) = parallax {
            place.origin += self.lens.center * (Vec2::ONE - far.factor) + far.drift * self.shot.time;
        }
        (place, parallax)
    }
    fn is_out(&self, corner: Vec2, x: Vec2, y: Vec2) -> bool {
        !self.visible.intersects(around(corner, x, y))
    }
    fn hard(&self) -> u32 {
        // The grid of the picture itself: then this is the small picture of an old console.
        if self.lens.grid == Some(1.) { flag::HARD } else { 0 }
    }

    fn sprite(&self, entity: Entity, sprite: &Sprite, recent: &mut Recent, part: &mut Part) {
        if !self.all && (!sprite.visible || sprite.tint.a <= 0.) {
            return;
        }
        let picture = recent.get(self.shot.art, &sprite.image);
        // What came into the world in this tick has not been animated yet, and shows how its clip begins.
        let begins = || {
            let own = self.shot.world.get::<SpriteAnimation>(entity).filter(|own| !own.started && own.time == 0.)?;
            picture.clip(&own.clip)?.frames.first().copied()
        };
        let number = || begins().or_else(|| picture.number(&sprite.frame)).unwrap_or(0);
        let frame = if sprite.region.is_some() { WHOLE } else { number() };
        let (cut, whole, offset, own_pivot) = match (&sprite.region, picture.frames().get(frame as usize)) {
            (Some([_, _, w, h]), _) => ([*w as f32, *h as f32], [*w as f32, *h as f32], [0.; 2], picture.sheet.pivot),
            (None, Some(info)) => {
                let f = |v: [i32; 2]| v.map(|n| n as f32);
                (f([info.rect[2], info.rect[3]]), f(info.whole), f(info.offset), Some(info.pivot))
            }
            _ => return,
        };
        if cut[0] <= 0. || cut[1] <= 0. {
            return;
        }
        // Units of the world for one pixel of the image.
        let of_pixel = match (sprite.size.x, sprite.size.y) {
            (0., 0.) => Vec2::splat(1. / picture.pixels_per_unit),
            (w, 0.) => Vec2::splat(w / whole[0]),
            (0., h) => Vec2::splat(h / whole[1]),
            (w, h) => Vec2::new(w / whole[0], h / whole[1]),
        } * sprite.stretch;
        let pivot = sprite.pivot.or(own_pivot).unwrap_or(Vec2::new(0.5, 0.5));
        let mut left = (offset[0] - pivot.x * whole[0]) * of_pixel.x;
        let mut top = ((1. - pivot.y) * whole[1] - offset[1]) * of_pixel.y;
        let (mut across, mut down) = (cut[0] * of_pixel.x, -cut[1] * of_pixel.y);
        // Mirrored at the pivot, so a figure stays on its feet.
        if sprite.flip_x {
            (left, across) = (-left, -across);
        }
        if sprite.flip_y {
            (top, down) = (-top, -down);
        }
        let (place, parallax) = self.place(entity);
        let to_picture = |way: Vec2| self.lens.way(place.basis_xform(way));
        let (mut x, mut y) = (to_picture(Vec2::new(across, 0.)), to_picture(Vec2::new(0., down)));
        let mut corner = self.lens.point(place.origin) + to_picture(Vec2::new(left, top));
        let turned = is_turned(x, y);
        if !turned {
            // The corner nearest to the origin of the picture decides, so that a mirrored one lies on the same grid.
            let low = Vec2::new(x.x.min(0.), y.y.min(0.));
            corner = self.lens.snap(corner + low) - low;
        }

        let mut flags = flag::SPRITE | flags(sprite.blend, sprite.lighting) | self.hard();
        if turned {
            flags |= flag::TURNED;
        }
        let mut range = [0., 0., 1., 1.];
        if sprite.outline_width > 0. {
            // The line lies around the image, so the quad has to be larger.
            let more = sprite.outline_width.min(7.) + 1.;
            let (u, v) = (more / cut[0], more / cut[1]);
            range = [-u, -v, 1. + u, 1. + v];
        }
        if let Some(far) = parallax.filter(|far| far.repeat_x || far.repeat_y) {
            // Which part of the endless image the picture shows.
            let size = Vec2::new(self.lens.view.size[0] as f32, self.lens.view.size[1] as f32);
            let back = Transform2D::new(x, y, corner).affine_inverse() * Rect2::new(Vec2::ZERO, size);
            if far.repeat_x {
                (range[0], range[2]) = (back.position.x.floor(), back.end().x.ceil());
                flags |= flag::REPEAT_X;
            }
            if far.repeat_y {
                (range[1], range[3]) = (back.position.y.floor(), back.end().y.ceil());
                flags |= flag::REPEAT_Y;
            }
        }
        let plain = sprite.region.is_none()
            && sprite.outline_width <= 0.
            && sprite.flash.a <= 0.
            && sprite.dissolve <= 0.
            && flags & (flag::REPEAT_X | flag::REPEAT_Y) == 0;
        if range != [0., 0., 1., 1.] {
            corner += x.by(range[0]) + y.by(range[1]);
            (x, y) = (x.by(range[2] - range[0]), y.by(range[3] - range[1]));
        }
        let out = self.is_out(corner, x, y);
        if out && !self.all {
            return;
        }
        if !sprite.visible {
            flags |= flag::INVISIBLE;
        }
        let extra = if plain {
            0
        } else {
            // The shader does not see the region: the renderer makes a rectangle in the atlas from it.
            let [rx, ry, rw, rh] = sprite.region.unwrap_or_default();
            if sprite.region.is_some() && part.whole.last() != Some(&picture.id) {
                part.whole.push(picture.id);
            }
            part.extra(Extra {
                a: [sprite.outline_width.clamp(0., 7.), sprite.dissolve.clamp(0., 1.), rx as f32, ry as f32],
                b: range,
                colors: [bytes(sprite.flash), bytes(sprite.outline), bytes(sprite.dissolve_edge), pack(rw, rh)],
            })
        };
        let key = key(sprite.layer, sprite.order, sprite.by_y.then_some(place.origin.y), 2);
        let tint = bytes(sprite.tint);
        part.push(key, Item { corner, x, y, entity, flags, tint, picture: picture.id, frame, extra });
    }

    fn shape(&self, entity: Entity, shape: &Shape2, part: &mut Part) {
        let nothing = shape.fill.a <= 0. && (shape.edge.a <= 0. || shape.edge_width <= 0.);
        if !self.all && (!shape.visible || nothing) {
            return;
        }
        let (place, _) = self.place(entity);
        let look = Transform2D::new(self.lens.way(place.x), self.lens.way(place.y), Vec2::ZERO);
        // Most are outside in a large world, and only a look at their size is needed for it.
        let bounds = look * shape.form.bounds();
        let origin = self.lens.point(place.origin);
        let out = !self.visible.intersects(Rect2::new(bounds.position + origin, bounds.size).grow(1.));
        if out && !self.all {
            return;
        }
        let form = (&shape.form, shape.fill, shape.edge, shape.edge_width);
        let Some((corner, x, y, extra, own)) = shape_quad(form.0, look, origin, form.1, form.2, form.3, part) else {
            return;
        };
        let mut flags = own | flags(shape.blend, shape.lighting) | self.hard();
        if !shape.visible {
            flags |= flag::INVISIBLE;
        }
        let key = key(shape.layer, shape.order, shape.by_y.then_some(place.origin.y), 1);
        let tint = if extra == 0 { bytes(shape.fill) } else { [255; 4] };
        part.push(key, Item { corner, x, y, entity, flags, tint, picture: WHITE, frame: 0, extra });
    }

    fn tiles(&self, entity: Entity, map: &Tilemap, part: &mut Part, layers: &mut Vec<TilesAt>) {
        let (place, _) = self.place(entity);
        let (w, h) = (f64::from(map.tile_size.x), f64::from(map.tile_size.y));
        // From cells to pixels.
        let mut origin = self.lens.point(place.origin);
        let (right, up) = (self.lens.way(place.x) * w, self.lens.way(place.y) * h);
        let turned = is_turned(right, up);
        if !turned {
            origin = self.lens.snap(origin);
        }
        let look = Transform2D::new(right, up, origin);
        for (index, layer) in map.layers.iter().enumerate() {
            if layer.cells.is_empty() || !self.all && (!layer.visible || layer.tint.a <= 0.) {
                continue;
            }
            let chunks = layer.cells.chunks();
            let (mut low, mut high) = ([i32::MAX; 2], [i32::MIN; 2]);
            for (cy, cx) in chunks.keys() {
                low = [low[0].min(*cx), low[1].min(*cy)];
                high = [high[0].max(*cx), high[1].max(*cy)];
            }
            // The part of the map that can be in the picture, in whole cells.
            let back = look.affine_inverse() * self.visible.grow(1.);
            let from = [0, 1].map(|i| (back.position[i].floor() as i32).max(low[i].saturating_mul(SIDE)));
            let to = [0, 1].map(|i| (back.end()[i].ceil() as i32).min((high[i] + 1).saturating_mul(SIDE)));
            let empty = from[0] >= to[0] || from[1] >= to[1];
            let (from, to) = match (empty, self.all) {
                (true, false) => continue,
                (false, false) => (from, to),
                (_, true) => (low.map(|n| n * SIDE), high.map(|n| (n + 1).saturating_mul(SIDE))),
            };
            layers.push(TilesAt { entity, layer: index });
            let mut flags = flag::TILES | flags(Blend::Normal, layer.lighting) | self.hard();
            // Rows that touch have no smooth edges, or one would see lines between them.
            if turned && !layer.by_y {
                flags |= flag::TURNED;
            }
            if !layer.visible {
                flags |= flag::INVISIBLE;
            }
            let (tint, frame) = (bytes(layer.tint), layers.len() as u32 - 1);
            let mut push = |low: i32, high: i32, by_y: Option<f32>| {
                let size = [(from[0], to[0]), (low, high)].map(|(a, b)| (i64::from(b) - i64::from(a)) as f32);
                // The upper left corner of this part. The cells count from here, so they are exact far away.
                let corner = look * Vec2::new(from[0] as f32, high as f32);
                let (x, y) = (right * f64::from(size[0]), -up * f64::from(size[1]));
                let extra = part.extra(Extra {
                    a: [size[0], size[1], 0., 0.],
                    b: [0.; 4],
                    colors: [from[0].to_le_bytes(), high.to_le_bytes(), [0; 4], [0; 4]],
                });
                let key = key(layer.layer, layer.order, by_y, 0);
                part.push(key, Item { corner, x, y, entity, flags, tint, picture: 0, frame, extra });
            };
            // `inspect` wants to know about the layer, not about its rows.
            if layer.by_y && !self.all {
                for row in from[1]..to[1] {
                    push(row, row + 1, Some((place * Vec2::new(0., (f64::from(row) * h) as f32)).y));
                }
            } else {
                push(from[1], to[1], None);
            }
        }
    }

    fn text(&self, entity: Entity, text: &Text2, letters: &mut Lettering, part: &mut Part) {
        if text.text.is_empty() || text.size <= 0. || !self.all && (!text.visible || text.color.a <= 0.) {
            return;
        }
        let (place, _) = self.place(entity);
        let (right, down) = (self.lens.way(place.x), -self.lens.way(place.y));
        let scale = right.length().max(down.length()) as f32;
        // Too small to be a letter, and nobody can read it.
        if text.size * scale < 1. && !self.all {
            return;
        }
        let Ok(written) = letters.write(text, scale) else { return };
        // Units of the world for one pixel of the letters.
        let mut of_pixel = text.size / written.pixels;
        let turned = is_turned(right, down);
        if !turned && written.pixels < 32. && (of_pixel * scale - 1.).abs() < 0.12 {
            // Letters of whole pixels are sharp. The size is then not right by less than half a pixel.
            of_pixel = 1. / scale;
        }
        let (right, down) = (right.by(of_pixel), down.by(of_pixel));
        let left_top = Vec2::new(-text.pivot.x * written.size.x, -(1. - text.pivot.y) * written.size.y);
        let mut corner = self.lens.point(place.origin) + right.by(left_top.x) + down.by(left_top.y);
        if !turned {
            corner = corner.round();
        }
        let (x, y) = (right.by(written.size.x), down.by(written.size.y));
        if self.is_out(corner - right - down, x + right * 2., y + down * 2.) && !self.all {
            return;
        }
        let key = key(text.layer, text.order, text.by_y.then_some(place.origin.y), 3);
        let flags = flags(text.blend, text.lighting) | self.hard();
        if self.all {
            let flags = flags | flag::LETTER | if text.visible { 0 } else { flag::INVISIBLE };
            let tint = bytes(text.color);
            return part.push(key, Item { corner, x, y, entity, flags, tint, picture: 0, frame: 0, extra: 0 });
        }
        part.letters(key, entity, text, &written, corner, (right, down), flags);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorted_like_the_standard_library() {
        let mut state = 1_u64;
        let mut random = || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            state >> 33
        };
        for count in [3, 300, 5000] {
            let mut order: Vec<_> = (0..count)
                .map(|i| {
                    let y = random() as f32 / 1e6 - 1000.;
                    (key(random() as i32 % 3 - 1, 0., Some(y), random() % 4), i)
                })
                .collect();
            let mut right = order.clone();
            right.sort_by_key(|(key, _)| *key);
            sort(&mut order, &mut Vec::new());
            assert_eq!(order, right);
        }
    }

    #[test]
    fn the_key_goes_from_back_to_front() {
        let keys = [
            key(-40_000, 0., None, 3),
            key(-1, 5., None, 3),
            key(0, -2., None, 0),
            key(0, -0.5, None, 0),
            key(0, -0., None, 0),
            key(0, 0., None, 1),
            key(0, 0., Some(-3.), 0),
            key(0, 1., Some(-3.), 0),
            key(1, f32::NEG_INFINITY, None, 0),
        ];
        assert!(keys.is_sorted(), "{keys:?}");
    }
}
