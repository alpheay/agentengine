//! What a game draws by itself: the canvas over the scene, and marks in space.
use crate::cursor::Cursors;
use crate::game::Spot;
use crate::grip::Grip;
use crate::look::{Camera, Sky};
use crate::places::Places;
use crate::player::{Kept, Preferences};
use crate::tuning::Tuning;
use crate::view::{Eye, View};
use agentengine_canvas::{Align, Canvas, Font, Fonts, Image, StyleBox};
use agentengine_core::{Color, Fault, Rect2, Tick, Transform3D, Vec2, Vec3};
use agentengine_reflect::Reflect;
use agentengine_world::{Entity, Transform2, World};
use std::any::Any;
use std::cell::RefCell;

/// The fonts that every canvas has.
pub mod fonts {
    use agentengine_canvas::Font;
    /// Inter, for everything that has to be read.
    pub const TEXT: Font = Font(1);
    /// Space Grotesk, for titles.
    pub const TITLE: Font = Font(2);
}

/// Lines and texts in the scene, drawn over everything.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    pub(crate) lines: Vec<(Vec3, Vec3, Color)>,
    pub(crate) labels: Vec<(Vec3, String, Color)>,
}

impl Marks {
    pub fn line(&mut self, from: Vec3, to: Vec3, color: Color) {
        self.lines.push((from, to, color));
    }
    pub fn label(&mut self, at: Vec3, text: impl Into<String>, color: Color) {
        self.labels.push((at, text.into(), color));
    }
    /// The twelve edges of a box that was turned and moved.
    pub fn cuboid(&mut self, place: Transform3D, from: Vec3, to: Vec3, color: Color) {
        let corner = |i: usize| {
            let pick = |bit: usize, a: f32, b: f32| if i >> bit & 1 == 0 { a } else { b };
            place * Vec3::new(pick(0, from.x, to.x), pick(1, from.y, to.y), pick(2, from.z, to.z))
        };
        for i in 0..8 {
            for bit in 0..3 {
                if i >> bit & 1 == 0 {
                    self.line(corner(i), corner(i | 1 << bit), color);
                }
            }
        }
    }
    /// How far a lamp reaches.
    pub(crate) fn lamp(&mut self, place: Transform3D, light: &crate::Light) {
        let place = place.orthonormalized();
        let range = f64::from(light.range);
        let color = light.color.with_alpha(0.7);
        let mut ring = |center: Vec3, x: Vec3, y: Vec3| {
            let at = |i: i32| {
                let angle = f64::from(i) * std::f64::consts::TAU / 32.;
                place * (center + x * angle.cos() + y * angle.sin())
            };
            (0..32).for_each(|i| self.line(at(i), at(i + 1), color));
        };
        let [x, y, z] = [Vec3::RIGHT, Vec3::UP, Vec3::new(0., 0., 1.)];
        match light.spot {
            None => {
                ring(Vec3::ZERO, x * range, y * range);
                ring(Vec3::ZERO, y * range, z * range);
                ring(Vec3::ZERO, z * range, x * range);
            }
            Some(degrees) => {
                let (sin, cos) = f64::from(degrees).to_radians().sin_cos();
                let end = Vec3::FORWARD * (range * cos);
                ring(end, x * (range * sin), y * (range * sin));
                for side in [x, -x, y, -y] {
                    self.line(place.origin, place * (end + side * (range * sin)), color);
                }
            }
        }
    }
    /// Metres on the ground around a place. Every tenth line is brighter.
    pub(crate) fn grid(&mut self, center: Vec3) {
        let middle = [center.x.round(), center.z.round()];
        for i in -20..=20 {
            let one = |axis: usize| {
                let at = middle[axis] + i as f32;
                (at, Color::WHITE.with_alpha(if at.rem_euclid(10.) == 0. { 0.6 } else { 0.18 }))
            };
            let ((x, first), (z, second)) = (one(0), one(1));
            self.line(Vec3::new(x, 0., middle[1] - 20.), Vec3::new(x, 0., middle[1] + 20.), first);
            self.line(Vec3::new(middle[0] - 20., 0., z), Vec3::new(middle[0] + 20., 0., z), second);
        }
    }
    pub fn axes(&mut self, place: Transform3D, length: f64) {
        let place = place.orthonormalized();
        for (axis, color) in [
            (Vec3::RIGHT, Color::rgb(0.95, 0.3, 0.25)),
            (Vec3::UP, Color::rgb(0.35, 0.85, 0.3)),
            (Vec3::new(0., 0., 1.), Color::rgb(0.3, 0.55, 1.)),
        ] {
            self.line(place.origin, place * (axis * length), color);
        }
    }
}

