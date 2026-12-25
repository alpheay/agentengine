//! A race track from a line of text: `start, straight, left, jump, ..` becomes a road that closes, with barriers, a
//! gate, stands and boxes, and with the line that the drivers of the computer follow.
//!
//! [`Track`] makes its parts when a scene is loaded. [`step`] is only for [`ItemBox`].
use super::car::Car;
use agentengine_game::math::real;
use agentengine_game::prelude::*;
use agentengine_game::reflect::closest;
use agentengine_game::world::{Maker, Parts, Spot};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

pub fn types(types: &mut Types) {
    types.add_maker::<Track>();
    types.add::<ItemBox>();
}

/// How wide the road is between its white lines, and from one level to the next, in metres.
pub const WIDTH: f32 = 9.;
pub const RISE: f32 = 6.;
/// Of the road over the ground.
const TOP: f32 = 0.08;
/// Half of the road with its edges, and how far away the barriers stand.
const HALF: f32 = 5.6;
const RAIL: f32 = 5.95;
/// All pieces are so many of these long, in metres.
const UNIT: f32 = 10.;
/// More pieces are a mistake.
const MOST: usize = 400;

/// A race track. The lap begins at the entity and goes to -Z.
///
/// `way` names the pieces one after another, with commas or in lines: `straight` (20 m), `short` (10 m), `left` and
/// `right` (a quarter of a circle with a radius of 20 m), `tight left` (10 m), `wide left` (40 m), `swerve left` (40 m to
/// the front and 10 m to the side), `up` and `down` (6 m in 40 m, for a bridge over the road), `bump` and `jump`
/// (40 m). Straight pieces with something on them: `boost`, `boxes`, `cones`, `gate`, and `stands`, `stands left`.
/// A number says how often: `3 straight`.
///
/// A `terrain` below it becomes level along the road, at the height of this entity, and keeps its plants away.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Track {
    pub way: String,
    /// It comes back to its start. Without this it is a way from one place to another.
    pub closed: bool,
    /// `asphalt`, `dirt`, `ice` or `toy`, or a picture of your own in `textures/track/`.
    pub kind: String,
    /// What the tyres are on. Without it the `kind` says it. `sand`, `snow` and `ice` make cars slow or let them slide.
    pub surface: String,
    pub rails: Rails,
    /// Boards with arrows outside of curves, and a gate over the start.
    pub signs: bool,
}

/// Where barriers stand. A road in the air always has them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Rails {
    None,
    /// Outside of curves.
    #[default]
    Curves,
    All,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            way: String::new(),
            closed: true,
            kind: "asphalt".into(),
            surface: String::new(),
            rails: Rails::Curves,
            signs: true,
        }
    }
}

/// A box with something in it for whoever drives through. It is gone for a while then.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct ItemBox {
    /// Seconds until it is back.
    #[reflect(min = 0)]
    pub again: f32,
    pub sound: String,
    /// Ticks since somebody took it.
    #[reflect(memory)]
    pub ticks: u64,
    #[reflect(memory)]
    pub home: Option<Transform>,
}

impl Default for ItemBox {
    fn default() -> Self {
        Self { again: 4., sound: "power".into(), ticks: 0, home: None }
    }
}

/// Which car took which box.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Taken {
    pub car: Entity,
    pub item_box: Entity,
}

/// Once in each `step`, before `step.physics`: turns the boxes, and tells who has taken one. What is in it is up to you.
pub fn step<C>(world: &mut World, step: &mut Step<C>) -> Vec<Taken> {
    let mut taken = Vec::new();
    if step.is_frozen(world) {
        return taken;
    }
    let cars: Vec<(Entity, Vec3)> = world.all::<Car>().map(|(car, _)| (car, world.global(car).origin)).collect();
    let boxes: Vec<(Entity, Vec3)> = world.all::<ItemBox>().map(|(it, _)| (it, world.global(it).origin)).collect();
    for (item_box, at) in boxes {
        let near = cars.iter().find(|(_, car)| (*car - at).length() < 2.1);
        let Some(place) = world.get::<Transform>(item_box).copied() else { continue };
        let Some(own) = world.get_mut::<ItemBox>(item_box) else { continue };
        let home = *own.home.get_or_insert(place);
        let mut now = home;
        let wait = (f64::from(own.again) / Tick::DT) as u64;
        if own.ticks > 0 {
            own.ticks += 1;
            // It is still there, but too small to be seen, and grows in the last moments.
            let grown = 1. - wait.saturating_sub(own.ticks) as f32 / 15.;
            now.scale = home.scale * f64::from(grown.clamp(0.001, 1.));
            if own.ticks >= wait {
                own.ticks = 0;
            }
        } else if let Some((car, _)) = near {
            own.ticks = 1;
            let sound = own.sound.clone();
            now.scale = home.scale * 0.001;
            taken.push(Taken { car: *car, item_box });
            step.cut(item_box);
            if !sound.is_empty() {
                step.sound(&sound, at);
            }
        }
        let own_time = step.time + f64::from(home.position.x + home.position.z) * 0.13;
        now.position.y += 0.12 * real::sin(own_time * 2.4) as f32;
        now.rotation = home.rotation * Quat::from_axis_angle(Vec3::UP, (own_time * 1.5) % TAU);
        world.insert(item_box, now);
    }
    taken
}

