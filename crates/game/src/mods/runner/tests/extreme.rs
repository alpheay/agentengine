//! A mod can write each value that fits its type. So each component that a right can be for gets all kinds of them: the
//! smallest and largest numbers, long and empty texts and lists, and some by chance, and in the end it is taken away. The
//! game goes on, draws, saves and loads, and compiles nothing. The values follow from the shapes of the types, so a new
//! field is among them by itself.
//!
//! On a software card each pipeline takes about 7 MB. Only the smallest game here, with 331 of them, draws there. The
//! others have 1471 to 4267, for which GitHub's computers have too little memory, so they do all but the pictures.
//! `agentengine-gate check --full` draws them on a real card.
use super::in_play::Script;
use super::*;
use crate::mods::table;
use crate::physics::{Physics, Physics2};
use crate::picture::Shot;
use crate::{Navigation, Navigation2};
use agentengine_reflect::{FieldShape, Shape, Shapes, TypeKind};
use agentengine_scene::Map;
use agentengine_testkit::software_world;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(feature = "multiplayer")]
mod room;

/// After these rounds, each with the next kind of value for the next component, all is by chance.
const PASSES: usize = 13;
/// Something hangs that takes longer for one tick, one picture or one save.
const LIMIT: Duration = Duration::from_secs(20);
/// The first picture loads all shaders.
const LOADS: Duration = Duration::from_secs(300);
/// What a mod writes into: something with a body, a figure, something flat, something with nothing but a place, and the
/// camera.
const TARGETS: [&str; 5] = ["thing", "hero", "flat", "bare", "eye"];
/// And the tiles, the light and the ground of a game that has them.
const MORE: [&str; 3] = ["plate", "hall", "yard"];

const BASE: &str = r##"[entities.eye]
at = [0, 3, 12]
camera = {}
[entities.floor]
at = [0, -0.5, 0]
mesh.box.size = [40, 1, 40]
collider.shape.box.size = [40, 1, 40]
[entities.thing]
at = [0, 2, 0]
mesh.box.size = [1, 1, 1]
collider = {}
body = {}
[entities.hero]
at = [3, 1, 0]
animator = { model = "mannequin" }
[entities.flat]
at = [0, 0]
shape2.form.circle.radius = 1
[entities.bare]
at = [-3, 1, 0]
"##;
const FULL: &str = r##"[entities.day]
sky = { mood = "dusk", reflections = { screen = true } }
[entities.hall]
at = [0, 2, 0]
probes = { size = [6, 4, 6], spacing = 2 }
mirror_room = { size = [12, 6, 12] }
air = { size = [10, 3, 10], density = 0.25 }
[entities.yard]
at = [30, 0, 0]
terrain = { kind = "flat", size = [24, 24], cell = 1, solid = true }
scatter = { plant = "rock", radius = 8 }
[entities.statue]
at = [-6, 0, 0]
mesh.model.file = "mannequin"
solid = {}
[entities.plate]
at = [0, -6]
solid = {}
[entities.plate.tilemap]
sets = ["hill.png"]
[[entities.plate.tilemap.layers]]
cells.legend = { X = "0", S = "1" }
cells.rows = ["XS......", "XXS....X", "XXXXXXXX"]
"##;

