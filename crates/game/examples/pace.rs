//! How fast the engine is, measured with a camp that has what a normal game has, and whether that has changed:
//!
//! ```sh
//! pace() { cargo run --release -p agentengine-game --example pace -- "$@"; }
//! pace                              # the times of this code
//! pace --write target/pace.txt      # the same, and keep them, with the program itself beside the file
//! pace --against target/pace.txt    # is the code of now slower? Then it says what, and ends with the code 1
//! pace --with lamps                 # what one more thing costs, see `WITH`; `bloom`, `film` and `focus` have a `tone`
//! pace --window --scene lamps       # look at it
//! ```
//!
//! Other programs use the computer too, so no time is compared with one of yesterday: both programs play in turns, a
//! tenth of a second each, and what seems slower is played again, up to three times as many rounds.
use agentengine_game::{Focus, Probes, SkyAir, Solid, Tone, Turns, Water, land::Scatter};
use agentengine_game::{math::real, prelude::*, reflect::closest};
use agentengine_remote::{Client, entries};
use std::path::{Path, PathBuf};
use std::process::{Child, Command as Process, ExitCode, Stdio};
use std::time::{Duration, Instant};

/// What can be added to the camp. It is off without `--with NAME`. One line each.
const WITH: &[(&str, fn(&mut World))] = &[
    ("air", |world| sky(world).air = Some(SkyAir { density: 0.03, ..SkyAir::default() })),
    ("bloom", |world| {
        let sky = sky(world);
        (sky.tone, sky.bloom, sky.halation) = (Some(Tone::Agx), 0.3, 0.5);
    }),
    // All that the last step can do.
    ("film", |world| {
        let sky = sky(world);
        (sky.tone, sky.bloom, sky.halation, sky.grain) = (Some(Tone::Agx), 0.3, 0.5, 0.15);
        sky.lut = Some("film.cube".into());
    }),
    ("focus", |world| {
        let (walker, camera) = (world.find("walker 0"), world.first::<Camera>().map(|(camera, _)| camera));
        let camera = camera.and_then(|camera| world.get_mut::<Camera>(camera)).expect("the camp has a camera");
        *camera = Camera { focus: walker.map(Focus::On), aperture: 1.4, ..Camera::lens(85.) };
        sky(world).tone = Some(Tone::Agx);
    }),
    ("lamps", |world| (3..27).for_each(|i| lamp(world, i))),
    ("occlusion", |world| sky(world).occlusion = 1.),
    ("probes", |world| {
        let grid = Probes { size: Vec3::new(20., 8., 24.), spacing: 2. };
        _ = add(world, "probes", Vec3::new(0., 3.5, -5.), grid);
    }),
    ("tone", |world| sky(world).tone = Some(Tone::Agx)),
    ("water", |world| _ = add(world, "pond", Vec3::new(3., 0.05, -4.), Water::default())),
];

#[derive(Clone, Reflect)]
struct Camp {
    world: World,
    physics: Physics,
    walkers: Vec<Entity>,
    camera: Entity,
}

fn sky(world: &mut World) -> &mut Sky {
    let (sky, _) = world.first::<Sky>().expect("the camp has a sky");
    world.get_mut::<Sky>(sky).expect("it was found")
}
fn add(world: &mut World, name: &str, at: Vec3, what: impl Component) -> Entity {
    let entity = world.spawn(name);
    world.with(entity, Transform::at(at)).with(entity, what);
    entity
}
/// Around the middle, `out` metres away from it, after a turn of so many degrees.
fn around(turn: f64, out: f64) -> Vec3 {
    Vec3::new((real::sin(turn.to_radians()) * out) as f32, 0., (real::cos(turn.to_radians()) * out) as f32 - 4.)
}
fn lamp(world: &mut World, i: u32) {
    let at = around(f64::from(i) * 137.5, 6.) + Vec3::UP * 2.2;
    let lamp = add(world, &format!("lamp {i}"), at, Light::lamp(Color::rgb(1., 0.7, 0.4), 2., 8.));
    world.with(lamp, Mesh::ball(0.12)).with(lamp, Material::glowing(Color::rgb(1., 0.8, 0.5), 3.));
}

impl Game for Camp {
    const NAME: &str = "pace";
    type Command = ();