// --- Pieces --------------------------------------------------------------------------------------------------------

/// How a piece goes. The side is 1 for left and -1 for right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    /// So many times 10 m.
    Straight(i32),
    /// The radius in tens of metres.
    Curve(i32, i32),
    Swerve(i32),
    /// 1 goes up, -1 goes down.
    Slope(i32),
    Bump,
}

/// What stands on a straight piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Extra {
    None,
    Jump,
    Boost,
    Boxes,
    Cones,
    Gate,
    /// At the left and at the right.
    Stands(bool, bool),
}

/// Where a piece begins, in tens of metres. The turn counts quarters to the left, and the level from the ground.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Pose {
    x: i32,
    z: i32,
    turn: i32,
    level: i32,
}

/// To the front and to the left, for each turn: to -Z, -X, +Z and +X.
const AHEAD: [[i32; 2]; 4] = [[0, -1], [-1, 0], [0, 1], [1, 0]];

impl Pose {
    fn moved(self, ahead: i32, left: i32) -> Self {
        let [fx, fz] = AHEAD[self.turn as usize];
        let [lx, lz] = AHEAD[(self.turn as usize + 1) % 4];
        Self { x: self.x + fx * ahead + lx * left, z: self.z + fz * ahead + lz * left, ..self }
    }
    fn after(self, form: Form) -> Self {
        match form {
            Form::Straight(long) => self.moved(long, 0),
            Form::Curve(radius, side) => {
                let to = self.moved(radius, radius * side);
                Self { turn: (to.turn + side).rem_euclid(4), ..to }
            }
            Form::Swerve(side) => self.moved(4, side),
            Form::Slope(up) => Self { level: self.level + up, ..self.moved(4, 0) },
            Form::Bump => self.moved(2, 0),
        }
    }
    /// The same place, seen by somebody who comes back.
    fn back(self) -> Self {
        Self { turn: (self.turn + 2) % 4, ..self }
    }
    fn degrees(self) -> f32 {
        90. * self.turn as f32
    }
    fn place(self) -> Vec3 {
        Vec3::new(self.x as f32 * UNIT, self.level as f32 * RISE, self.z as f32 * UNIT)
    }
    /// A place that is seen from here: to the right, up, and back.
    fn at(self, right: f32, up: f32, back: f32) -> Vec3 {
        self.place() + Vec3::new(right, up, back).rotated(Vec3::UP, f64::from(self.turn) * FRAC_PI_2)
    }
}

