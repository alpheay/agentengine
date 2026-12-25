//! What cannot be seen in a game, as lines and labels for a picture.
use crate::mesh::NavMesh;
use crate::walker::from_map;
use crate::{Grid, Walker, WalkerState, ground};
use agentengine_core::{Color, Vec2, Vec3};
use agentengine_world::{Transform, Transform2, World};

/// A line in space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub from: Vec3,
    pub to: Vec3,
    pub color: Color,
}

/// A few words at a point in space.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub at: Vec3,
    pub text: String,
    pub color: Color,
}

/// Lines and labels to draw on top of a picture. Plain data, so any renderer can show it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    pub lines: Vec<Line>,
    pub labels: Vec<Label>,
}

/// Edges of the ground where nobody gets any farther.
pub(crate) const WALL: Color = Color::new(1., 0.25, 0.2, 1.);
/// Edges between two polygons.
const INNER: Color = Color::new(0.25, 0.55, 0.6, 1.);
const LINK: Color = Color::new(1., 0.85, 0.2, 1.);
const CLOSED: Color = Color::new(0.55, 0.5, 0.4, 1.);
/// Lines are drawn this far above the ground, so that it does not hide them.
pub(crate) const ABOVE: f32 = 0.05;

/// Areas get colours in the order of their names. Ground without an area has none.
fn area_color(number: usize) -> Color {
    // A step of the golden ratio keeps neighbours apart.
    Color::from_hsv((0.12 + number as f64 * 0.618).fract(), 0.65, 0.85)
}

impl Overlay {
    pub fn line(&mut self, from: Vec3, to: Vec3, color: Color) {
        self.lines.push(Line { from, to, color });
    }
    pub fn label(&mut self, at: Vec3, text: impl Into<String>, color: Color) {
        self.labels.push(Label { at, text: text.into(), color });
    }
    /// Add everything of another one.
    pub fn add(&mut self, other: Self) {
        self.lines.extend(other.lines);
        self.labels.extend(other.labels);
    }
    /// A circle on the ground.
    pub fn circle(&mut self, center: Vec3, radius: f32, color: Color) {
        let turn = |i: i32| Vec2::from_angle(f64::from(i) / 12. * std::f64::consts::TAU) * f64::from(radius);
        let point = |i: i32| center + Vec3::new(turn(i).x, 0., turn(i).y);
        (0..12).for_each(|i| self.line(point(i), point(i + 1), color));
    }
    /// A line with a head at its end.
    pub fn arrow(&mut self, from: Vec3, to: Vec3, color: Color) {
        self.line(from, to, color);
        let back = (from - to) * 0.25;
        let side = Vec3::new(-back.z, 0., back.x) * 0.6;
        self.line(to, to + back + side, color);
        self.line(to, to + back - side, color);
    }

    /// All walkers of a world: a circle in the colour of the state, the rest of the path, and an arrow for the wanted
    /// velocity, as far as the walker gets in half a second. Whoever is stuck or on a link has a label.
    ///
    /// White is idle, blue has no path yet, green moves, yellow is on a link, teal has arrived, and red is stuck.
    pub fn walkers(world: &World) -> Self {
        let mut overlay = Self::default();
        let up = Vec3::new(0., ABOVE, 0.);
        for (entity, walker) in world.all::<Walker>() {
            let on_map = world.get::<Transform2>(entity).filter(|_| !world.has::<Transform>(entity));
            let at = if let Some(Transform2 { position, .. }) = on_map {
                ground(*position, 0.)
            } else if world.has::<Transform>(entity) {
                world.global(entity).origin - Vec3::new(0., walker.lift, 0.)
            } else {
                continue;
            };
            let mut text = None;
            let color = match &walker.state {
                WalkerState::Idle => Color::new(0.9, 0.9, 0.9, 1.),
                WalkerState::Planning => Color::new(0.4, 0.5, 1., 1.),
                WalkerState::Moving => Color::new(0.35, 0.95, 0.45, 1.),
                WalkerState::Arrived => Color::new(0.2, 0.75, 0.75, 1.),
                WalkerState::Link { name, waiting } => {
                    text = Some(if *waiting { format!("waits: {name}") } else { name.clone() });
                    LINK
                }
                WalkerState::Approaching(why) => {
                    text = Some(format!("only near: {why}"));
                    Color::new(0.95, 0.75, 0.25, 1.)
                }
                WalkerState::Stuck(why) => {
                    text = Some(why.to_string());
                    WALL
                }
            };
            overlay.circle(at + up, walker.radius, color);
            let turns = walker.ahead().iter().map(|stop| stop.at + up);
            turns.fold(at + up, |from, to| {
                overlay.line(from, to, color * 0.6);
                to
            });
            let wanted = if on_map.is_some() { from_map(walker.wanted) } else { walker.wanted };
            if wanted.length() > 0.05 {
                overlay.arrow(at + up, at + up + wanted * 0.5, color);
            }
            if let Some(text) = text {
                overlay.label(at + Vec3::new(0., walker.height, 0.), text, color);
            }
        }
        overlay
    }