/// Pixels per unit of the canvas, so that at least `canvas` fits into the picture.
pub(crate) fn scale(pixels: [u32; 2], canvas: Vec2) -> f64 {
    (f64::from(pixels[0].max(1)) / canvas.x()).min(f64::from(pixels[1].max(1)) / canvas.y())
}

/// One picture. The scene with the entities comes first, then what is drawn here.
pub struct Frame<'a> {
    /// For everything that the short methods of the frame do not do.
    pub canvas: Canvas,
    /// Of the canvas. The upper left corner is zero, x goes right and y down. It is 1600 x 900 for a window
    /// of this shape, whatever its pixels, and one side is longer in another window.
    pub size: Vec2,
    /// One unit of the interface in those of the canvas. Something drawn here that is so many times this large has the
    /// size of a widget beside it, in a small window too, and for a player who likes the interface larger:
    /// `frame.text("3 / 10", at, 20. * frame.unit, Color::WHITE)`.
    pub unit: f32,
    pub tick: Tick,
    /// The moment of the picture in seconds. In a window it lies between two ticks.
    pub time: f64,
    /// How far the picture is from the tick before, 0, to the last one, 1. Always 1 for `shot`.
    pub weight: f64,
    /// The [`Game::view`](crate::Game::view) at the moment of the picture. While the mouse is captured it already
    /// has what the mouse did since the ticks. See [`View`].
    pub view: View,
    /// How far the mouse has moved and the state between the two ticks does not know yet, in the units of
    /// [`Controls::motion`](crate::Controls::motion). For what follows the mouse and is no [`View`], such as a map that is
    /// dragged. Always zero for `shot`, and while the game stands still.
    pub motion: Vec2,
    /// Where the pointer is on the canvas, for [`ray`](Self::ray) and [`ground`](Self::ground).
    pub(crate) pointer: Vec2,
    /// Where the scene is seen from: the [`Camera`](crate::Camera) of the world, or what you put here.
    pub eye: Option<Eye>,
    /// The [`Sky`] of the world, or what you put here.
    pub sky: Sky,
    /// Behind a game without a scene.
    pub background: Color,
    /// How the player wants it, with what the game says itself: `frame.preferences.shake` for a shake of your own.
    pub preferences: Preferences,
    pub(crate) kept: &'a Kept,
    pub(crate) grip: Grip,
    /// Those of the [`settings`](crate::Settings::cursors), or others for this picture, such as larger ones for a player
    /// who wants them. Only a game with cursors in its settings hides the pointer of the system.
    pub cursors: Option<&'static Tuning<Cursors>>,
    pub(crate) cursor: Option<String>,
    pub(crate) faults: Vec<Fault>,
    pub(crate) marks: Marks,
    pub(crate) overlays: &'a [String],
    pub(crate) world: Option<&'a World>,
    pub(crate) places: &'a Places,
    pub(crate) before: Option<&'a dyn Any>,
    pub(crate) images: Vec<String>,
    /// How the last flat world was shown, for the overlays.
    pub(crate) flat: Option<Flat>,
    /// How many commands belong to it. What comes later is in front of its particles.
    pub(crate) split: usize,
    pub(crate) fonts: RefCell<&'a mut Fonts>,
}

