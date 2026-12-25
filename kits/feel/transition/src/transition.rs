//! Covers the picture, lets the game change what is behind it, and opens it again.
use agentengine_game::canvas::{Align, Canvas};
use agentengine_game::fonts;
use agentengine_game::math::{Vec2, vec2};
use agentengine_game::prelude::{Anchor, Color, Frame, Reflect, Tick, Ui};

/// What covers the picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub enum Cover {
    /// The whole picture at once.
    #[default]
    Fade,
    /// From one side to the other, and out on that other side. The angle is in degrees: 0 goes to the right, 90 up.
    Wipe { angle: f32 },
    /// A circle that closes around a point.
    Circle,
    /// Diamonds that grow one after the other, from the upper left. So many fit side by side.
    Diamonds { across: u32 },
}

/// A change from one picture to another. Keep it in the state, call `step` in each tick, and draw it.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Transition {
    pub cover: Cover,
    pub color: Color,
    /// A second colour that runs ahead of the first, as a bright edge. A transparent one leaves it out. A fade has none.
    pub accent: Color,
    /// Seconds until everything is covered.
    pub close: f64,
    /// Seconds for which it stays covered, such as for reading the title.
    pub hold: f64,
    /// Seconds until everything can be seen again.
    pub open: f64,
    /// Large letters in the middle while all is covered, such as the name of the next level.
    pub title: String,
    /// Seconds since the start. Nothing is covered before 0 and after the end.
    pub time: f64,
    /// The same one tick earlier, to draw between the ticks.
    pub before: f64,
    /// `step` has told that everything is covered.
    pub changed: bool,
}

impl Default for Transition {
    fn default() -> Self {
        Self {
            cover: Cover::Fade,
            color: Color::hex(0x0b0e14ff),
            accent: Color::hex(0xffb13dff),
            close: 0.45,
            hold: 0.1,
            open: 0.55,
            title: String::new(),
            time: IDLE,
            before: IDLE,
            changed: false,
        }
    }
}

const IDLE: f64 = -1.;
/// How far the second colour is ahead, as a part of the way.
const AHEAD: f64 = 0.035;
/// How wide an edge fades out, in units of the canvas. Enough to look smooth.
const SOFT: f64 = 1.5;

impl Transition {
    pub fn new(cover: Cover) -> Self {
        Self { cover, ..Self::default() }
    }

    /// Begin to cover the picture. In the middle of opening it closes from where it is.
    pub fn start(&mut self) {
        let opened = (self.time - self.close - self.held()) / self.open.max(1e-9);
        let from = match (self.is_running(), self.changed) {
            (false, _) => 0.,
            // It closes already.
            (true, false) => return,
            (true, true) => self.close * (1. - opened.clamp(0., 1.)),
        };
        (self.time, self.before, self.changed) = (from, from, false);
    }

    /// Begin with everything covered, for the first picture of a game.
    pub fn reveal(&mut self) {
        let from = self.close + self.held();
        (self.time, self.before, self.changed) = (from, from, true);
    }

    /// One tick. `true` comes once, when nobody can see what is behind: this is the moment to load the other scene.
    pub fn step(&mut self, seconds: f64) -> bool {
        self.before = self.time;
        if !self.is_running() {
            return false;
        }
        self.time += seconds;
        let ends = self.time >= self.close + self.held() + self.open;
        // One tick after all was covered, because pictures are drawn between this tick and the one before it.
        let now = !self.changed && (self.before >= self.close || ends);
        self.changed |= now;
        if ends {
            (self.time, self.before) = (IDLE, IDLE);
        }
        now
    }

    /// While this is so, a game can ignore the player.
    pub fn is_running(&self) -> bool {
        self.time >= 0.
    }

    /// Nothing of the picture can be seen.
    pub fn is_covered(&self) -> bool {
        self.time >= self.close && self.time <= self.close + self.held()
    }

    /// At least two ticks, so that the change behind it is never seen.
    fn held(&self) -> f64 {
        self.hold.max(Tick::DT * 2.)
    }

    /// Draw it over the scene, but below the widgets of `ui`. Call it at the end of `draw`.
    pub fn draw(&self, frame: &mut Frame) {
        self.draw_around(frame, None);
    }

    /// The same for a circle that closes around a point of the canvas, such as `frame.at(place)` of the player. Without
    /// one it is the middle.
    pub fn draw_around(&self, frame: &mut Frame, center: Option<Vec2>) {
        // The picture lies between two ticks.
        let time = self.before + (self.time - self.before) * frame.weight;
        self.paint(&mut frame.canvas, frame.size, center, time);
    }

    /// Draw it over everything, also over the widgets. Call it at the end of `ui`, instead of `draw`.
    pub fn cover(&self, ui: &mut Ui) {
        if self.is_running() {
            let size = ui.size();
            ui.anchor(Anchor::Center).id("transition").canvas(size.x, size.y, |canvas, size| {
                self.paint(canvas, size, None, self.time);
            });
        }
    }

    /// How much of the way is done, for the first colour and the one ahead of it, and whether it opens.
    fn way(&self, time: f64) -> (f64, f64, bool) {
        let ahead = if self.accent.a > 0. && self.cover != Cover::Fade { AHEAD } else { 0. };
        let part = |from: f64| ((from - ahead) / (1. - ahead), from / (1. - ahead));
        let opened = (time - self.close - self.held()) / self.open.max(1e-9);
        if opened > 0. {
            // The colour that came last goes first.
            let (late, early) = part(opened);
            return (ease(early), ease(late), true);
        }
        let (late, early) = part(time / self.close.max(1e-9));
        (ease(late), ease(early), false)
    }