    fn scenes() -> Vec<String> {
        WITH.iter().map(|(name, _)| (*name).to_owned()).collect()
    }
    fn new(start: &mut Start) -> Result<Self> {
        let world = &mut start.world();
        add(world, "sky", Vec3::ZERO, Sky { sun: Some([38., 130.]), fog: Some(90.), ..Sky::new(Mood::Day) });
        let ground = add(world, "ground", Vec3::DOWN * 0.5, Mesh::cuboid(80., 1., 80.));
        world.with(ground, Material::color(Color::rgb(0.45, 0.52, 0.36)).texture("grid", 4.)).with(ground, Solid {});
        for i in 0..4 {
            let at = Vec3::new(if i % 2 == 0 { -9. } else { 9. }, 1.5, i as f32 * -5.);
            let house = add(world, &format!("house {i}"), at, Mesh::rounded(Vec3::new(4., 3., 4.), 0.1));
            world.with(house, Material::color(Color::rgb(0.8, 0.72, 0.6)).texture("checker", 1.)).with(house, Solid {});
        }
        let wood = Scatter { area: Some(vec2(60., 20.)), density: 4., ..Scatter::default() };
        add(world, "trees", Vec3::new(0., 0., -26.), wood);
        for i in 0..48 {
            let at = Vec3::new((i % 4) as f32 * 1.1 - 6., 0.5 + (i / 16) as f32, (i / 4 % 4) as f32 * -1.1 - 2.);
            let load = add(world, &format!("crate {i}"), at, Mesh::cube(1.));
            // They never rest, so that every tick has the same work.
            world.with(load, Solid {}).with(load, Body { can_sleep: false, ..Body::dynamic() });
            let shade = 0.5 + 0.1 * f64::from(i % 5);
            world.with(load, Material::color(Color::rgb(shade, shade * 0.7, shade * 0.45)).rough(0.8));
        }
        (0..3).for_each(|i| lamp(world, i));
        let torch = Light::spot(Color::rgb(1., 0.85, 0.6), 6., 16., 30.);
        let torch = add(world, "torch", Vec3::ZERO, torch);
        world.with(torch, Transform::at(Vec3::new(4., 5., 2.)).look_at(Vec3::new(0., 0., -5.)));
        for (i, effect) in ["fire", "smoke", "sparks"].into_iter().enumerate() {
            add(world, effect, Vec3::new(1.5 * i as f32, 0.1, -3.), Emitter::new(effect, 0));
        }
        let mut walkers = Vec::new();
        for i in 0..4 {
            let at = around(f64::from(i) * 90., 4.) + Vec3::RIGHT * 2.;
            let walker = add(world, &format!("walker {i}"), at, Animator::with_graph("mannequin", "person"));
            world.with(walker, Character::default()).with(walker, Turns::default());
            walkers.push(walker);
        }
        let camera = add(world, "camera", Vec3::ZERO, Camera::fov(55.));
        for (_, more) in WITH.iter().filter(|(name, _)| start.scene.as_deref() == Some(name)) {
            more(world);
        }
        Ok(Self { world: std::mem::take(world), physics: Physics::new(), walkers, camera })
    }
    fn step(&mut self, step: &mut Step<()>) {
        for (i, walker) in self.walkers.iter().enumerate() {
            let way =
                Quat::from_axis_angle(Vec3::UP, (step.time * 40. + i as f64 * 90.).to_radians()) * Vec3::FORWARD * 3.;
            self.world.get_mut::<Character>(*walker).into_iter().for_each(|one| one.walk = way);
        }
        step.physics(&mut self.world, &mut self.physics);
        // It moves, so that nothing can be kept from the picture before.
        let from = Vec3::new(real::sin(step.time * 0.5) as f32 * 2., 4.2, 9.);
        self.world.with(self.camera, Transform::at(from).look_at(Vec3::new(0., 1., -5.)));
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    fn draw(&self, frame: &mut Frame) {
        for walker in &self.walkers {
            if let Some(at) = frame.at(frame.place(*walker).origin + Vec3::UP * 2.) {
                frame.text(&self.world.label(*walker), at, 18., Color::WHITE);
            }
        }
    }
    fn ui(&self, ui: &mut Ui, _: &mut Vec<()>) {
        ui.anchor(Anchor::TopLeft).width(260).id("camp").panel(|ui| {
            ui.heading("Camp");
            for (name, part) in [("Health", 0.8), ("Food", 0.55), ("Wood", 0.3)] {
                ui.row(|ui| {
                    ui.width(70).label(format!("{name}:"));
                    ui.grow(1).progress(name, part);
                });
            }
        });
        ui.anchor(Anchor::Bottom).id("keys").panel(|ui| ui.caption("WASD walk   E gather   Tab bag   Esc menu"));
    }
}

/// A table of colors that is a little warmer.
fn colors() -> String {
    let side = |i: usize| i as f32 / 32.;
    let color = |i: usize| (side(i % 33), side(i / 33 % 33), side(i / 1089));
    let line = |(r, g, b): (f32, f32, f32)| format!("{:.5} {:.5} {:.5}\n", r.powf(0.95), g, b.powf(1.05));
    (0..33 * 1089).map(|i| line(color(i))).fold("LUT_3D_SIZE 33\n".into(), |all: String, line| all + &line)
}

/// Starts and plays of one half of a round, and rounds of a measurement. A round is short, so that both programs meet the
/// same load, and its starts are new, because each start puts code and data elsewhere, which alone makes a few percent.
const STARTS: usize = 2;
const PLAYS: usize = 3;
const ROUNDS: usize = 9;
/// What is slower by more than this part is told, if it is no noise.
const MUCH: f64 = 0.05;
/// Nobody sees less than this, in milliseconds.
const LITTLE: f64 = 0.01;

const ANSWER: &str = "start to first answer";
const PICTURE: &str = "start to first picture";
const TICK: &str = "a tick between two pictures";
/// The time of a thousand, which is shown as how many there are in a second.
const TICKS: &str = "ticks per second, no pictures";
const PROCESSOR: &str = "a picture, on the processor";
const CARD: &str = "a picture, on the graphics card";

/// Times in milliseconds by their name, in the order in which they came.
type Times = Vec<(String, Vec<f64>)>;

fn add_time(times: &mut Times, name: &str, ms: f64) {
    match times.iter_mut().find(|(own, _)| own == name) {
        Some((_, all)) => all.push(ms),
        None => times.push((name.to_owned(), vec![ms])),
    }
}

/// What is exact and not measured.
#[derive(Clone, Debug, Default, PartialEq)]
struct Counts {
    pipelines: u64,
    triangles: u64,
    draws: u64,
    passes: Vec<String>,
    /// Of the first state.
    hash: String,
    card: String,
}

/// A program, and what is added to its camp.
type Program<'a> = (&'a Path, Option<&'a str>);

struct Running {
    child: Child,
    client: Client,
    root: tempfile::TempDir,
}
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn ms(began: Instant) -> f64 {
    began.elapsed().as_secs_f64() * 1e3
}

impl Running {
    fn start((program, with): Program, times: &mut Times, counts: &mut Counts) -> Result<Self> {
        let root = tempfile::tempdir()?;
        if with == Some("film") {
            std::fs::create_dir(root.path().join("assets"))?;
            std::fs::write(root.path().join("assets/film.cube"), colors())?;
        }
        let mut process = Process::new(program);
        process.current_dir(root.path()).args(["--headless", "--mute", "--root", "."]).stdout(Stdio::null());
        process.args(with.map(|name| format!("--scene={name}")));
        // It ends also when this program is killed.
        process.env(agentengine_remote::KEEP, "10");
        let began = Instant::now();
        let failed = |why: String| Fault::new(format!("{}: {why}", program.display()));
        let mut child = process.spawn().map_err(|e| failed(e.to_string()))?;
        let client = loop {
            if let Some(Ok(Some(client))) = entries(root.path()).into_iter().next().map(|entry| entry.connect()) {
                break client;
            }
            if let Some(end) = child.try_wait()? {
                return Err(failed(format!("it has ended before its first answer: {end}")));
            }
            if began.elapsed() > Duration::from_secs(30) {
                let _ = child.kill();
                return Err(failed("no answer in 30 seconds".into()));
            }
            std::thread::sleep(Duration::from_micros(100));
        };
        let mut run = Self { child, client, root };
        counts.hash = run.ask("hash", json!({}))?.to_string();
        add_time(times, ANSWER, ms(began));
        let file = run.root.path().join("first.png");
        run.ask("shot", json!({"file": file, "size": [1280, 720]}))?;
        add_time(times, PICTURE, ms(began));
        Ok(run)
    }