/// With what a game begins.
#[derive(Clone, Copy, Debug)]
struct With {
    /// It names in a right each component that needs it, and the parts of the physics and of the ways.
    names: bool,
    /// Also the sky. Then nothing of the light is ready before it is there, so a fault of the others would not show.
    sky: bool,
    /// It has a sky with reflections, probes, a room, air, land and tiles.
    full: bool,
}
impl With {
    const ALL: [Self; 5] = [
        Self { names: false, sky: false, full: false },
        Self { names: false, sky: false, full: true },
        Self { names: true, sky: false, full: false },
        Self { names: true, sky: false, full: true },
        Self { names: true, sky: true, full: true },
    ];
    fn targets(self) -> impl Iterator<Item = &'static str> {
        // To move the light or the ground takes the right that names it, and nobody asks for the rights here.
        let more = match self {
            Self { full: false, .. } => 0,
            Self { names: false, .. } => 1,
            _ => MORE.len(),
        };
        TARGETS.into_iter().chain(MORE.into_iter().take(more))
    }
    /// Whether all its pipelines have room on this card. If not, the log says so, also if the test passes.
    fn draws(self, is_software: bool) -> bool {
        let fits = !is_software || !self.names && !self.full;
        if !fits {
            use std::io::Write as _;
            let test = std::thread::current().name().unwrap_or_default().to_owned();
            let _ = writeln!(std::io::stderr(), "NOT DRAWN on a software card: {test} with {self:?}");
        }
        fits
    }
    fn has(self, name: &str, is_named: bool) -> bool {
        !is_named || self.names && (self.sky || name != "sky")
    }
}
thread_local! {
    /// Of the game that begins next on this thread.
    static WITH: Cell<With> = const { Cell::new(With::ALL[0]) };
}
/// Parts of the state that are no component and can be written too.
const PARTS: [&str; 9] = [
    "physics/gravity",
    "physics/unit",
    "physics/iterations",
    "flat/gravity",
    "flat/unit",
    "flat/iterations",
    "walks/mesh/links",
    "walks/mesh/settings/areas",
    "ways/grid",
];

/// A game with all that the engine does in a step, and with a map, whose shaders are loaded before it begins.
#[derive(Clone, Reflect)]
struct Stage {
    map: Map,
    physics: Physics,
    flat: Physics2,
    walks: Navigation,
    ways: Navigation2,
}
impl Game for Stage {
    const NAME: &str = "town";
    type Command = ();
    fn settings(settings: &mut Settings) {
        let with = WITH.get();
        let mut does = vec!["write:map/world/*/*/**".to_owned(), "spawn:*".into(), "play".into()];
        // So one of them can take away what it cannot write.
        does.extend((!with.names).then(|| "remove:*".into()));
        let named = table::written().filter(|(name, is_named, _)| *is_named && with.has(name, true));
        does.extend(named.map(|(name, ..)| format!("write:map/world/*/{name}/**")));
        does.extend(PARTS.iter().filter(|_| with.names).map(|part| format!("write:{part}/**")));
        let does = Vec::leak(does.into_iter().map(|right| &*right.leak()).collect());
        settings.mods = crate::Mods { files: true, code: true, reads: &["**"], does, ..crate::Mods::off() };
        settings.mods.bodies = 192;
    }
    fn types(types: &mut Types) {
        crate::physics::types(types);
        agentengine_scene::map::types(types);
        // For the prefab in every folder of these tests.
        types.add::<Lamp>();
    }
    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self {
            map: start.map("stage")?,
            physics: Physics::new(),
            flat: Physics2::new(),
            walks: Navigation::default(),
            ways: Navigation2::default(),
        })
    }
    fn step(&mut self, step: &mut Step<()>) {
        let world = &mut self.map.world;
        step.navigate(world, &mut self.walks, &mut self.physics);
        step.navigate2(world, &mut self.ways);
        step.physics(world, &mut self.physics);
        step.physics2(world, &mut self.flat);
        step.animate(world);
        step.ground(world, Vec3::new(1., 5., 1.));
        step.water(world, Vec3::ZERO);
    }
    fn map(&self) -> Option<&Map> {
        Some(&self.map)
    }
    fn map_mut(&mut self) -> Option<&mut Map> {
        Some(&mut self.map)
    }
}

/// How the next values are found.
enum Kind {
    /// Only what has to be there.
    Plain,
    /// The next one of each list.
    Next(usize),
    Chance(Random),
}

struct Pick {
    kind: Kind,
    /// Nothing of this may be refused, or the rest does not come either.
    whole: bool,
    /// So these fields of the component are only written by part.
    skips: Vec<&'static str>,
    entities: Vec<String>,
}