    fn paint(&self, canvas: &mut Canvas, size: Vec2, center: Option<Vec2>, time: f64) {
        if time < 0. {
            return;
        }
        let (main, ahead, opens) = self.way(time);
        let shape = Shape { cover: self.cover, size, center: center.unwrap_or(size * 0.5), opens };
        if ahead != main {
            shape.paint(canvas, ahead, self.accent);
        }
        shape.paint(canvas, main, self.color);
        let covered = if opens { 1. - main } else { main };
        let seen = ((covered - 0.9) * 10.).clamp(0., 1.);
        if !self.title.is_empty() && seen > 0. {
            let light = self.color.r * 0.3 + self.color.g * 0.6 + self.color.b * 0.1;
            let ink = if light > 0.6 { Color::hex(0x14181fff) } else { Color::hex(0xf4f1eaff) };
            let height = (size.y() * 0.085).round();
            let at = vec2(0., size.y() * 0.5 + height * 0.35);
            let ink = ink.with_alpha(seen);
            canvas.draw_string(fonts::TITLE, at, &self.title, Align::Center, size.x, height as u16, ink);
        }
    }
}

/// Slow at both ends.
fn ease(part: f64) -> f64 {
    let part = part.clamp(0., 1.);
    part * part * part * (part * (part * 6. - 15.) + 10.)
}

/// One colour of a transition.
struct Shape {
    cover: Cover,
    size: Vec2,
    center: Vec2,
    opens: bool,
}

impl Shape {
    /// `way` goes from 0 to 1, while it closes and again while it opens.
    fn paint(&self, canvas: &mut Canvas, way: f64, color: Color) {
        let covered = if self.opens { 1. - way } else { way };
        if covered <= 0. {
            return;
        }
        let (w, h) = (self.size.x(), self.size.y());
        let clear = color.with_alpha(0.);
        if covered >= 1. {
            let corners = [vec2(0., 0.), vec2(w, 0.), vec2(w, h), vec2(0., h)];
            return canvas.draw_primitive(&corners, &[color; 4], &[], None);
        }
        match self.cover {
            Cover::Fade => {
                let corners = [vec2(0., 0.), vec2(w, 0.), vec2(w, h), vec2(0., h)];
                canvas.draw_primitive(&corners, &[color.with_alpha(f64::from(color.a) * covered); 4], &[], None);
            }
            Cover::Wipe { angle } => {
                let along = Vec2::from_angle(-f64::from(angle).to_radians());
                let across = vec2(-along.y(), along.x());
                // From the middle to the farthest corner, in both directions.
                let far = along.x().abs() * w * 0.5 + along.y().abs() * h * 0.5 + SOFT;
                let side = across * (w + h);
                let place = |at: f64| self.size * 0.5 + along * at;
                let edge = -far + way * 2. * far;
                let end = if self.opens { far } else { -far };
                let soft = if self.opens { -SOFT } else { SOFT };
                let band = |canvas: &mut Canvas, a: f64, b: f64, colors: [Color; 2]| {
                    let (a, b) = (place(a), place(b));
                    let [first, second] = colors;
                    canvas.draw_primitive(
                        &[a - side, a + side, b + side, b - side],
                        &[first, first, second, second],
                        &[],
                        None,
                    );
                };
                band(canvas, end, edge, [color, color]);
                band(canvas, edge, edge + soft, [color, clear]);
            }
            Cover::Circle => {
                let corner = vec2(self.center.x().max(w - self.center.x()), self.center.y().max(h - self.center.y()));
                let most = corner.length() + SOFT;
                let hole = (1. - covered) * most;
                const PARTS: usize = 96;
                let rim = |i: usize, radius: f64| {
                    self.center + Vec2::from_angle(std::f64::consts::TAU * i as f64 / PARTS as f64) * radius
                };
                // The corners between the points of the outer rim are nearer than the rim itself.
                for (near, far, inner) in [(hole, hole + SOFT, clear), (hole + SOFT, most * 1.02 + SOFT, color)] {
                    for i in 0..PARTS {
                        let ring = [rim(i, near), rim(i + 1, near), rim(i + 1, far), rim(i, far)];
                        canvas.draw_primitive(&ring, &[inner, inner, color, color], &[], None);
                    }
                }
            }
            Cover::Diamonds { across } => {
                let step = w / f64::from(across.clamp(1, 64));
                let (columns, rows) = ((w / step).ceil() as i32, (h / step).ceil() as i32);
                // Each needs this part of the way, and the last one begins when the first is done with that.
                let own = 0.45;
                for row in 0..=rows {
                    for column in 0..=columns {
                        let turn = f64::from(row + column) / f64::from((rows + columns).max(1));
                        let part = ((way - turn * (1. - own)) / own).clamp(0., 1.);
                        let radius = step * if self.opens { 1. - part } else { part };
                        if radius > 0. {
                            diamond(canvas, vec2(f64::from(column), f64::from(row)) * step, radius, color, clear);
                        }
                    }
                }
            }
        }
    }
}

fn diamond(canvas: &mut Canvas, center: Vec2, radius: f64, color: Color, clear: Color) {
    let corners = |radius: f64| {
        [vec2(0., -radius), vec2(radius, 0.), vec2(0., radius), vec2(-radius, 0.)].map(|corner| center + corner)
    };
    let (inner, outer) = (corners(radius), corners(radius + SOFT));
    canvas.draw_primitive(&inner, &[color; 4], &[], None);
    for i in 0..4 {
        let next = (i + 1) % 4;
        canvas.draw_primitive(
            &[inner[i], inner[next], outer[next], outer[i]],
            &[color, color, clear, clear],
            &[],
            None,
        );
    }
}
