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

/// A copy wherever a letter stands in drawn rows, counted like text from the upper left. If it stands there only once,
/// the entity has its plain name, without a number. A tile map can use the same rows: `cells.rows = "$plan"`.
#[derive(Reflect)]
struct Letter {
    /// Such as `"o"`.
    letter: String,
    /// As in a tile map: the highest one first, or in space the one that is furthest away. Mostly one of the `values`.
    rows: Value,
    /// The size of a cell: a number, or one for each direction. A copy is in the middle of its cell.
    #[reflect(default = Value::from(1))]
    step: Value,
    /// Where the lower left corner of the rows is, `[0, 0]` if it is not given. Shift it a little to shift all copies.
    corner: Option<Vec<f32>>,
    /// Where the middle of the rows is, instead of `corner`.
    center: Option<Vec<f32>>,
}

pub(crate) const PATTERNS: [&str; 5] = ["grid", "ring", "line", "scatter", "letter"];

/// The patterns, for documentation.
pub(crate) fn describe(shapes: &mut Shapes) {
    Grid::describe(shapes);
    Ring::describe(shapes);
    Line::describe(shapes);
    Scatter::describe(shapes);
    Letter::describe(shapes);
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
        let list: Option<Vec<f64>> = match (node.list(), node.table()) {
            (Some(list), _) => list.iter().map(|item| item.value().as_f64()).collect(),
            // Code that says `json!({"at": place})` gives a vector with the names of its parts.
            (None, Some(table)) if table.len() == 2 || table.len() == 3 => {
                ["x", "y", "z"][..table.len()].iter().map(|key| table.get(*key)?.value().as_f64()).collect()
            }
            _ => None,
        };
        list.filter(|list| !list.is_empty())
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
        { ring = 8, radius = 5 }, { line = 5, from = [0, 0, 0], to = [9, 0, 0] }, { scatter = 20, size = [10, 10] } and \
        { letter = \"o\", rows = [\"..o\", \"o..\"] }";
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
        "letter" => Letter::from_value(&value, &mut reader).map(|letter| letter.places(flat)),
        _ => Scatter::from_value(&value, &mut reader).map(|scatter| scatter.places(flat)),
    };
    let mut problems: Vec<Wrong> = Vec::new();
    for problem in reader.take_problems() {
        let at = node.locate(&problem.path, problem.key.as_deref());
        let name = if problem.path.is_empty() { String::new() } else { format!("{}: ", problem.path) };
        problems.push((at, format!("{name}{}", problem.cause), problem.fix));
    }
    match places {
        Some(Ok(places)) if problems.is_empty() => {
            let places = match places[..] {
                [place] if *kind == "letter" => Places::One(place),
                _ => Places::Many(places),
            };
            Ok(At { places, flat })
        }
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
    if let Some(letter) = at.get("letter") {
        let rows = at.get("rows").map(|rows| lines(&rows.value())).unwrap_or_default();
        return rows
            .iter()
            .flat_map(|row| row.chars())
            .filter(|c| letter.text().is_some_and(|l| l.chars().eq([*c])))
            .count();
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

/// One number for all directions, or one for each.
fn steps(step: &Value, flat: bool) -> Result<[f64; 3], Bad> {
    match step {
        Value::Array(list) if list.iter().all(Value::is_number) => {
            let list: Vec<f32> = list.iter().filter_map(Value::as_f64).map(|n| n as f32).collect();
            spread("step", &list, flat, 0.)
        }
        other => match other.as_f64() {
            Some(step) => Ok([step; 3]),
            None => Err(("step", format!("expected a number or a list, found {other}"), String::new())),
        },
    }
}

/// Drawn rows: a list of them, or text with several lines.
fn lines(rows: &Value) -> Vec<String> {
    match rows {
        Value::String(text) => text.trim_matches('\n').trim_end().lines().map(str::to_owned).collect(),
        other => other.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect(),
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
        let step = steps(&self.step, flat)?;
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

impl Letter {
    fn places(&self, flat: bool) -> Result<Vec<Place>, Bad> {
        let mut letters = self.letter.chars();
        let (Some(letter), None) = (letters.next(), letters.next()) else {
            let cause = format!("expected one letter, found \"{}\"", self.letter);
            return Err(("letter", cause, "name each kind of thing with one letter".into()));
        };
        let is_text = |rows: &Value| rows.as_array().is_some_and(|list| list.iter().all(Value::is_string));
        if !self.rows.is_string() && !is_text(&self.rows) {
            return Err((
                "rows",
                format!("expected rows of letters, found {}", self.rows),
                "use [\"..o\", \"o..\"]".into(),
            ));
        }
        let rows = lines(&self.rows);
        let step = steps(&self.step, flat)?;
        // Up in the picture, or away from the one who looks at the ground.
        let (axis, away) = if flat { (1, 1.) } else { (2, -1.) };
        let corner = match (&self.corner, &self.center) {
            (Some(_), Some(_)) => {
                return Err(("center", "`corner` and `center` exclude each other".into(), String::new()));
            }
            (Some(corner), None) => spread("corner", corner, flat, 0.)?,
            (None, None) => [0.; 3],
            (None, middle) => {
                let mut corner = center(middle.as_ref(), flat)?;
                let wide = rows.iter().map(|row| row.chars().count()).max().unwrap_or(0);
                corner[0] -= wide as f64 * step[0] / 2.;
                corner[axis] -= away * rows.len() as f64 * step[axis] / 2.;
                corner
            }
        };
        let mut places = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            for column in row.chars().enumerate().filter(|(_, c)| *c == letter).map(|(column, _)| column) {
                let mut position = corner;
                position[0] += (column as f64 + 0.5) * step[0];
                position[axis] += away * ((rows.len() - 1 - i) as f64 + 0.5) * step[axis];
                places.push(Place { position: tidy(position), ..Place::default() });
            }
        }
        count("letter", places.len() as u64)?;
        if places.is_empty() {
            let mut known: Vec<char> = rows.iter().flat_map(|row| row.chars()).filter(|c| !". ".contains(*c)).collect();
            known.sort_unstable();
            known.dedup();
            let known = known.iter().take(40).map(|c| format!("`{c}`")).collect::<Vec<_>>().join(", ");
            let fix = format!("draw it where the entity belongs, or remove the entity; the rows have {known}");
            return Err(("letter", format!("there is no `{letter}` in the rows"), fix));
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
    fn letters_stand_where_a_tile_map_has_their_cells() {
        let rows = json!([".o.", "...", "o.x"]);
        assert_eq!(positions(json!({"letter": "o", "rows": rows}), true), [[1.5, 2.5, 0.], [0.5, 0.5, 0.]]);
        let text = json!({"letter": "o", "rows": "\n.o.\n...\no.x\n", "step": 2, "corner": [10, 0.5]});
        assert_eq!(positions(text, true), [[13., 5.5, 0.], [11., 1.5, 0.]]);
        // On the ground the first row is the one furthest away.
        let ground = json!({"letter": "o", "rows": rows, "step": [2, 1], "center": [0, 3, 0]});
        assert_eq!(positions(ground, false), [[0., 3., -1.], [-2., 3., 1.]]);
        assert_eq!(positions(json!([{"x": 1, "y": 2}]), true), [[1., 2., 0.]]);
        let one = Node::from_value(&json!({"letter": "x", "rows": rows}));
        let Ok(At { places: Places::One(place), .. }) = read(&one, Some(true), false) else { panic!() };
        assert_eq!((place.position, copies(&one)), ([2.5, 0.5, 0.], 1));
        let wrong = |value: Value| read(&Node::from_value(&value), Some(true), false).err().unwrap().remove(0);
        let gone = wrong(json!({"letter": "q", "rows": rows}));
        assert!(gone.1.contains("no `q`") && gone.2.ends_with("the rows have `o`, `x`"), "{gone:?}");
        assert!(wrong(json!({"letter": "ox", "rows": rows})).1.contains("one letter"));
        assert!(wrong(json!({"letter": "o", "rows": 3})).1.contains("rows of letters"));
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