impl Pick {
    fn one(&mut self, count: usize) -> usize {
        match &mut self.kind {
            Kind::Plain => 0,
            Kind::Next(next) => {
                *next += 1;
                (*next - 1) % count
            }
            Kind::Chance(dice) => dice.whole(0, count as i64 - 1) as usize,
        }
    }
    fn of<T: Clone>(&mut self, all: &[T]) -> T {
        all[self.one(all.len())].clone()
    }

    fn number(&mut self, field: Option<&FieldShape>) -> Value {
        let mut all = vec![1., 0., -1., 0.5, 1e-45, -1e-30, 1e30, -1e30, f32::MAX.into(), f32::MIN.into()];
        if let Kind::Chance(dice) = &mut self.kind {
            let size: f64 = format!("1e{}", dice.whole(-38, 37)).parse().unwrap();
            all.extend([dice.range(-10., 10.), dice.range(-9., 9.) * size, dice.range(0., 1.)]);
        }
        let (min, max) = (field.and_then(|field| field.min), field.and_then(|field| field.max));
        all.retain(|n| min.is_none_or(|min| *n >= min) && max.is_none_or(|max| *n <= max));
        all.extend(min.into_iter().chain(max));
        if !self.whole {
            all.push(1e300);
        }
        json!(self.of(&all))
    }
    fn count(&mut self, name: &str, field: Option<&FieldShape>) -> Value {
        let (low, high): (i128, i128) = match name {
            "u8" => (0, u8::MAX.into()),
            "u16" => (0, u16::MAX.into()),
            "u32" => (0, u32::MAX.into()),
            "i8" => (i8::MIN.into(), i8::MAX.into()),
            "i16" => (i16::MIN.into(), i16::MAX.into()),
            "i32" => (i32::MIN.into(), i32::MAX.into()),
            "i64" | "isize" => (i64::MIN.into(), i64::MAX.into()),
            _ => (0, i128::from(u64::MAX)),
        };
        let low = field.and_then(|field| field.min).map_or(low, |min| low.max(min.ceil() as i128));
        let high = field.and_then(|field| field.max).map_or(high, |max| high.min(max.floor() as i128));
        let mut all = vec![1, 0, -1, 2, 7, 300, 70_000, high, high - 1, low];
        if let Kind::Chance(dice) = &mut self.kind {
            all.extend([dice.whole(0, 100).into(), i128::from(dice.bits()) % (high - low + 1) + low]);
        }
        all.retain(|n| (low..=high).contains(n));
        let n = self.of(&all);
        u64::try_from(n).map_or_else(|_| json!(n as i64), |n| json!(n))
    }
    fn text(&mut self, field: Option<&FieldShape>) -> Value {
        let usual = field.and_then(|field| field.default.as_ref()?.as_str()).unwrap_or("");
        let long = "\u{e9}".repeat(2000);
        json!(self.of(&[
            usual,
            "",
            "x",
            "hero",
            "box",
            "smoke",
            "mannequin",
            "idle",
            "#1",
            "1 2*3",
            "\u{202e}\n\0",
            &long
        ]))
    }