impl Form {
    /// The model, and the end at which it is laid: a curve to the right is one to the left from its other end.
    fn model(self) -> (&'static str, bool) {
        match self {
            Self::Straight(1) => ("short", false),
            Self::Straight(_) => ("straight", false),
            Self::Curve(1, side) => ("tight", side < 0),
            Self::Curve(2, side) => ("left", side < 0),
            Self::Curve(_, side) => ("wide", side < 0),
            Self::Swerve(1) => ("swerve-left", false),
            Self::Swerve(_) => ("swerve-right", false),
            Self::Slope(up) => ("up", up < 0),
            Self::Bump => ("bump", false),
        }
    }
    fn long(self) -> f32 {
        match self {
            Self::Straight(long) => long as f32 * UNIT,
            Self::Curve(radius, _) => radius as f32 * UNIT * FRAC_PI_2 as f32,
            Self::Swerve(_) => 42.,
            Self::Slope(_) => 41.,
            Self::Bump => 20.,
        }
    }
    /// A point of its middle line, from 0 to 1, and how far it has turned to the left there, in radians.
    fn point(self, share: f64) -> (Vec3, f64) {
        let soft = share * share * (3. - 2. * share);
        let along = |long: f64, side: f64, up: f64| Vec3::new(side as f32, up as f32, (-long * share) as f32);
        match self {
            Self::Straight(long) => (along(f64::from(long) * 10., 0., 0.), 0.),
            Self::Curve(radius, side) => {
                let (radius, side) = (f64::from(radius) * 10., f64::from(side));
                let angle = share * FRAC_PI_2;
                let (sin, cos) = (real::sin(angle), real::cos(angle));
                (Vec3::new((-side * radius * (1. - cos)) as f32, 0., (-radius * sin) as f32), side * angle)
            }
            Self::Swerve(side) => {
                let slope = 10. * 6. * share * (1. - share) / 40.;
                (along(40., -10. * f64::from(side) * soft, 0.), f64::from(side) * real::atan(slope))
            }
            Self::Slope(up) => (along(40., 0., f64::from(RISE) * soft * f64::from(up)), 0.),
            Self::Bump => {
                let wave = real::sin(share * PI);
                (along(20., 0., 1.2 * wave * wave), 0.)
            }
        }
    }
    /// How many straight parts stand for it.
    fn parts(self) -> usize {
        match self {
            Self::Straight(_) => 1,
            Self::Curve(1, _) => 10,
            Self::Curve(2, _) => 14,
            Self::Curve(..) => 24,
            Self::Swerve(_) => 20,
            Self::Slope(_) => 18,
            Self::Bump => 14,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Piece {
    form: Form,
    extra: Extra,
    pose: Pose,
    /// The line and the letter in the text.
    word: (usize, usize),
}

/// A place on the middle line.
#[derive(Clone, Copy, Debug)]
struct Point {
    at: Vec3,
    /// How far it has turned to the left, in radians.
    turn: f64,
}

impl Point {
    /// So far to the right of it and so high over it.
    fn beside(&self, right: f32, up: f32) -> Vec3 {
        let (sin, cos) = (real::sin(self.turn) as f32, real::cos(self.turn) as f32);
        self.at + Vec3::new(right * cos, up, -right * sin)
    }
}

impl Piece {
    fn points(&self, count: usize) -> Vec<Point> {
        let own = f64::from(self.pose.turn) * FRAC_PI_2;
        let point = |i: usize| {
            let (at, turn) = self.form.point(i as f64 / count as f64);
            Point { at: self.pose.place() + at.rotated(Vec3::UP, own), turn: turn + own }
        };
        (0..=count).map(point).collect()
    }
    /// The word for it.
    fn name(&self) -> &'static str {
        let is_it = |name: &&&str| piece(name) == Some((self.form, self.extra));
        WORDS.iter().find(is_it).copied().unwrap_or("straight")
    }
    fn is_high(&self) -> bool {
        self.pose.level > 0 || matches!(self.form, Form::Slope(_))
    }
}

const WORDS: [&str; 21] = [
    "straight",
    "short",
    "left",
    "right",
    "tight left",
    "tight right",
    "wide left",
    "wide right",
    "swerve left",
    "swerve right",
    "up",
    "down",
    "bump",
    "jump",
    "boost",
    "boxes",
    "cones",
    "gate",
    "stands",
    "stands left",
    "stands right",
];

/// What a word means. A start is a straight piece like others: the lap always begins with the first one.
fn piece(word: &str) -> Option<(Form, Extra)> {
    let long = Form::Straight(2);
    Some(match word {
        "straight" | "start" => (long, Extra::None),
        "short" => (Form::Straight(1), Extra::None),
        "left" => (Form::Curve(2, 1), Extra::None),
        "right" => (Form::Curve(2, -1), Extra::None),
        "tight left" => (Form::Curve(1, 1), Extra::None),
        "tight right" => (Form::Curve(1, -1), Extra::None),
        "wide left" => (Form::Curve(4, 1), Extra::None),
        "wide right" => (Form::Curve(4, -1), Extra::None),
        "swerve left" => (Form::Swerve(1), Extra::None),
        "swerve right" => (Form::Swerve(-1), Extra::None),
        "up" => (Form::Slope(1), Extra::None),
        "down" => (Form::Slope(-1), Extra::None),
        "bump" => (Form::Bump, Extra::None),
        "jump" => (Form::Straight(4), Extra::Jump),
        "boost" => (long, Extra::Boost),
        "boxes" => (long, Extra::Boxes),
        "cones" => (long, Extra::Cones),
        "gate" => (long, Extra::Gate),
        "stands" => (long, Extra::Stands(true, true)),
        "stands left" => (long, Extra::Stands(true, false)),
        "stands right" => (long, Extra::Stands(false, true)),
        _ => return None,
    })
}

struct Mistake {
    word: (usize, usize),
    cause: String,
    fix: String,
}

impl Mistake {
    fn new(word: (usize, usize), cause: impl Into<String>, fix: impl Into<String>) -> Self {
        Self { word, cause: cause.into(), fix: fix.into() }
    }
}

/// All pieces of a text, one behind the other.
fn read(way: &str) -> std::result::Result<Vec<Piece>, Vec<Mistake>> {
    let (mut pieces, mut mistakes) = (Vec::new(), Vec::new());
    let mut pose = Pose::default();
    for (row, line) in way.lines().enumerate() {
        let mut column = 0;
        for part in line.split(',') {
            let word = (row, column + part.chars().take_while(|letter| letter.is_whitespace()).count());
            column += part.chars().count() + 1;
            let mut words: Vec<&str> = part.split_whitespace().collect();
            if words.is_empty() {
                continue;
            }
            let mut count = 1;
            for i in [0, words.len() - 1] {
                if let Some(number) = words.get(i).and_then(|text| text.trim_matches('x').parse::<usize>().ok()) {
                    (count, _) = (number, words.remove(i));
                    break;
                }
            }
            let text = words.join(" ");
            let Some((form, extra)) = piece(&text) else {
                let fix = format!("{} Between two pieces is a comma", closest(&text, WORDS.iter().copied()));
                mistakes.push(Mistake::new(word, format!("there is no piece `{text}`"), fix));
                continue;
            };
            for _ in 0..count.min(MOST) {
                pieces.push(Piece { form, extra, pose, word });
                pose = pose.after(form);
                if pose.level < 0 && mistakes.is_empty() {
                    let cause = "the road goes below the ground here";
                    mistakes.push(Mistake::new(word, cause, "write an `up` before it"));
                }
            }
        }
    }
    if pieces.len() > MOST {
        let cause = format!("{} pieces are too many", pieces.len());
        mistakes = vec![Mistake::new((0, 0), cause, format!("use at most {MOST}"))];
    }
    if mistakes.is_empty() { Ok(pieces) } else { Err(mistakes) }
}

fn end(pieces: &[Piece]) -> Pose {
    pieces.last().map_or_else(Pose::default, |last| last.pose.after(last.form))
}

/// Two pieces that are in each other's way.
fn crash(pieces: &[Piece], is_closed: bool) -> Option<(usize, usize)> {
    let (mut points, mut far) = (Vec::new(), 0_f32);
    for (i, piece) in pieces.iter().enumerate() {
        let count = (piece.form.long() / 5.).ceil() as usize;
        for (k, point) in piece.points(count).iter().enumerate().take(count) {
            points.push((i, far + piece.form.long() * k as f32 / count as f32, point.at));
        }
        far += piece.form.long();
    }
    for (a, one) in points.iter().enumerate() {
        for other in &points[a + 1..] {
            let along = other.1 - one.1;
            let along = if is_closed { along.min(far - along) } else { along };
            let way = other.2 - one.2;
            if along > 26. && way.y.abs() < 4.5 && Vec3::new(way.x, 0., way.z).length() < 11.4 {
                return Some((one.0, other.0));
            }
        }
    }
    None
}

/// What to add in the middle of a track that ends beside its start but already looks the right way.
fn longer(pieces: &[Piece]) -> Option<String> {
    let to = end(pieces);
    if to.turn != 0 || to.level != 0 {
        return None;
    }
    let mut all = pieces.to_vec();
    let mut told = Vec::new();
    // To the left (1), to the right (3), to the front (0) and back (2).
    for (turn, count) in [(1, to.x), (3, -to.x), (0, to.z), (2, -to.z)].into_iter().filter(|(_, count)| *count > 0) {
        let add = |at: usize| {
            let mut longer = all[..at].to_vec();
            let words = std::iter::repeat_n(Form::Straight(2), count as usize / 2);
            for form in words.chain((count % 2 == 1).then_some(Form::Straight(1))) {
                longer.push(Piece { form, extra: Extra::None, pose: end(&longer), word: (0, 0) });
            }
            for piece in &all[at..] {
                longer.push(Piece { pose: end(&longer), ..*piece });
            }
            longer
        };
        let places = (1..=all.len()).filter(|at| end(&all[..*at]).turn == turn);
        // The last such place is the easiest to find in the text.
        let at = places.rev().find(|at| crash(&add(*at), end(&add(*at)) == Pose::default()).is_none())?;
        let text = match (count / 2, count % 2) {
            (0, _) => "short".to_owned(),
            (1, 0) => "straight".to_owned(),
            (many, 0) => format!("{many} straight"),
            (1, _) => "straight, short".to_owned(),
            (many, _) => format!("{many} straight, short"),
        };
        told.push(format!("add `{text}` after piece {at}, `{}`", all[at - 1].name()));
        all = add(at);
    }
    (!told.is_empty()).then(|| told.join(", then "))
}

/// Pieces that lead from a pose to the start, few of them, and without a crash if there are such.
fn way_home(pieces: &[Piece]) -> Option<String> {
    const STEPS: [&str; 12] = [
        "straight",
        "left",
        "right",
        "short",
        "tight left",
        "tight right",
        "wide left",
        "wide right",
        "swerve left",
        "swerve right",
        "up",
        "down",
    ];
    fn search(pose: Pose, left: usize, names: &mut Vec<usize>, found: &mut Vec<Vec<usize>>) {
        if pose == Pose::default() {
            found.push(names.clone());
            return;
        }
        if left == 0 || found.len() >= 60 || pose.x.abs().max(pose.z.abs()) > 4 * left as i32 || pose.level < 0 {
            return;
        }
        for (i, name) in STEPS.iter().enumerate() {
            let Some((form, _)) = piece(name) else { continue };
            names.push(i);
            search(pose.after(form), left - 1, names, found);
            names.pop();
        }
    }
    let from = end(pieces);
    for count in 1..=6 {
        let mut found = Vec::new();
        search(from, count, &mut Vec::new(), &mut found);
        let fits = |names: &&Vec<usize>| {
            let mut all = pieces.to_vec();
            for name in names.iter() {
                let (form, extra) = piece(STEPS[*name])?;
                all.push(Piece { form, extra, pose: end(&all), word: (0, 0) });
            }
            crash(&all, true).is_none().then_some(())
        };
        if let Some(names) = found.iter().find(|names| fits(names).is_some()) {
            let mut text: Vec<String> = Vec::new();
            for group in names.chunk_by(|a, b| a == b) {
                let name = STEPS[group[0]];
                text.push(if group.len() > 1 { format!("{} {name}", group.len()) } else { name.into() });
            }
            return Some(text.join(", "));
        }
    }
    None
}

impl Track {
    /// Points on the middle of the road about every 9 m, on the road, seen from the entity. The first is the start.
    pub fn points(&self) -> Vec<Vec3> {
        let Ok(pieces) = read(&self.way) else { return Vec::new() };
        let mut points = Vec::new();
        for piece in &pieces {
            let count = (piece.form.long() / 9.).round().max(1.) as usize;
            points.extend(piece.points(count).iter().take(count).map(|point| point.at));
        }
        if !self.closed {
            points.push(end(&pieces).place());
        }
        points
    }
    /// How long a lap is, in metres.
    pub fn long(&self) -> f32 {
        read(&self.way).map_or(0., |pieces| pieces.iter().map(|piece| piece.form.long()).sum())
    }
    /// Where a car waits before the start, seen from the entity: 0 is the first one. In a scene it is
    /// `at = [2.3, 0.2, 6]` for the first, `[-2.3, 0.2, 11]` for the second, and 5 m more for each other.
    pub fn grid(index: usize) -> Vec3 {
        Vec3::new(if index.is_multiple_of(2) { 2.3 } else { -2.3 }, 0.2, 6. + 5. * index as f32)
    }

    fn check(&self, pieces: &[Piece]) -> Option<Mistake> {
        let last = pieces.last()?;
        if self.closed && end(pieces) != Pose::default() {
            let to = end(pieces);
            let mut told = Vec::new();
            for (count, one, other) in [(to.x, "to the right of", "to the left of"), (to.z, "behind", "beyond")] {
                if count != 0 {
                    told.push(format!("{} m {}", count.abs() * 10, if count > 0 { one } else { other }));
                }
            }
            let mut cause = format!("the track does not close: it ends {} its start", told.join(" and "));
            if told.is_empty() {
                "the track does not close: it ends at its start".clone_into(&mut cause);
            }
            if to.level != 0 {
                cause += &format!(", {} m over it", to.level * RISE as i32);
            }
            cause += ["", ", and looks to the left", ", and looks back", ", and looks to the right"][to.turn as usize];
            let fix = longer(pieces)
                .or_else(|| way_home(pieces).map(|way| format!("write at its end: `{way}`")))
                .unwrap_or_else(|| "lead it back to where it began".into());
            return Some(Mistake::new(last.word, cause, fix));
        }
        let (one, other) = crash(pieces, self.closed)?;
        let cause = format!(
            "piece {} of the track, `{}`, runs into piece {}, `{}`",
            other + 1,
            pieces[other].name(),
            one + 1,
            pieces[one].name()
        );
        let fix = "leave more room between them, or let one go `up` before, over the other one, and `down` after it";
        Some(Mistake::new(pieces[other].word, cause, fix))
    }
}

// --- Parts ---------------------------------------------------------------------------------------------------------

fn round(value: f32) -> f64 {
    let value = (f64::from(value) * 1000.).round() / 1000.;
    if value == 0. { 0. } else { value }
}
fn list(v: Vec3) -> Value {
    json!([round(v.x), round(v.y), round(v.z)])
}

/// Level ground without plants.
fn ground(at: Vec3, radius: f32) -> Value {
    json!({
        "at": [round(at.x), 0, round(at.z)],
        "stamp": {"flatten": {"radius": radius, "height": 0, "soft": 16}},
        "clearing": {"radius": radius - 0.5, "soft": 1},
    })
}

/// Triangles for the physics.
#[derive(Default)]
struct Net {
    points: Vec<Value>,
    triangles: Vec<[usize; 3]>,
}

impl Net {
    /// A strip along rows of points that all have as many.
    fn strip(&mut self, rows: &[Vec<Vec3>]) {
        let (first, wide) = (self.points.len(), rows[0].len());
        self.points.extend(rows.iter().flatten().map(|point| list(*point)));
        for row in 0..rows.len() - 1 {
            for i in 0..wide - 1 {
                let a = first + row * wide + i;
                self.triangles.extend([[a, a + 1, a + wide + 1], [a, a + wide + 1, a + wide]]);
            }
        }
    }
    fn table(self, surface: &str, friction: f32) -> Value {
        let shape = json!({"mesh": {"points": self.points, "triangles": self.triangles}});
        json!({"transform": {}, "surface": surface, "collider": {"shape": shape, "friction": round(friction)}})
    }
}

struct Work<'a, 'b> {
    track: &'a Track,
    parts: &'b mut Parts,
    pieces: Vec<Piece>,
    /// Points on the middle of the road, with the piece they belong to.
    middle: Vec<(usize, Vec3)>,
    count: usize,
    rails: Net,
}

impl Maker for Track {
    fn make(&self, parts: &mut Parts) {
        if self.way.trim().is_empty() {
            return;
        }
        let tell = |parts: &mut Parts, Mistake { word: (line, letter), cause, fix }: Mistake| {
            parts.mistake(Spot::letter("way", line, letter), cause, fix);
        };
        let pieces = match read(self.way.as_str()) {
            Ok(pieces) => pieces,
            Err(mistakes) => return mistakes.into_iter().for_each(|mistake| tell(parts, mistake)),
        };
        if let Some(mistake) = self.check(&pieces) {
            return tell(parts, mistake);
        }
        let mut middle = Vec::new();
        for (i, piece) in pieces.iter().enumerate() {
            let count = (piece.form.long() / 5.).ceil() as usize;
            middle.extend(piece.points(count).iter().map(|point| (i, point.at)));
        }
        let mut work = Work { track: self, parts, pieces, middle, count: 0, rails: Net::default() };
        work.road();
        work.begin();
        for i in 0..work.pieces.len() {
            work.beside(i);
            work.extra(i);
        }
        let rails = std::mem::take(&mut work.rails);
        if !rails.points.is_empty() {
            work.parts.add("solid-rails", rails.table("metal", 0.05), "");
        }
        let line = self.points();
        let points: Value = line.iter().map(|at| json!([round(at.x), round(at.z)])).collect();
        let heights: Value = line.iter().map(|at| round(at.y)).collect();
        let route = json!({"points": points, "heights": heights, "closed": self.closed, "width": WIDTH});
        work.parts.add("route", json!({"transform": {}, "route": route}), "");
        // Land of the scene becomes level below the road, and no tree stands on it.
        for (i, at) in line.iter().enumerate() {
            work.parts.add(format!("ground-{}", i + 1), ground(*at, 9.), "");
        }
    }
}

impl Work<'_, '_> {
    /// A model at a place, turned so many degrees to the left.
    fn add(&mut self, model: &str, at: Vec3, turn: f32, more: Value) {
        self.count += 1;
        let mut table = json!({"at": list(at), "mesh": {"model": {"file": format!("models/track/{model}.glb")}}});
        if let Value::Object(more) = more {
            for (key, value) in more {
                table[&key] = value;
            }
        }
        if turn.rem_euclid(360.) != 0. {
            table["transform"]["rotation"] = json!([0, round(turn.rem_euclid(360.)), 0]);
        }
        if self.track.kind != "asphalt" {
            table["look"] = json!({"texture": format!("textures/track/{}.webp", self.track.kind)});
        }
        self.parts.add(format!("{model}-{}", self.count), table, "");
    }

    fn prefab(&mut self, prefab: &str, at: Vec3, turn: f32) {
        self.count += 1;
        let mut table = json!({"prefab": prefab, "at": list(at)});
        if turn.rem_euclid(360.) != 0. {
            table["transform"] = json!({"rotation": [0, round(turn.rem_euclid(360.)), 0]});
        }
        let name = prefab.rsplit('/').next().unwrap_or(prefab);
        self.parts.add(format!("{name}-{}", self.count), table, "");
    }

    /// Whether no other piece is within so many metres, in the same level.
    fn is_free(&self, at: Vec3, far: f32, own: usize) -> bool {
        self.middle.iter().filter(|(piece, _)| *piece != own).all(|(_, point)| {
            let way = *point - at;
            way.y.abs() > 4. || Vec3::new(way.x, 0., way.z).length() > f64::from(far)
        })
    }

    fn road(&mut self) {
        let mut net = Net::default();
        for i in 0..self.pieces.len() {
            let piece = self.pieces[i];
            let (model, is_back) = piece.form.model();
            let last = piece.pose.after(piece.form);
            let pose = if is_back { last.back() } else { piece.pose };
            let at = pose.place();
            // A jump is two straight pieces with a ramp on the first.
            let long = if matches!(piece.form, Form::Straight(4)) { 2 } else { 1 };
            for k in 0..long {
                let at = pose.at(0., 0., -20. * k as f32);
                self.add(model, at, pose.degrees(), json!({}));
                if piece.pose.level > 0 && !matches!(piece.form, Form::Slope(_)) {
                    let deck = if model == "bump" { "straight" } else { model };
                    self.add(&format!("{deck}-deck"), at, pose.degrees(), json!({}));
                }
            }
            let points = piece.points(piece.form.parts());
            let wide = HALF - 0.05;
            net.strip(&points.iter().map(|p| vec![p.beside(-wide, TOP), p.beside(wide, TOP)]).collect::<Vec<_>>());
            if matches!(piece.form, Form::Slope(_)) {
                self.add("up-bank", at, pose.degrees(), json!({}));
                let foot = piece.pose.level.min(last.level) as f32 * RISE;
                let low = |mut p: Vec3| {
                    p.y = foot;
                    p
                };
                for side in [-wide, wide] {
                    let rows = points.iter().map(|p| vec![p.beside(side, TOP), low(p.beside(side, 0.))]);
                    net.strip(&rows.collect::<Vec<_>>());
                }
                let high = if is_back { points[0] } else { points[points.len() - 1] };
                let across = [-wide, wide].map(|side| vec![high.beside(side, TOP), low(high.beside(side, 0.))]);
                net.strip(&across);
            }
            if piece.extra == Extra::Jump {
                let ramp = |k: i32| {
                    let share = f64::from(k) / 8.;
                    let high = TOP + 1.5 * real::pow(share, 1.6) as f32;
                    [-4., 4.].map(|x| piece.pose.at(x, high, -9. - 9. * share as f32)).to_vec()
                };
                let mut rows: Vec<Vec<Vec3>> = (0..=8).map(ramp).collect();
                rows.push([-4., 4.].map(|x| piece.pose.at(x, TOP, -18.)).to_vec());
                net.strip(&rows);
            }
        }
        let surface = match (self.track.surface.as_str(), self.track.kind.as_str()) {
            ("", "ice") => "ice",
            ("", "dirt") => "dirt",
            ("", _) => "stone",
            (own, _) => own,
        };
        self.parts.add("solid-road", net.table(surface, 0.9), "");
    }

    /// The line, a gate over it, and places for cars behind it.
    fn begin(&mut self) {
        let first = Pose::default();
        self.add("start", first.at(0., TOP + 0.012, 0.), 0., json!({}));
        if self.track.signs {
            self.prefab("track/gate", first.at(0., 0., -0.8), 0.);
        }
        let mut behind = 0;
        for piece in self.pieces.clone().iter().rev().take(6) {
            let Form::Straight(long) = piece.form else { break };
            if piece.extra == Extra::Jump || behind + long > 6 {
                break;
            }
            if long == 2 && behind % 2 == 0 {
                self.add("grid", first.at(0., TOP + 0.012, 20. + 10. * behind as f32), 0., json!({}));
            }
            behind += long;
        }
    }

    /// Barriers, boards and pillars.
    fn beside(&mut self, index: usize) {
        let piece = self.pieces[index];
        let points = piece.points(piece.form.parts());
        let (model, is_back) = piece.form.model();
        let pose = if is_back { piece.pose.after(piece.form).back() } else { piece.pose };
        let all = self.track.rails == Rails::All || piece.is_high();
        let curves = self.track.rails != Rails::None;
        // The right side of the model, and the left one.
        let wanted = match piece.form {
            Form::Curve(..) => [all || curves, all],
            Form::Swerve(_) => [all || curves; 2],
            _ => [all; 2],
        };
        for (side, _) in [1_f32, -1.].into_iter().zip(wanted).filter(|(_, wanted)| *wanted) {
            let out = RAIL * side - if piece.is_high() { 0.55 * side } else { 0. };
            let high = if piece.is_high() { 0.08 } else { 0. };
            let end = if side > 0. { "out" } else { "in" };
            match model {
                "straight" | "bump" => {
                    for k in 0..if matches!(piece.form, Form::Straight(4)) { 2 } else { 1 } {
                        self.add("rail", pose.at(out, high, -20. * k as f32), pose.degrees(), json!({}));
                    }
                }
                "short" => self.add("rail-short", pose.at(out, high, 0.), pose.degrees(), json!({})),
                "up" => self.add("rail-up", pose.at(out, high, 0.), pose.degrees(), json!({})),
                _ => self.add(&format!("rail-{model}-{end}"), pose.at(0., high, 0.), pose.degrees(), json!({})),
            }
            // Seen along the road, a piece that lies backwards has its right side at the left.
            let out = if is_back { -out } else { out };
            let out = if piece.is_high() && !matches!(model, "up" | "straight" | "short" | "bump") {
                RAIL * out.signum()
            } else {
                out
            };
            let rows: Vec<Vec<Vec3>> = points
                .iter()
                .map(|p| {
                    [[-0.18, 0.], [-0.18, 1.3], [0.18, 1.3], [0.18, 0.]].map(|[d, h]| p.beside(out + d, h)).to_vec()
                })
                .collect();
            self.rails.strip(&rows);
        }
        if let Form::Curve(radius @ 1..=2, side) = piece.form
            && self.track.signs
            && piece.pose.level == 0
        {
            let radius = radius as f32 * UNIT;
            for angle in [38_f64, 62.] {
                let point = self.pieces[index].form.point(angle / 90.);
                let own = f64::from(piece.pose.turn) * FRAC_PI_2;
                let middle = Point { at: piece.pose.place() + point.0.rotated(Vec3::UP, own), turn: point.1 + own };
                let at = middle.beside(side as f32 * (HALF + 2.2 + radius * 0.02), 0.);
                if self.is_free(at, HALF + 3., index) {
                    // It looks to whoever comes into the curve.
                    let turn = piece.pose.degrees() + side as f32 * (angle as f32) * 0.55;
                    self.add(if side > 0 { "chevrons-left" } else { "chevrons-right" }, at, turn, json!({}));
                }
            }
        }
        if piece.pose.level > 0 && !matches!(piece.form, Form::Slope(_)) {
            let steps = (piece.form.long() / 20.).ceil() as usize;
            for point in piece.points(steps).iter().take(steps) {
                let foot = Vec3::new(point.at.x, 0., point.at.z);
                let is_over = self.middle.iter().any(|(_, other)| {
                    let way = *other - foot;
                    other.y < point.at.y - 1. && Vec3::new(way.x, 0., way.z).length() < 8.5
                });
                if !is_over {
                    let turn = point.turn.to_degrees() as f32;
                    let high = point.at.y - 1.6;
                    self.add("pillar", foot, turn, json!({"transform": {"scale": [1, round(high), 1]}}));
                    self.add("pillar-head", point.at, turn, json!({}));
                }
            }
        }
    }

    fn extra(&mut self, index: usize) {
        let Piece { extra, pose, .. } = self.pieces[index];
        let turn = pose.degrees();
        match extra {
            Extra::None => {}
            Extra::Jump => {
                self.add("kicker", pose.at(0., 0., -9.), turn, json!({}));
                self.prefab("boost-pad", pose.at(0., TOP, -4.), turn);
            }
            Extra::Boost => self.prefab("boost-pad", pose.at(0., TOP, -10.), turn),
            Extra::Gate => self.prefab("track/arch", pose.at(0., 0., -10.), turn),
            Extra::Boxes => {
                for x in [-3.3, -1.1, 1.1, 3.3] {
                    self.prefab("track/item-box", pose.at(x, TOP + 0.45, -10.), turn);
                }
            }
            Extra::Cones => {
                for (k, x) in [1.4, -1.4, 1.4, -1.4].into_iter().enumerate() {
                    self.prefab("track/cone", pose.at(x, TOP, -2.5 - 5. * k as f32), turn);
                }
            }
            Extra::Stands(left, right) => {
                for (side, _) in [(-1., left), (1., right)].into_iter().filter(|(_, wanted)| *wanted) {
                    for back in [-5., -15.] {
                        let at = pose.at(side * 13.5, 0., back);
                        if self.is_free(at, HALF + 7., index) {
                            let model = if back > -10. { "track/stand" } else { "track/stand-covered" };
                            self.prefab(model, at, turn + side * 90.);
                            self.count += 1;
                            self.parts.add(format!("ground-of-{}", self.count), ground(at, 8.), "");
                        }
                    }
                }
            }
        }
    }
}