impl Frame<'_> {
    /// The state of the tick before, if [`Game::previous`](crate::Game::previous) keeps one. Draw at
    /// `before.x.lerp(self.x, frame.weight)`.
    pub fn previous<G: 'static>(&self) -> Option<&G> {
        self.before?.downcast_ref()
    }
    /// What [`Step::keep`](crate::Step::keep) has kept for the player.
    pub fn kept<T: Reflect>(&mut self, name: &str) -> Option<T> {
        self.kept.read(name).unwrap_or_else(|fault| {
            self.faults.push(fault);
            None
        })
    }
    /// What the player holds and which keys they have, for a sign in the scene that shows the right ones.
    pub fn grip(&self) -> Grip {
        self.grip.clone()
    }
    /// Show this one of the [`Cursors`](crate::Cursors) in this picture, for example a sword over an enemy. Over the
    /// interface it is that of the interface.
    pub fn cursor(&mut self, name: &str) {
        self.cursor = Some(name.into());
    }
    /// Where an entity is at the moment of the picture, with its parents.
    pub fn place(&self, entity: Entity) -> Transform3D {
        self.world.map_or(Transform3D::IDENTITY, |world| self.places.global(world, entity, self.weight))
    }
    /// The same for an entity of a flat world, without its parents.
    pub fn place2(&self, entity: Entity) -> Transform2 {
        self.world.map_or_else(Transform2::default, |world| self.places.flat(world, entity, self.weight))
    }

    /// From the eye of this picture through the pointer into the scene: a point and a direction of length 1.
    pub fn ray(&self) -> Option<(Vec3, Vec3)> {
        self.eye.as_ref().map(|eye| eye.ray(self.pointer, self.size))
    }
    /// The place on level ground of this height that is under the pointer in this picture, to show it there. What the
    /// player does with it is asked in [`Controls::ground`](crate::Controls::ground).
    pub fn ground(&self, height: f64) -> Option<Vec3> {
        self.eye.as_ref()?.ground(self.pointer, self.size, height)
    }

    /// The place of a flat world that is under the pointer in this picture, for a mark there or for
    /// [`cursor`](Self::cursor). In [`Game::controls`](crate::Game::controls) it is
    /// [`input.pointer2()`](crate::Controls::pointer2).
    pub fn pointer2(&self) -> Option<Vec2> {
        Some(self.flat?.to_world(self.pointer))
    }

    /// See the scene from here: the eye, what it looks at, and how much it sees from top to bottom in degrees.
    pub fn look(&mut self, from: Vec3, at: Vec3, fov: f32) {
        self.eye = Some(Eye::looking(from, at, Camera::fov(fov)));
    }

    /// See the scene from here, the way that a [`View`] looks: `frame.look_along(frame.view.eye(head), frame.view, 70.)`.
    pub fn look_along(&mut self, from: Vec3, view: View, fov: f32) {
        self.eye = Some(Eye::along(from, &view, Camera::fov(fov)));
    }

    /// Where a place of the scene is on the canvas, for example to draw the name of somebody over their head. `None`
    /// behind the camera, and without one.
    pub fn at(&self, place: impl Into<Spot>) -> Option<Vec2> {
        match place.into() {
            Spot::Space(place) => self.eye?.project(place, self.size),
            Spot::Flat(place) => Some(self.flat?.to_canvas(place)),
        }
    }

    /// Whether somebody wants to see this: `shot` with `overlays: ["paths"]`. A game or a library asks before
    /// it draws what only helps to find mistakes.
    pub fn overlay(&self, name: &str) -> bool {
        self.overlays.iter().any(|own| own == name)
    }
    /// A line in the scene, over everything.
    pub fn line3(&mut self, from: Vec3, to: Vec3, color: Color) {
        self.marks.line(from, to, color);
    }
    /// A text at a place of the scene.
    pub fn label(&mut self, at: Vec3, text: impl Into<String>, color: Color) {
        self.marks.label(at, text, color);
    }
    /// For a whole box or axes at once.
    pub fn marks(&mut self) -> &mut Marks {
        &mut self.marks
    }

    /// `at` is the upper left corner of the line, and `size` its height.
    pub fn text(&mut self, text: &str, at: Vec2, size: f32, color: Color) {
        self.write(fonts::TEXT, text, at, size, color, Align::Left);
    }
    /// `at` is the upper middle.
    pub fn text_centered(&mut self, text: &str, at: Vec2, size: f32, color: Color) {
        self.write(fonts::TEXT, text, at, size, color, Align::Center);
    }
    /// `at` is the upper right corner.
    pub fn text_right(&mut self, text: &str, at: Vec2, size: f32, color: Color) {
        self.write(fonts::TEXT, text, at, size, color, Align::Right);
    }
    /// How wide a text of this size is on the canvas.
    pub fn text_width(&self, text: &str, size: f32) -> f32 {
        self.width_of(fonts::TEXT, text, size)
    }
    /// The same for any font, such as `fonts::TITLE`.
    pub fn width_of(&self, font: Font, text: &str, size: f32) -> f32 {
        let size = size.round().clamp(1., 512.) as u16;
        let measured = self.fonts.borrow_mut().get_string_size(font, text, Align::Left, -1., size);
        measured.map_or(0., |size| size.x)
    }
    /// Large letters in the middle of the canvas, with a smaller line below.
    pub fn title(&mut self, title: &str, below: &str) {
        let middle = self.size * 0.5;
        self.write(fonts::TITLE, title, middle - Vec2::new(0., 90.), 96., Color::WHITE, Align::Center);
        let soft = Color::WHITE.with_alpha(0.75);
        self.write(fonts::TEXT, below, middle + Vec2::new(0., 24.), 30., soft, Align::Center);
    }
    /// A text of one line. `at` is on its upper edge, not on the line on which the letters stand: the left end, the
    /// middle or the right end, as `align` says. So a text of size 30 at the height 100 reaches from 100 to about 136.
    pub fn write(&mut self, font: Font, text: &str, at: Vec2, size: f32, color: Color, align: Align) {
        write(&mut self.canvas, font, text, at, size, color, align);
    }
    pub fn rect(&mut self, rect: Rect2, color: Color) {
        self.canvas.draw_rect(rect, color, true, -1., false);
    }
    /// With round corners.
    pub fn rounded(&mut self, rect: Rect2, radius: f32, color: Color) {
        rounded(&mut self.canvas, rect, radius, color);
    }
    pub fn circle(&mut self, center: Vec2, radius: f32, color: Color) {
        self.canvas.draw_circle(center, radius, color, true, -1., true);
    }
    pub fn line(&mut self, from: Vec2, to: Vec2, width: f32, color: Color) {
        self.canvas.draw_line(from, to, color, width, true);
    }
    /// A picture below `assets`.
    pub fn image(&mut self, file: &str, rect: Rect2, tint: Color) {
        // The size of the file does not matter for a whole picture.
        self.canvas.draw_texture_rect(&Image::new(file, 1, 1), rect, false, tint, false);
        self.images.push(file.into());
    }

    /// Draw a flat world on the canvas: `center` is in the middle, and `height` units fit from the lower to
    /// the upper edge. Y is up.
    pub fn flat(&mut self, center: Vec2, height: f64) -> Painter2<'_> {
        let flat = Flat::new(center, height, self.size);
        self.flat = Some(flat);
        Painter2 { canvas: &mut self.canvas, images: &mut self.images, split: &mut self.split, flat }
    }
    /// Draw on the flat world as the [`Camera2`](crate::sprite::Camera2) of the world shows it, for example the line
    /// along which something is aimed. A turned camera is not followed.
    pub fn over(&mut self) -> Painter2<'_> {
        let flat = self.flat.unwrap_or(Flat::new(Vec2::ZERO, 10., self.size));
        Painter2 { canvas: &mut self.canvas, images: &mut self.images, split: &mut self.split, flat }
    }
}