    /// A value of this shape. `deep` is how many others it lies in.
    fn value(&mut self, shape: &Shape, field: Option<&FieldShape>, shapes: &Shapes, deep: usize) -> Value {
        let is_plain = matches!(self.kind, Kind::Plain);
        let mut inner = |shape: &Shape| self.value(shape, None, shapes, deep + 1);
        match shape {
            Shape::Any => Value::Null,
            Shape::Bool => json!(self.one(2) == 1),
            Shape::Whole(name) => self.count(name, field),
            Shape::Number => self.number(field),
            Shape::Text => self.text(field),
            // The parent is written with its name.
            Shape::Handle("parent") => json!(self.of(&["hero", "bare", "thing", "eye", "#1", "", "nobody"])),
            Shape::Handle(_) => {
                let mut all = self.entities.clone();
                if !self.whole {
                    all.push("99v9".into());
                }
                json!(self.of(&all))
            }
            Shape::Vector(name, count) => {
                // Three numbers of a rotation are degrees, and four can have any length.
                let count = if *name == "Quat" { 3 + self.one(2) } else { *count };
                let (own, other) = (self.number(field), self.number(field));
                // All alike, or one that is not.
                let odd = self.one(count + 1);
                (0..count).map(|at| if at == odd { other.clone() } else { own.clone() }).collect()
            }
            Shape::Record(_, fields) => fields.iter().map(|(name, item)| ((*name).to_owned(), inner(item))).collect(),
            Shape::List(item) => {
                let count =
                    if is_plain { 0 } else { self.of(if deep == 0 { &[1, 0, 2, 300][..] } else { &[1, 0, 2] }) };
                (0..count).map(|_| self.value(item, None, shapes, deep + 1)).collect()
            }
            Shape::Array(item, count) => (0..*count).map(|_| inner(item)).collect(),
            Shape::Map(_) if is_plain => json!({}),
            Shape::Map(item) => match self.one(3) {
                0 => json!({"x": self.value(item, None, shapes, deep + 1)}),
                1 => json!({}),
                _ => {
                    json!({"": self.value(item, None, shapes, deep + 1), "\n": self.value(item, None, shapes, deep + 1)})
                }
            },
            Shape::Tuple(all) => all.iter().map(inner).collect(),
            Shape::Optional(_) if is_plain || self.one(4) == 1 => Value::Null,
            Shape::Optional(item) => self.value(item, field, shapes, deep),
            Shape::Either(all) => {
                let item = self.of(all);
                self.value(&item, field, shapes, deep)
            }
            Shape::Named(name) => match shapes.get(name).map(|shape| &shape.kind) {
                Some(TypeKind::Struct { list, fields }) => self.fields(fields, *list, shapes, deep),
                Some(TypeKind::Enum { variants }) => {
                    // One that holds itself has an end.
                    let last = variants.iter().filter(|_| deep > 5).find(|one| one.fields.is_empty());
                    let one = last.unwrap_or(&variants[self.one(variants.len())]);
                    let held = match (&one.fields[..], one.bare) {
                        ([], _) => return one.name.into(),
                        ([only], true) => self.value(&only.shape, Some(only), shapes, deep + 1),
                        (fields, _) => self.fields(fields, one.list, shapes, deep),
                    };
                    json!({one.name: held})
                }
                None => Value::Null,
            },
        }
    }
    fn fields(&mut self, fields: &[FieldShape], list: bool, shapes: &Shapes, deep: usize) -> Value {
        if list {
            return fields.iter().map(|one| self.value(&one.shape, Some(one), shapes, deep + 1)).collect();
        }
        let mut all = agentengine_reflect::Map::new();
        let skips = if deep == 0 && self.whole { self.skips.clone() } else { Vec::new() };
        for one in fields.iter().filter(|one| !skips.contains(&one.name)) {
            let comes = match self.kind {
                Kind::Plain => one.default.is_none(),
                Kind::Next(_) => !one.transient && deep < 6,
                Kind::Chance(_) => one.default.is_none() || deep < 6 && self.one(2) == 1,
            };
            if comes {
                all.insert(one.name.to_owned(), self.value(&one.shape, Some(one), shapes, deep + 1));
            }
        }
        Value::Object(all)
    }
}