    /// The same overlay for a flat game: X and Y in place of the ground.
    pub fn flat(mut self) -> Self {
        let turn = |point: &mut Vec3| *point = Vec3::new(point.x, -point.z, 0.);
        self.lines.iter_mut().for_each(|line| {
            turn(&mut line.from);
            turn(&mut line.to);
        });
        self.labels.iter_mut().for_each(|label| turn(&mut label.at));
        self
    }
}

impl NavMesh {
    /// The ground that can be walked on, as polygons with their corners, for a map of a level: draw them, and the
    /// [`edges`](Self::edges) over them.
    pub fn shapes(&self) -> Vec<Vec<Vec3>> {
        let mut all = Vec::new();
        self.each_polygon(&mut |shape, _, _, _| all.push(shape.to_vec()));
        all
    }
    /// Where the ground ends, at walls and ledges, as lines.
    pub fn edges(&self) -> Vec<[Vec3; 2]> {
        let mut all = Vec::new();
        self.each_polygon(&mut |_, walls, _, _| all.extend(walls));
        all
    }

    /// The mesh as lines: walls and ledges in red, edges between polygons in teal, polygons with an area crossed in
    /// a colour of their own, and links in yellow with their names.
    pub fn overlay(&self) -> Overlay {
        let mut overlay = Overlay::default();
        let up = Vec3::new(0., ABOVE, 0.);
        self.each_polygon(&mut |shape, walls, portals, area| {
            for [from, to] in walls {
                overlay.line(*from + up, *to + up, WALL);
            }
            for (from, to) in portals {
                overlay.line(*from + up, *to + up, INNER);
            }
            if area > 1 {
                let color = area_color(area);
                let middle = shape.iter().copied().sum::<Vec3>() / shape.len() as f64;
                shape.iter().for_each(|corner| overlay.line(*corner + up, middle + up, color));
            }
        });
        for (name, link) in self.links() {
            let color = if link.open { LINK } else { CLOSED };
            let ends = [link.from, link.to].map(|end| self.nearest(end));
            let [from, to] = [ends[0].unwrap_or(link.from), ends[1].unwrap_or(link.to)];
            // An arc, so that a jump over a gap does not look like a bridge.
            let height = from.distance_to(to) as f32 * 0.2;
            let point = |i: i32| {
                let part = i as f32 / 8.;
                from.lerp(to, f64::from(part)) + Vec3::new(0., height * 4. * part * (1. - part), 0.) + up
            };
            (0..7).for_each(|i| overlay.line(point(i), point(i + 1), color));
            overlay.arrow(point(7), point(8), color);
            if link.both_ways {
                overlay.arrow(point(1), point(0), color);
            }
            for (end, at) in ends.iter().zip([from, to]) {
                if end.is_none() {
                    overlay.circle(at, 0.3, WALL);
                }
            }
            overlay.label(point(4), if link.open { name.clone() } else { format!("{name} (closed)") }, color);
        }
        overlay
    }
}

impl Grid {
    /// The grid as lines on the ground at some height. Blocked cells are crossed in red, and expensive ones have a
    /// square that is larger the more they cost. For a flat game call [`Overlay::flat`] on it.
    pub fn overlay(&self, height: f32) -> Overlay {
        let mut overlay = Overlay::default();
        let half = self.cell_size() / 2.;
        let height = height + ABOVE;
        let mut frame = |center: Vec2, half: f32, color: Color, cross: bool| {
            let corner = |x: f32, y: f32| ground(center + Vec2::new(x * half, y * half), height);
            let [a, b, c, d] = [corner(-1., -1.), corner(1., -1.), corner(1., 1.), corner(-1., 1.)];
            for (from, to) in [(a, b), (b, c), (c, d), (d, a)] {
                overlay.line(from, to, color);
            }
            if cross {
                overlay.line(a, c, color);
                overlay.line(b, d, color);
            }
        };
        let (size, step) = (Vec2::from(self.size()), f64::from(self.cell_size()));
        let middle = self.origin() + size * (step / 2.);
        for cell in self.cells() {
            match self.cost(cell) {
                0 => frame(self.center(cell), half, WALL, true),
                1 => {}
                cost => frame(self.center(cell), half * (0.3 + 0.5 * f32::from(cost) / 35.), area_color(2), false),
            }
        }
        let corner = |x: f32, y: f32| ground(middle + size * Vec2::new(x, y) * (step / 2.), height);
        let around = [corner(-1., -1.), corner(1., -1.), corner(1., 1.), corner(-1., 1.)];
        (0..4).for_each(|i| overlay.line(around[i], around[(i + 1) % 4], INNER));
        overlay
    }
}