fn rounded(canvas: &mut Canvas, rect: Rect2, radius: f32, color: Color) {
    canvas.draw_style_box(&StyleBox { fill: color, radius: [radius; 4], ..StyleBox::default() }, rect);
}

fn write(canvas: &mut Canvas, font: Font, text: &str, at: Vec2, size: f32, color: Color, align: Align) {
    // Canvas text stands on its baseline, which lies this far below the upper edge in both fonts.
    let base = at + Vec2::new(0., size * 0.95);
    let wide = 4000.;
    let (from, width) = match align {
        Align::Left => (base, -1.),
        Align::Center => (base - Vec2::new(wide * 0.5, 0.), wide),
        Align::Right => (base - Vec2::new(wide, 0.), wide),
    };
    canvas.draw_string(font, from, text, align, width, size.round().clamp(1., 512.) as u16, color);
}

/// How a flat world lies on the canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flat {
    center: Vec2,
    middle: Vec2,
    /// Of the canvas for one of the world.
    pub scale: f64,
}

impl Flat {
    pub fn new(center: Vec2, height: f64, canvas: Vec2) -> Self {
        Self { center, middle: canvas * 0.5, scale: canvas.y() / height.max(1e-6) }
    }
    pub fn to_canvas(&self, at: Vec2) -> Vec2 {
        let d = (at - self.center) * self.scale;
        self.middle + Vec2::new(d.x, -d.y)
    }
    pub fn to_world(&self, at: Vec2) -> Vec2 {
        let d = (at - self.middle) / self.scale;
        self.center + Vec2::new(d.x, -d.y)
    }
}