/// Something in a component that can be written alone.
struct Part {
    path: String,
    shape: Shape,
    field: Option<FieldShape>,
}
fn parts(shape: &Shape, at: &str, shapes: &Shapes, deep: usize, found: &mut Vec<Part>) {
    if deep > 3 {
        return;
    }
    match shape {
        Shape::Optional(item) => parts(item, at, shapes, deep, found),
        Shape::List(item) | Shape::Array(item, _) => {
            // First the item, because without one nothing in it can be written.
            let path = format!("{at}/0");
            found.push(Part { path: path.clone(), shape: (**item).clone(), field: None });
            parts(item, &path, shapes, deep + 1, found);
        }
        Shape::Vector(name, _) => {
            let path = format!("{at}/{}", if *name == "Color" { "r" } else { "x" });
            found.push(Part { path, shape: Shape::Number, field: None });
        }
        Shape::Named(name) => {
            let Some(TypeKind::Struct { list: false, fields }) = shapes.get(name).map(|shape| &shape.kind) else {
                return;
            };
            // The cells of a tile map have paths of their own, and these are as far apart as numbers go.
            if fields.iter().any(|one| one.name == "legend") {
                let cells = ["-2147483648,0", "2147483646,0", "2147483647,0", "0,-2147483648", "0,2147483646"];
                found.extend(cells.map(|cell| Part {
                    path: format!("{at}/{cell}"),
                    shape: Shape::Whole("u8"),
                    field: None,
                }));
            }
            for one in fields {
                let path = format!("{at}/{}", one.name);
                found.push(Part { path: path.clone(), shape: one.shape.clone(), field: Some(one.clone()) });
                parts(&one.shape, &path, shapes, deep + 1, found);
            }
        }
        _ => {}
    }
}

/// What there is to write in each round.
struct Values {
    seed: u64,
    shapes: Shapes,
    all: BTreeMap<&'static str, Shape>,
    /// The components, and then the parts of the state.
    names: Vec<(&'static str, Vec<&'static str>)>,
    with: With,
    entities: Vec<String>,
}
/// Those of one round, each with its path below an entity.
struct Acts {
    /// First whole components with only what has to be there, then parts of them.
    all: Vec<(String, Value)>,
    with: With,
    /// After so many of them the whole components come once more.
    by_part: usize,
    /// After so many of them they are taken away.
    whole: usize,
}

impl Values {
    fn new(seed: u64, base: &Base, world: &World, with: With) -> Self {
        let mut shapes = Shapes::default();
        let mut all = base.types.shapes(&mut shapes);
        all.insert("parent", Shape::Handle("parent"));
        let written = table::written().filter(|(name, is_named, _)| with.has(name, *is_named));
        let mut names: Vec<_> = written.map(|(name, _, kept)| (name, kept)).collect();
        assert!(names.iter().all(|(name, _)| all.contains_key(name)), "the game has them all");
        if with.names {
            let mut found = Vec::new();
            parts(&Stage::describe(&mut shapes), "", &shapes, 0, &mut found);
            for part in PARTS {
                let own = found.iter().find(|one| one.path.strip_prefix('/') == Some(part));
                all.insert(part, own.unwrap_or_else(|| panic!("no `{part}`")).shape.clone());
                names.push((part, Vec::new()));
            }
        }
        let entities = with.targets().map(|name| world.find(name).unwrap().to_string()).collect();
        Self { seed, shapes, all, names, with, entities }
    }

    /// How a failure names what came last.
    fn said(&self, round: usize, path: &str, value: &Value) -> String {
        let mut text = value.to_string();
        if text.len() > 300 {
            text.truncate(text.floor_char_boundary(300));
            text += "..";
        }
        format!("SEED={} WITH={:?} ROUND={round}: `{path}` = {text}", self.seed, self.with)
    }