    fn ask(&mut self, verb: &str, args: Value) -> Result<Value> {
        self.client.call(verb, args).map(|answer| answer.value).map_err(|e| Fault::new(format!("`{verb}`: {e}")))
    }

    /// Some ticks alone, then some with their pictures.
    fn play(&mut self, times: &mut Times, counts: &mut Counts) -> Result<()> {
        for _ in 0..4 {
            let began = Instant::now();
            self.ask("step", json!({"count": 50}))?;
            add_time(times, TICKS, ms(began) / 50. * 1000.);
        }
        let all = self.ask("pace", json!({"count": 15, "size": [1920, 1080]}))?;
        for one in all.as_array().into_iter().flatten() {
            add_time(times, TICK, one["tick"].as_f64().unwrap_or_default());
            let mut sums: Times = Vec::new();
            let mut names = Vec::new();
            for pass in one["frame"].as_array().into_iter().flatten() {
                let (name, ms) = (pass["pass"].as_str().unwrap_or_default(), pass["ms"].as_f64().unwrap_or_default());
                let name = match name {
                    "whole" => CARD,
                    name if name.ends_with("(processor)") => PROCESSOR,
                    name => {
                        names.push(name.to_owned());
                        name
                    }
                };
                add_time(&mut sums, name, ms);
            }
            sums.iter().for_each(|(name, all)| add_time(times, name, all.iter().sum()));
            if names.len() > counts.passes.len() {
                counts.passes = names;
            }
        }
        let drawn = self.ask("drawn", json!({}))?;
        let count = |key: &str| drawn[key].as_u64().unwrap_or_default();
        (counts.pipelines, counts.triangles, counts.draws) = (count("pipelines"), count("triangles"), count("draws"));
        counts.card = drawn["card"].as_str().unwrap_or_default().to_owned();
        Ok(())
    }
}

/// Let the programs play in turns. For each its rounds, and what was counted.
fn measure(programs: &[Program]) -> Result<Vec<(Vec<Times>, Counts)>> {
    let count = programs.len();
    let mut all = vec![(Vec::new(), Counts::default()); count];
    // One that runs already, as this one does, starts faster than one that lies there. New copies are equal.
    let folder = tempfile::tempdir()?;
    let mut copies = Vec::new();
    for (i, (program, _)) in programs.iter().enumerate() {
        let copy = folder.path().join(format!("{i}{}", std::env::consts::EXE_SUFFIX));
        std::fs::copy(program, &copy).map_err(|e| Fault::from(e).at(program.display().to_string(), 0))?;
        copies.push(copy);
    }
    let programs: Vec<Program> = copies.iter().zip(programs).map(|(copy, (_, with))| (copy.as_path(), *with)).collect();
    // The first time the system looks through a program, and compiles its shaders.
    for program in &programs {
        Running::start(*program, &mut Times::new(), &mut Counts::default())?;
    }
    for _ in 0..ROUNDS {
        let mut times = vec![Times::new(); count];
        // Who begins starts a few percent faster, also the next times. So each program begins once in every round.
        for first in 0..count {
            let order = |turn: usize| (0..count).map(move |i| (i + first + turn) % count);
            let mut running: Vec<Option<Running>> = programs.iter().map(|_| None).collect();
            for i in (0..STARTS).flat_map(order) {
                running[i] = None;
                running[i] = Some(Running::start(programs[i], &mut times[i], &mut all[i].1)?);
            }
            for i in (0..PLAYS).flat_map(order) {
                running[i].as_mut().expect("it was started").play(&mut times[i], &mut all[i].1)?;
            }
        }
        times.into_iter().zip(&mut all).for_each(|(times, (rounds, _))| rounds.push(times));
    }
    Ok(all)
}

/// The number at a part of the way through the sorted ones.
fn at(numbers: &mut [f64], part: f64) -> f64 {
    numbers.sort_by(f64::total_cmp);
    numbers.get((numbers.len() as f64 * part) as usize).copied().unwrap_or_default()
}

/// One time of both programs.
#[derive(Debug)]
struct Row {
    name: String,
    /// The median and the best tenth of all rounds: of the other program and of this one.
    times: [[f64; 2]; 2],
    /// By which part this one is slower, and how far that could be wrong.
    change: f64,
    noise: f64,
    /// The same in milliseconds.
    more: f64,
    is_slower: bool,
}

/// Compare the best tenth of each round with that of the other program in the same round. What else the computer did
/// then has slowed both.
fn compare(name: &str, old: &[Times], new: &[Times]) -> Row {
    let rounds = |all: &[Times]| -> Vec<Vec<f64>> {
        let of = |times: &Times| times.iter().find(|(own, _)| own == name).map(|(_, all)| all.clone());
        all.iter().map(|times| of(times).unwrap_or_default()).collect()
    };
    let (old, new) = (rounds(old), rounds(new));
    let best = |rounds: &[Vec<f64>]| rounds.iter().map(|all| at(&mut all.clone(), 0.1)).collect::<Vec<_>>();
    let (a, b) = (best(&old), best(&new));
    let mut ratios: Vec<f64> = a.iter().zip(&b).filter(|(a, _)| **a > 0.).map(|(a, b)| b / a).collect();
    let mut more: Vec<f64> = a.iter().zip(&b).map(|(a, b)| b - a).collect();
    let middle = at(&mut ratios, 0.5);
    // The truth is nearly always between the second from below and the second from above of nine, and nearer to the middle
    // of more.
    let count = ratios.len() as f64;
    let out = (count / 2. - count.sqrt()).max(0.) as usize;
    let number = |i: usize| ratios.get(i).copied().unwrap_or(middle);
    let (low, high) = (number(out), number(ratios.len().wrapping_sub(1 + out)));
    let least = |all: &[f64]| all.iter().copied().fold(f64::MAX, f64::min);
    let more = at(&mut more, 0.5);
    // In the middle, in most rounds, and in the quietest one too.
    let is_slower = middle > 1. + MUCH && low > 1. && least(&b) > least(&a) * (1. + MUCH / 2.) && more > LITTLE;
    let times = [old, new].map(|rounds| {
        let mut all = rounds.concat();
        [at(&mut all, 0.5), at(&mut all, 0.1)]
    });
    Row { name: name.to_owned(), times, change: middle - 1., noise: (high - low) / 2., more, is_slower }
}

/// All times that this program knows, and those that only the other one has.
fn rows(old: &[Times], new: &[Times]) -> Vec<Row> {
    let mut names: Vec<&str> = vec![ANSWER, PICTURE, TICK, TICKS, PROCESSOR, CARD];
    for (name, _) in new.iter().chain(old).flatten() {
        if !names.contains(&name.as_str()) {
            names.push(name);
        }
    }
    names.into_iter().map(|name| compare(name, old, new)).collect()
}

/// What this program has more of than the other: that is exact, so one is enough.
fn grown(old: &Counts, new: &Counts) -> Vec<String> {
    let mut out = Vec::new();
    if new.pipelines > old.pipelines {
        out.push(format!("more pipelines: {} -> {}", old.pipelines, new.pipelines));
    }
    let mut known = old.passes.clone();
    for name in &new.passes {
        match known.iter().position(|own| own == name) {
            Some(i) => drop(known.swap_remove(i)),
            None => out.push(format!("one more pass: {name}")),
        }
    }
    out
}

/// `old` is `None` when nothing is compared.
fn table(rows: &[Row], old: Option<&Counts>, new: &Counts) -> String {
    let mut out = format!("{:30}", format!("{}, 1920x1080, ms", new.card));
    if old.is_some() {
        out += &format!("{:>18}{:>18}{:>12}{:>8}\n{:30}", "before", "now", "slower by", "noise", "");
        out += &format!("{:>9}{:>9}", "median", "best");
    }
    out += &format!("{:>9}{:>9}\n", "median", "best");
    for row in rows {
        let is_pass = new.passes.contains(&row.name) || old.is_some_and(|old| old.passes.contains(&row.name));
        // Nobody wants to read of a pass that takes nothing.
        if is_pass && !row.is_slower && row.times[0][0].max(row.times[1][0]) < 2. * LITTLE {
            continue;
        }
        out += &format!("{:30}", if is_pass { format!("  {}", row.name) } else { row.name.clone() });
        for time in row.times.iter().skip(usize::from(old.is_none())).flatten() {
            let time = if row.name == TICKS { 1e6 / time.max(1e-9) } else { *time };
            let digits = if time < 10. { 3 } else { usize::from(time < 1000.) };
            out += &format!("{time:>9.digits$}");
        }
        if old.is_some() {
            let mark = if row.is_slower { "  <" } else { "" };
            match row.times.map(|[median, _]| median > 0.) {
                [true, true] => {
                    out += &format!("{:>+10.1} %{:>6.1} %{mark}", row.change * 100., row.noise * 100.);
                }
                [false, _] => out += "         new",
                _ => out += "        gone",
            }
        }
        out.push('\n');
    }
    let counts = |of: &Counts| {
        format!(
            "{} passes, {} pipelines, {} triangles in {} draw calls",
            of.passes.len(),
            of.pipelines,
            of.triangles,
            of.draws
        )
    };
    out += &counts(new);
    if let Some(old) = old.filter(|old| counts(old) != counts(new)) {
        out += &format!("\nbefore: {}", counts(old));
    }
    out
}

/// What is wrong with the times of this program. It plays more rounds before it says so.
fn against(file: &Path, me: &Path) -> Result<bool> {
    let program = std::path::absolute(beside(file))?;
    if !program.is_file() {
        let fix = format!("in a build of the code from before: `pace --write {}`", file.display());
        return Err(Fault::new(format!("there is no program {}", program.display())).fix(fix));
    }
    let mut suspects: Option<Vec<String>> = None;
    let mut all = vec![(Vec::new(), Counts::default()); 2];
    for again in 0..3 {
        for ((rounds, counts), (new, last)) in all.iter_mut().zip(measure(&[(&program, None), (me, None)])?) {
            rounds.extend(new);
            *counts = last;
        }
        let [(old, before), (new, now)] = &all[..] else { return Err(Fault::new("two programs were asked")) };
        let mut rows = rows(old, new);
        let slower = rows.iter().filter(|row| row.is_slower).map(|row| row.name.clone());
        let left: Vec<String> = slower.filter(|name| suspects.as_ref().is_none_or(|all| all.contains(name))).collect();
        if again < 2 && !left.is_empty() {
            eprintln!("more rounds, because this seems slower: {}", left.join(", "));
            suspects = Some(left);
            continue;
        }
        let mut worse: Vec<String> = Vec::new();
        rows.iter_mut().for_each(|row| row.is_slower &= left.contains(&row.name));
        for row in rows.iter().filter(|row| row.is_slower) {
            let (change, noise) = (row.change * 100., row.noise * 100.);
            worse.push(format!("{} is {change:.0} % slower (noise {noise:.0} %, {:+.3} ms)", row.name, row.more));
        }
        worse.extend(grown(before, now));
        match worse.is_empty() {
            true => println!("as fast as {}: nothing is more than 5 % slower\n", file.display()),
            false => println!("WORSE than {}:\n  {}\n", file.display(), worse.join("\n  ")),
        }
        if before.hash != now.hash {
            println!("The camp itself begins in another state than before, so two different camps are compared.\n");
        }
        println!("{}", table(&rows, Some(before), now));
        return Ok(worse.is_empty());
    }
    unreachable!("the last time returns")
}

/// Where the program is that a file with numbers is about.
fn beside(file: &Path) -> PathBuf {
    file.with_extension("program")
}

fn cost(name: &str, me: &Path) -> Result<()> {
    if !WITH.iter().any(|(own, _)| *own == name) {
        let names = WITH.iter().map(|(name, _)| *name);
        return Err(Fault::new(format!("nothing is called `{name}`")).fix(closest(name, names)));
    }
    let all = measure(&[(me, None), (me, Some(name))])?;
    let [(old, before), (new, now)] = &all[..] else { return Err(Fault::new("two programs were asked")) };
    let rows = rows(old, new);
    let more = |name: &str| rows.iter().find(|row| row.name == name).map_or(0., |row| row.more);
    println!(
        "{name} costs {:.2} ms on the graphics card and {:.2} ms on the processor for a picture, and {:.3} ms a tick",
        more(CARD),
        more(PROCESSOR),
        more(TICKS) / 1000.
    );
    grown(before, now).iter().for_each(|line| println!("  {line}"));
    println!("\n{}", table(&rows, Some(before), now));
    Ok(())
}

fn work(args: &[String]) -> Result<bool> {
    let me = std::env::current_exe()?;
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["--against", file] => return against(Path::new(file), &me),
        ["--with", name] => cost(name, &me)?,
        [] | ["--write", _] => {
            let all = measure(&[(&me, None)])?;
            let (times, counts) = &all[0];
            let text = table(&rows(times, times), None, counts);
            println!("{text}");
            if let [_, file] = args[..] {
                let file = Path::new(file);
                std::fs::create_dir_all(file.parent().unwrap_or(Path::new("")))?;
                std::fs::copy(&me, beside(file))?;
                std::fs::write(file, text + "\n")?;
                println!("\nkept in {}, and the program in {}", file.display(), beside(file).display());
            }
        }
        _ => {
            let names: Vec<_> = WITH.iter().map(|(name, _)| *name).collect();
            return Err(Fault::new(format!("this is not understood: {}", args.join(" "))).fix(format!(
                "nothing, `--write FILE`, `--against FILE`, `--with {}`, or `--window` to look at it",
                names.join("|")
            )));
        }
    }
    Ok(true)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // This program is also the game that it measures.
    if args.iter().any(|arg| arg == "--headless" || arg == "--window") {
        agentengine_game::run::<Camp>();
        return ExitCode::SUCCESS;
    }
    match work(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(fault) => {
            eprintln!("{fault}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentengine_game::Play;

    #[test]
    fn the_camp_plays_with_all_that_can_be_added() -> Result<()> {
        for name in [None].into_iter().chain(WITH.iter().map(|(name, _)| Some(*name))) {
            let mut play = name.map_or_else(|| Play::<Camp>::new(1), |name| Play::scene(1, name))?;
            play.step(60).check()?;
            assert!(play.log().is_empty(), "{name:?}: {:?}", play.log());
        }
        Ok(())
    }

    /// Rounds with times around 1 ms, and now and then another program that makes some of them much longer.
    fn noisy(seed: u32, factor: f64) -> Vec<Times> {
        let mut random = Random::new(seed.into());
        let mut round = |load: f64| {
            let mut one =
                || factor * load * (1. + random.range(0., 0.03) + if random.range(0., 1.) < 0.3 { 2. } else { 0. });
            vec![("solid".to_owned(), (0..40).map(|_| one()).collect())]
        };
        // Both programs meet the same load.
        [1., 1.3, 1., 1.1, 1.8, 1., 1.2, 1.].map(&mut round).to_vec()
    }

    #[test]
    fn noise_is_not_slower_and_a_tenth_more_is() {
        for seed in 0..20 {
            let old = noisy(seed, 1.);
            let same = compare("solid", &old, &noisy(seed + 100, 1.));
            assert!(!same.is_slower && same.change.abs() < 0.02, "{same:?}");
            let slower = compare("solid", &old, &noisy(seed + 100, 1.1));
            assert!(slower.is_slower && (slower.change - 0.1).abs() < 0.02, "{slower:?}");
            // Too little to be felt.
            assert!(!compare("solid", &noisy(seed, 0.05), &noisy(seed, 0.055)).is_slower);
        }
    }

    #[test]
    fn one_more_pass_or_pipeline_is_told() {
        let counts = |pipelines, passes: &[&str]| Counts {
            pipelines,
            passes: passes.iter().map(|name| (*name).to_owned()).collect(),
            ..Counts::default()
        };
        let old = counts(59, &["solid", "blur", "blur"]);
        assert_eq!(grown(&old, &old), Vec::<String>::new());
        let new = counts(60, &["solid", "blur", "blur", "blur"]);
        assert_eq!(grown(&old, &new), ["more pipelines: 59 -> 60", "one more pass: blur"]);
        assert_eq!(grown(&new, &old), Vec::<String>::new());
    }
}