/// Draws in the units of a flat world.
pub struct Painter2<'a> {
    canvas: &'a mut Canvas,
    images: &'a mut Vec<String>,
    split: &'a mut usize,
    pub flat: Flat,
}

impl Painter2<'_> {
    fn done(&mut self) {
        *self.split = self.canvas.commands.len();
    }
    pub fn circle(&mut self, center: Vec2, radius: f32, color: Color) {
        let radius = (f64::from(radius) * self.flat.scale) as f32;
        self.canvas.draw_circle(self.flat.to_canvas(center), radius, color, true, -1., true);
        self.done();
    }
    pub fn ring(&mut self, center: Vec2, radius: f32, width: f32, color: Color) {
        let [radius, width] = [radius, width].map(|v| (f64::from(v) * self.flat.scale) as f32);
        self.canvas.draw_circle(self.flat.to_canvas(center), radius, color, false, width, true);
        self.done();
    }
    pub fn line(&mut self, from: Vec2, to: Vec2, width: f32, color: Color) {
        let width = (f64::from(width) * self.flat.scale) as f32;
        self.canvas.draw_line(self.flat.to_canvas(from), self.flat.to_canvas(to), color, width, true);
        self.done();
    }
    /// Around its middle.
    pub fn rect(&mut self, center: Vec2, size: Vec2, color: Color) {
        let size = size * self.flat.scale;
        let rect = Rect2 { position: self.flat.to_canvas(center) - size * 0.5, size };
        self.canvas.draw_rect(rect, color, true, -1., false);
        self.done();
    }
    /// The same with round corners.
    pub fn rounded(&mut self, center: Vec2, size: Vec2, radius: f32, color: Color) {
        let size = size * self.flat.scale;
        let rect = Rect2 { position: self.flat.to_canvas(center) - size * 0.5, size };
        rounded(self.canvas, rect, (f64::from(radius) * self.flat.scale) as f32, color);
        self.done();
    }
    /// A shape around the place of an entity, turned and scaled with it.
    pub fn shape(&mut self, place: &Transform2, points: &[Vec2], color: Color) {
        let place = place.matrix();
        let points: Vec<Vec2> = points.iter().map(|p| self.flat.to_canvas(place * *p)).collect();
        self.canvas.draw_colored_polygon(&points, color, &[], None);
        // The polygon has hard edges.
        let mut edge = points;
        edge.extend(edge.first().copied());
        self.canvas.draw_polyline(&edge, color, 1., true);
        self.done();
    }
    /// Around its middle, `size` units high.
    pub fn text(&mut self, text: &str, at: Vec2, size: f32, color: Color) {
        let size = (f64::from(size) * self.flat.scale) as f32;
        let at = self.flat.to_canvas(at) - Vec2::new(0., size * 0.6);
        write(self.canvas, fonts::TEXT, text, at, size, color, Align::Center);
        self.done();
    }
    /// A picture below `assets` at the place of an entity. `size` is that of the picture in the world.
    pub fn image(&mut self, file: &str, place: &Transform2, size: Vec2, tint: Color) {
        let half = size * (self.flat.scale * 0.5);
        let turn = -f64::from(place.degrees).to_radians();
        self.canvas.draw_set_transform(self.flat.to_canvas(place.position), turn, place.scale);
        let rect = Rect2 { position: -half, size: half * 2. };
        self.canvas.draw_texture_rect(&Image::new(file, 1, 1), rect, false, tint, false);
        self.canvas.draw_set_transform(Vec2::ZERO, 0., Vec2::ONE);
        self.images.push(file.into());
        self.done();
    }
}

#[test]
fn a_flat_world_has_y_up_and_fits_its_height() {
    let flat = Flat::new(Vec2::new(10., 5.), 9., Vec2::new(1600., 900.));
    assert_eq!(flat.to_canvas(Vec2::new(10., 5.)), Vec2::new(800., 450.));
    assert_eq!(flat.to_canvas(Vec2::new(11., 9.5)), Vec2::new(900., 0.));
    assert_eq!(flat.to_world(Vec2::new(900., 0.)), Vec2::new(11., 9.5));
    assert_eq!(scale([800, 900], Vec2::new(1600., 900.)), 0.5);
}