    /// The first `PASSES` rounds of each component go through all kinds of values. After them one or two components get what
    /// the seed and the number of the round say, so each round can be done alone.
    fn acts(&self, round: usize) -> Acts {
        let count = self.names.len();
        let mut dice = Random::new(self.seed.wrapping_mul(1 << 32).wrapping_add(round as u64));
        let is_next = round < count * PASSES;
        let mut names = vec![if is_next { round % count } else { dice.whole(0, count as i64 - 1) as usize }];
        if !is_next && dice.chance(0.5) {
            names.push(dice.whole(0, count as i64 - 1) as usize);
            names.dedup();
        }
        let names: Vec<_> = names.into_iter().map(|at| self.names[at].clone()).collect();
        let mut pick = Pick { kind: Kind::Plain, whole: true, skips: Vec::new(), entities: self.entities.clone() };
        let mut acts = Vec::new();
        let mut found = Vec::new();
        for (name, _) in &names {
            // A room of the default size is none.
            let value = match *name {
                "mirror_room" => json!({"size": [4, 4, 4]}),
                _ => pick.value(&self.all[name], None, &self.shapes, 0),
            };
            acts.push(((*name).to_owned(), value));
            parts(&self.all[name], name, &self.shapes, 0, &mut found);
        }
        if !is_next {
            dice.shuffle(&mut found);
            found.truncate(8);
        }
        pick.kind = if is_next { Kind::Next(round / count) } else { Kind::Chance(dice) };
        pick.whole = false;
        for part in &found {
            acts.push((part.path.clone(), pick.value(&part.shape, part.field.as_ref(), &self.shapes, 1)));
        }
        let by_part = acts.len();
        pick.whole = true;
        for (name, skips) in &names {
            pick.skips.clone_from(skips);
            acts.push(((*name).to_owned(), pick.value(&self.all[name], None, &self.shapes, 0)));
        }
        let whole = acts.len();
        acts.extend(
            names.iter().filter(|(name, _)| !PARTS.contains(name)).map(|(name, _)| ((*name).into(), Value::Null)),
        );
        Acts { all: acts, with: self.with, by_part, whole }
    }
}

impl Acts {
    /// One of them in each tick for all targets, in the world that is at this path. The first tick is without any, and
    /// after the last act nobody writes any more.
    fn script(&self, world: &str) -> Script {
        let write = |(path, value): &(String, Value)| -> Vec<Value> {
            if PARTS.iter().any(|part| path.starts_with(part)) {
                return vec![json!(["write", path, value])];
            }
            self.with.targets().map(|one| json!(["write", format!("{world}/{one}/{path}"), value])).collect()
        };
        Script(vec![[vec![]].into_iter().chain(self.all.iter().map(write)).chain([vec![]]).collect()])
    }
}

/// What the thread with the game does now, since when, and how long it may take.
type Now = Arc<Mutex<(Instant, Duration, String)>>;

struct Rounds {
    values: Values,
    now: Now,
    play: Play<Stage>,
    /// Before anybody has written anything.
    start: Vec<u8>,
    /// How many pipelines there are after the first picture. None if this card has no room for them.
    ready: Option<usize>,
    slow: Vec<(Duration, String)>,
    _root: TempDir,
}

