//! `at`: one place, a list of places, or a pattern of them.
use crate::file::Node;
use agentengine_core::math::real;
use agentengine_reflect::{Reader, Reflect, Shapes, Value};
use agentengine_world::Random;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Place {
    pub position: [f64; 3],
    /// Degrees about the axis that points up, or out of the picture in a flat game.
    pub turn: f64,
    pub scale: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Places {
    One(Place),
    /// They are called `name-1`, `name-2` and so on.
    Many(Vec<Place>),
}

pub(crate) struct At {
    pub places: Places,
    /// `transform2` and not `transform`.
    pub flat: bool,
}

/// Something wrong: where, what and what to do.
pub(crate) type Wrong = (u32, String, String);

const MOST: u32 = 20_000;

/// Copies in rows.
#[derive(Reflect)]
struct Grid {
    /// How many along x, y and z. Two numbers are x and z, or x and y in a flat game.
    grid: Vec<u32>,
    /// From one to the next: a number, or one for each direction.
    #[reflect(default = Value::from(1))]
    step: Value,
    /// Where the first one is.
    from: Option<Vec<f32>>,
    /// Where the middle of all is, instead of `from`.
    center: Option<Vec<f32>>,
}

/// Copies in a circle on the ground. The first is to the right, and seen from above they go
/// against the clock.
#[derive(Reflect)]
struct Ring {
    ring: u32,
    #[reflect(min = 0)]
    radius: f32,
    center: Option<Vec<f32>>,
    /// Turn each one to the centre or away from it.
    face: Option<Face>,
}

#[derive(Clone, Copy, PartialEq, Reflect)]
enum Face {
    In,
    Out,
}

/// Copies at equal distances.
#[derive(Reflect)]
struct Line {
    line: u32,
    from: Vec<f32>,
    /// Where the last one is.
    to: Option<Vec<f32>>,
    /// From one to the next, instead of `to`.
    step: Option<Vec<f32>>,
}

/// Copies at random places, always the same ones for a seed. More of them do not move the first.
#[derive(Reflect)]
struct Scatter {
    scatter: u32,
    /// Of the box in which they are. Two numbers are x and z, or x and y in a flat game.
    size: Vec<f32>,
    center: Option<Vec<f32>>,
    #[reflect(default = 1)]
    seed: u64,
    /// The least distance between two.
    #[reflect(default = 0.0, min = 0)]
    apart: f32,
    /// Turn each one by a random angle.
    #[reflect(default = false)]
    turn: bool,
    /// The least and the greatest size, such as `[0.8, 1.2]`.
    scale: Option<(f32, f32)>,
}

pub(crate) const PATTERNS: [&str; 4] = ["grid", "ring", "line", "scatter"];

/// The patterns, for documentation.
pub(crate) fn describe(shapes: &mut Shapes) {
    Grid::describe(shapes);
    Ring::describe(shapes);
    Line::describe(shapes);
    Scatter::describe(shapes);
}

/// `flat` is known when the entity has a transform already. If not, the count of numbers tells, or for a pattern what is
/// `likely`.
pub(crate) fn read(node: &Node, flat: Option<bool>, likely: bool) -> Result<At, Vec<Wrong>> {
    let read = read_any(node, flat, likely)?;
    let places = match &read.places {
        Places::One(place) => std::slice::from_ref(place),
        Places::Many(places) => places,
    };
    // A file can say `1e999`, and then everything that is near such an entity is lost.
    let is_fine = |n: &f64| (*n as f32).is_finite();
    if places.iter().all(|place| place.position.iter().chain(&place.scale).chain([&place.turn]).all(is_fine)) {
        return Ok(read);
    }
    Err(vec![(node.at, "a place is infinitely far away".into(), "use smaller numbers".into())])
}

fn read_any(node: &Node, flat: Option<bool>, likely: bool) -> Result<At, Vec<Wrong>> {
    let numbers = |node: &Node| {
        let list = node.list()?.iter().map(|item| item.value().as_f64());
        list.collect::<Option<Vec<f64>>>().filter(|list| !list.is_empty())
    };
    let wrong = |node: &Node, cause: String, fix: &str| Err(vec![(node.at, cause, fix.to_owned())]);
    let point = |node: &Node, flat: bool| match numbers(node) {
        Some(list) if list.len() == if flat { 2 } else { 3 } => {
            let position = [list[0], list[1], list.get(2).copied().unwrap_or(0.)];
            Ok(Place { position, ..Place::default() })
        }
        _ => {
            let (count, shape) = if flat { (2, "[x, y]") } else { (3, "[x, y, z]") };
            Err((node.at, format!("expected {count} numbers for a place, found {}", node.shown()), shape.to_owned()))
        }
    };
    if let Some(list) = numbers(node) {
        let flat = flat.unwrap_or(list.len() == 2);
        return match point(node, flat) {
            Ok(place) => Ok(At { places: Places::One(place), flat }),
            Err(wrong) => Err(vec![wrong]),
        };
    }
    if let Some(list) = node.list() {
        let flat = flat.unwrap_or(list.first().and_then(numbers).is_some_and(|list| list.len() == 2));
        let mut problems = Vec::new();
        let mut places = Vec::new();
        for item in list {
            match point(item, flat) {
                Ok(place) => places.push(place),
                Err(wrong) => problems.push(wrong),
            }
        }
        let places = At { places: Places::Many(places), flat };
        return if problems.is_empty() { Ok(places) } else { Err(problems) };
    }
    const FORMS: &str = "use [x, y, z], a list of such places, or one of { grid = [3, 2], step = 2 }, \
        { ring = 8, radius = 5 }, { line = 5, from = [0, 0, 0], to = [9, 0, 0] } and { scatter = 20, size = [10, 10] }";
    let Some(table) = node.table() else {
        return wrong(node, format!("expected a place, found {}", node.shown()), FORMS);
    };
    let Some(kind) = PATTERNS.iter().find(|kind| table.contains_key(**kind)) else {
        return wrong(node, format!("expected places, found {}", node.shown()), FORMS);
    };
    let flat = flat.unwrap_or(likely);
    let value = node.value();
    let mut reader = Reader::strict();
    let places = match *kind {
        "grid" => Grid::from_value(&value, &mut reader).map(|grid| grid.places(flat)),
        "ring" => Ring::from_value(&value, &mut reader).map(|ring| ring.places(flat)),
        "line" => Line::from_value(&value, &mut reader).map(|line| line.places(flat)),
        _ => Scatter::from_value(&value, &mut reader).map(|scatter| scatter.places(flat)),
    };
    let mut problems: Vec<Wrong> = Vec::new();
    for problem in reader.take_problems() {
        let at = node.locate(&problem.path, problem.key.as_deref());
        let name = if problem.path.is_empty() { String::new() } else { format!("{}: ", problem.path) };
        problems.push((at, format!("{name}{}", problem.cause), problem.fix));
    }
    match places {
        Some(Ok(places)) if problems.is_empty() => Ok(At { places: Places::Many(places), flat }),
        Some(Err((path, cause, fix))) => {
            problems.push((node.locate(path, None), cause, fix));
            Err(problems)
        }
        _ => Err(problems),
    }
}

/// How many copies `at` makes, without working out where they are.
pub(crate) fn copies(at: &Node) -> usize {
    let whole = |node: &Node| node.value().as_f64().map_or(0, |n| n as usize);
    if let Some(list) = at.list() {
        return list.len();
    }
    let count = PATTERNS.iter().find_map(|kind| at.get(kind));
    count.map_or(0, |count| match count.list() {
        Some(list) => list.iter().map(whole).fold(1, usize::saturating_mul),
        None => whole(count),
    })
}

/// The field, what is wrong and what to do.
type Bad = (&'static str, String, String);

/// Two numbers mean the ground, or the picture in a flat game.
fn spread(field: &'static str, list: &[f32], flat: bool, missing: f64) -> Result<[f64; 3], Bad> {
    match (list, flat) {
        ([x, y], true) => Ok([f64::from(*x), f64::from(*y), missing]),
        ([x, z], false) => Ok([f64::from(*x), missing, f64::from(*z)]),
        ([x, y, z], false) => Ok([f64::from(*x), f64::from(*y), f64::from(*z)]),
        _ => {
            let what = if flat { "[x, y]" } else { "[x, y, z], or [x, z] for the ground" };
            Err((field, format!("{field} has {} numbers", list.len()), format!("use {what}")))
        }
    }
}

fn center(list: Option<&Vec<f32>>, flat: bool) -> Result<[f64; 3], Bad> {
    list.map_or(Ok([0.; 3]), |list| spread("center", list, flat, 0.))
}

fn count(field: &'static str, count: u64) -> Result<(), Bad> {
    if count <= u64::from(MOST) {
        return Ok(());
    }
    Err((field, format!("{count} copies are too many"), format!("use at most {MOST}, or several patterns")))
}

/// Without the last digits, which differ from a round number only by the error of a sine.
fn tidy(position: [f64; 3]) -> [f64; 3] {
    position.map(|n| (n * 1e4).round() / 1e4 + 0.)
}

impl Grid {
    fn places(&self, flat: bool) -> Result<Vec<Place>, Bad> {
        let counts = self.grid.iter().map(|n| *n as f32).collect::<Vec<_>>();
        let counts = spread("grid", &counts, flat, 1.)?;
        count("grid", counts.iter().map(|n| *n as u64).fold(1, u64::saturating_mul))?;
        let step = match &self.step {
            Value::Array(list) if list.iter().all(Value::is_number) => {
                let list: Vec<f32> = list.iter().filter_map(Value::as_f64).map(|n| n as f32).collect();
                spread("step", &list, flat, 0.)?
            }
            other => match other.as_f64() {
                Some(step) => [step; 3],
                None => return Err(("step", format!("expected a number or a list, found {other}"), String::new())),
            },
        };
        let from = match (&self.from, &self.center) {
            (Some(_), Some(_)) => {
                return Err(("center", "`from` and `center` exclude each other".into(), String::new()));
            }
            (Some(from), None) => spread("from", from, flat, 0.)?,
            (None, middle) => {
                let middle_is_given = middle.is_some();
                let middle = center(middle.as_ref(), flat)?;
                let half = |i: usize| if middle_is_given { step[i] * (counts[i] - 1.) / 2. } else { 0. };
                [middle[0] - half(0), middle[1] - half(1), middle[2] - half(2)]
            }
        };
        let [columns, layers, rows] = counts.map(|n| n as u32);
        let mut places = Vec::new();
        for z in 0..rows {
            for y in 0..layers {
                for x in 0..columns {
                    let at = |i: usize, n: u32| from[i] + step[i] * f64::from(n);
                    places.push(Place { position: tidy([at(0, x), at(1, y), at(2, z)]), ..Place::default() });
                }
            }
        }
        Ok(places)
    }
}

impl Ring {
    fn places(&self, flat: bool) -> Result<Vec<Place>, Bad> {
        count("ring", self.ring.into())?;
        let middle = center(self.center.as_ref(), flat)?;
        let radius = f64::from(self.radius);
        let one = |i: u32| {
            let degrees = 360. * f64::from(i) / f64::from(self.ring);
            let (across, up) = (real::cos(degrees.to_radians()) * radius, real::sin(degrees.to_radians()) * radius);
            let offset = if flat { [across, up, 0.] } else { [across, 0., -up] };
            // Forward is -Z in space and to the right in a flat game.
            let out = if flat { degrees } else { degrees - 90. };
            let turn = match self.face {
                Some(Face::Out) => out,
                Some(Face::In) => out + 180.,
                None => 0.,
            };
            let position = tidy([middle[0] + offset[0], middle[1] + offset[1], middle[2] + offset[2]]);
            Place { position, turn: turn.rem_euclid(360.), scale: None }
        };
        Ok((0..self.ring).map(one).collect())
    }
}

impl Line {
    fn places(&self, flat: bool) -> Result<Vec<Place>, Bad> {
        count("line", self.line.into())?;
        let from = spread("from", &self.from, flat, 0.)?;
        let step = match (&self.to, &self.step) {
            (Some(to), None) => {
                let to = spread("to", to, flat, 0.)?;
                let parts = f64::from(self.line.max(2) - 1);
                [0, 1, 2].map(|i| (to[i] - from[i]) / parts)
            }
            (None, Some(step)) => spread("step", step, flat, 0.)?,
            _ => return Err(("line", "a line needs either `to` or `step`".into(), "add `to = [9, 0, 0]`".into())),
        };
        let one = |n: u32| tidy([0, 1, 2].map(|i| from[i] + step[i] * f64::from(n)));
        Ok((0..self.line).map(|n| Place { position: one(n), ..Place::default() }).collect())
    }
}

impl Scatter {
    fn places(&self, flat: bool) -> Result<Vec<Place>, Bad> {
        count("scatter", self.scatter.into())?;
        let middle = center(self.center.as_ref(), flat)?;
        let size = spread("size", &self.size, flat, 0.)?;
        let mut random = Random::new(self.seed);
        let mut places: Vec<Place> = Vec::new();
        for n in 0..self.scatter {
            // One sequence for each, so that a change of one option moves nothing else.
            let mut own = random.fork("place");
            let mut found = None;
            for _ in 0..200 {
                // To the millimetre, which is enough and stays short.
                let new = [0, 1, 2].map(|i| ((middle[i] + size[i] * own.range(-0.5, 0.5)) * 1e3).round() / 1e3 + 0.);
                let near = |place: &Place| {
                    let square: f64 = (0..3).map(|i| (place.position[i] - new[i]).powi(2)).sum();
                    square < f64::from(self.apart).powi(2)
                };
                if self.apart <= 0. || !places.iter().any(near) {
                    found = Some(new);
                    break;
                }
            }
            let Some(position) = found else {
                let cause = format!("only {n} of {} fit with `apart = {}`", self.scatter, self.apart);
                return Err(("scatter", cause, "use fewer, a larger `size` or a smaller `apart`".into()));
            };
            let mut looks = random.fork("looks");
            let turn = if self.turn { (looks.unit() * 360.).floor() } else { 0. };
            let scale =
                self.scale.map(|(least, most)| (looks.range(f64::from(least), f64::from(most)) * 1e3).round() / 1e3);
            places.push(Place { position, turn, scale });
        }
        Ok(places)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentengine_reflect::json;

    fn many(value: Value, flat: bool) -> Vec<Place> {
        let Ok(At { places: Places::Many(places), .. }) = read(&Node::from_value(&value), Some(flat), false) else {
            panic!("{value}")
        };
        places
    }
    fn positions(value: Value, flat: bool) -> Vec<[f64; 3]> {
        many(value, flat).iter().map(|place| place.position).collect()
    }

    #[test]
    fn patterns_give_places() {
        let grid = positions(json!({"grid": [2, 2], "step": 3, "center": [0, 5, 0]}), false);
        assert_eq!(grid, [[-1.5, 5., -1.5], [1.5, 5., -1.5], [-1.5, 5., 1.5], [1.5, 5., 1.5]]);
        assert_eq!(positions(json!({"grid": [2, 2], "step": [3, 1]}), true)[3], [3., 1., 0.]);
        let line = positions(json!({"line": 3, "from": [0, 0, 0], "to": [4, 2, 0]}), false);
        assert_eq!(line, [[0.; 3], [2., 1., 0.], [4., 2., 0.]]);
        assert_eq!(positions(json!({"line": 2, "from": [1, 1], "step": [0, 2]}), true)[1], [1., 3., 0.]);
        let ring = many(json!({"ring": 4, "radius": 2, "face": "in"}), false);
        assert_eq!(ring[1], Place { position: [0., 0., -2.], turn: 180., scale: None });
        assert_eq!(ring[0], Place { position: [2., 0., 0.], turn: 90., scale: None });
        assert_eq!(many(json!({"ring": 4, "radius": 2, "face": "out"}), true)[1].turn, 90.);
    }

    #[test]
    fn scattered_places_stay_when_more_come() {
        let forest = |n: u32| json!({"scatter": n, "size": [20, 20], "seed": 3, "apart": 1, "scale": [0.5, 2]});
        let (few, more) = (many(forest(20), false), many(forest(60), false));
        assert_eq!(few, more[..20]);
        for (i, a) in more.iter().enumerate() {
            assert!(a.position[0].abs() <= 10. && a.position[1] == 0. && a.scale.unwrap() >= 0.5);
            for b in &more[..i] {
                assert!((a.position[0] - b.position[0]).hypot(a.position[2] - b.position[2]) >= 1.);
            }
        }
    }

    #[test]
    fn a_wrong_pattern_says_what_is_right() {
        let say = |value: Value| read(&Node::from_value(&value), Some(false), false).err().unwrap().remove(0);
        assert_eq!(say(json!({"ring": 4, "radus": 2})).2, "did you mean `radius`?");
        assert_eq!(say(json!([1, 2])).1, "expected 3 numbers for a place, found [1,2]");
        assert!(say(json!({"circle": 4})).2.contains("ring = 8"));
        assert!(say(json!({"grid": [1000, 1000]})).1.contains("too many"));
        assert!(say(json!({"scatter": 50, "size": [1, 1], "apart": 1})).1.starts_with("only "));
        assert!(say(json!({"line": 5, "from": [0, 0, 0]})).1.contains("either"));
    }
}