impl Rounds {
    fn new(seed: u64, now: Now, with: With, draws: bool) -> Self {
        WITH.set(with);
        let root = folder();
        let base = format!("{BASE}{}", if with.full { FULL } else { "" });
        for (path, text) in [
            ("maps/stage.toml", "cell = 100\nnear = 1\nahead = 1\nalways = ['base']\ncells = 'grid/*'"),
            ("scenes/base.toml", &base),
            ("hill.toml", "grid = { size = [16, 16] }\ntags.solid = [0]\nslopes = { 1 = [1, 0] }"),
            ("scenes/grid/0_0.toml", "[entities.remote]\nat = [8, 1, 6]"),
        ] {
            let file = root.path().join("assets").join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        let tiles = agentengine_testkit::Image { width: 32, height: 16, rgba: vec![200; 4 * 32 * 16] };
        tiles.write_png(root.path().join("assets/hill.png")).unwrap();
        install(root.path(), "lamps", "", &fixed(json!([]), json!(1)));
        let active = vec![Choice::with_code("lamps")];
        let mut play = Play::<Stage>::with_mods(root.path(), 1, None, &Selection { active }).unwrap();
        play.host.session.loud = false;
        play.step(1);
        let values = Values::new(seed, play.host.session.base(), &play.game().map.world, with);
        let start = play.save_bytes();
        let slow = Vec::new();
        let mut own = Self { values, now, play, start, ready: None, slow, _root: root };
        if draws {
            own.play.host.take(&Self::shot()).unwrap();
            own.ready = Some(own.play.host.painter().unwrap().gpu.pipelines_made());
        }
        own
    }
    fn shot() -> Shot {
        Shot { grain: false, ..Shot::new([96, 64]) }
    }

    /// Do something that can hang, with a word for whoever has to find out.
    fn try_out<T>(&mut self, what: &str, act: impl FnOnce(&mut Self) -> T) -> T {
        let began = Instant::now();
        *self.now.lock().unwrap() = (began, LIMIT, what.to_owned());
        let result = act(self);
        self.slow.push((began.elapsed(), what.to_owned()));
        self.slow.sort_by_key(|one| std::cmp::Reverse(one.0));
        self.slow.truncate(5);
        result
    }

    /// See [`Values::acts`].
    fn round(&mut self, round: usize, draws: bool) {
        let acts = self.values.acts(round);
        self.play.load_bytes(&self.start).unwrap();
        // The game has made one tick already.
        self.play.host.session.run_mods(&["lamps".to_owned()], Box::new(acts.script("map/world")));
        for (at, (path, value)) in acts.all.iter().enumerate() {
            let what = self.values.said(round, path, value);
            self.try_out(&what, |own| {
                own.play.step(1);
                assert!(own.play.host.session.broken.is_none(), "{:?}", own.play.host.session.broken);
            });
            // Beside the first one a second one may find no room below the limits.
            if at == 0 && !PARTS.contains(&path.as_str()) {
                let world = &self.play.game().map.world;
                let has = |one: &str| {
                    let one = world.find(one).unwrap();
                    if path == "parent" { world.parent(one).is_some() } else { world.component(one, path).is_some() }
                };
                assert!(self.values.with.targets().any(has), "nobody has got `{path}`: {:?}", self.play.log());
            }
            if [acts.by_part, acts.whole, acts.all.len()].contains(&(at + 1)) {
                self.look(&what, draws);
            }
        }
    }

    /// The game can show it, and somebody who comes back finds the same.
    fn look(&mut self, what: &str, draws: bool) {
        if let Some(ready) = self.ready.filter(|_| draws) {
            self.try_out(&format!("a picture after {what}"), |own| own.play.host.take(&Self::shot()).unwrap());
            let made = self.play.host.painter().unwrap().gpu.pipelines_made();
            // Nobody can make ready all that a sky can be.
            assert!(made == ready || self.values.with.sky, "it compiles in play");
        }
        self.try_out(&format!("a save and a load after {what}"), |own| {
            let save = own.play.save_bytes();
            let hash = own.play.host.session.hash();
            own.play.load_bytes(&save).unwrap();
            assert_eq!(own.play.host.session.hash(), hash, "it is another state after a load");
        });
    }
}

fn all(seed: u64, with: With, rounds: impl FnOnce(usize) -> Vec<usize> + Send + 'static, draws: usize) {
    let software = software_world();
    let fits = with.draws(software.is_some());
    let now: Now = Arc::new(Mutex::new((Instant::now(), LOADS, "the first picture".into())));
    let own = now.clone();
    watched(&now, move || {
        let mut all = Rounds::new(seed, own, with, fits);
        let rounds = rounds(all.values.names.len());
        for (at, round) in rounds.iter().enumerate() {
            all.round(*round, at % draws == 0);
        }
        eprintln!("{} rounds. The slowest:", rounds.len());
        all.slow.iter().for_each(|(time, what)| eprintln!("{time:?} {}", what.chars().take(200).collect::<String>()));
    });
}

/// One of the threads has the game and the other one looks at the clock.
fn watched(now: &Now, work: impl FnOnce() + Send + 'static) {
    let work = std::thread::Builder::new().stack_size(8 << 20).spawn(work).unwrap();
    let doing = || now.lock().unwrap().clone();
    while !work.is_finished() {
        std::thread::sleep(Duration::from_millis(20));
        let (since, limit, what) = doing();
        assert!(since.elapsed() < limit || work.is_finished(), "it hangs: {what}");
    }
    if let Err(panic) = work.join() {
        let why = panic.downcast_ref::<String>().cloned();
        let why = why.or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_owned()));
        panic!("{}\n{}", doing().2, why.unwrap_or_default());
    }
}

/// Each component once with the first of these kinds, and some by chance.
fn once(with: With) {
    let rounds =
        |count: usize| -> Vec<usize> { (0..count).chain(PASSES * count..PASSES * count + count / 2).collect() };
    all(1, with, rounds, 3);
}
#[test]
fn whatever_fits_a_component_the_game_goes_on() {
    once(With::ALL[0]);
}
#[test]
fn whatever_fits_a_component_a_game_with_much_in_it_goes_on() {
    once(With::ALL[1]);
}
#[test]
fn whatever_fits_what_a_right_names_the_game_goes_on() {
    once(With::ALL[2]);
}
#[test]
fn whatever_fits_what_a_right_names_a_game_with_much_in_it_goes_on() {
    once(With::ALL[3]);
}
#[test]
fn whatever_fits_the_sky_too_the_game_goes_on() {
    once(With::ALL[4]);
}

/// `SEED`, and the rounds that somebody has asked for: all of them and then by chance up to `ROUNDS`, without those before
/// `FROM`, or `ROUND` alone.
fn asked() -> (u64, impl FnOnce(usize) -> Vec<usize> + Send + 'static) {
    let number = |name: &str| std::env::var(name).ok().map(|text| text.parse::<u64>().expect("a number"));
    let (first, last, only) = (number("FROM").unwrap_or(0), number("ROUNDS"), number("ROUND"));
    let rounds = move |count: usize| -> Vec<usize> {
        match only {
            Some(only) => vec![only as usize],
            None => (first as usize..last.map_or(2 * PASSES * count, |last| last as usize)).collect(),
        }
    };
    (number("SEED").unwrap_or(1), rounds)
}

/// All of them, and then by chance up to `ROUNDS`. `SEED` gives others, `FROM` leaves out those before it, and `ROUND` is
/// one of them alone. `WITH` is one of [`With::ALL`].
#[test]
#[ignore = "it takes minutes"]
fn whatever_fits_a_component_the_game_goes_on_for_long() {
    let with = std::env::var("WITH").map_or(0, |text| text.parse::<usize>().expect("a number"));
    let (seed, rounds) = asked();
    all(seed, With::ALL[with], rounds, 1);
}

/// The shaders of a map are loaded before it begins. So they are also for what a mod can bring to the light and the lens,
/// and for a game without what it can take away.
#[test]
fn what_a_mod_brings_to_the_light_or_takes_away_is_ready() {
    let software = software_world();
    let write = |path: &str, value: Value| json!(["write", format!("map/world/{path}"), value]);
    let stars = [
        write("thing/blocks_light", json!({"size": [1, 1, 1]})),
        write("thing/material", json!({"polish": true, "roughness": 0.1})),
        write("thing/material", json!({"finish": "glass"})),
        json!(["remove", "hall"]),
    ];
    let named = [
        write("eye/camera/focus", json!(4)),
        write("eye/camera/autofocus", json!(true)),
        write("hall/probes", json!(null)),
        write("hall/mirror_room", json!(null)),
        write("hall/air", json!(null)),
    ];
    for (with, acts) in [(With::ALL[1], &stars[..]), (With::ALL[3], &named)] {
        let fits = with.draws(software.is_some());
        let mut own = Rounds::new(1, Arc::new(Mutex::new((Instant::now(), LOADS, String::new()))), with, fits);
        let before = own.play.step(1).host.session.hash();
        for act in acts {
            own.play.load_bytes(&own.start).unwrap();
            own.play.host.session.run_mods(&["lamps".to_owned()], Box::new(Script(vec![vec![vec![act.clone()]]])));
            own.play.step(1);
            assert_ne!(own.play.host.session.hash(), before, "{act} has done nothing: {:?}", own.play.log());
            own.look(&act.to_string(), true);
        }
    }
}
