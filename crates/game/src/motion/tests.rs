//! Each fault that the check is for, made on purpose, and good movement about which it has to be quiet.
use super::{About, Motion};
use crate::prelude::*;
use std::sync::{Arc, Mutex};

/// A person in a yard, and what is wrong with it.
#[derive(Clone, Reflect)]
struct Yard {
    world: World,
    physics: Physics,
    how: String,
    /// Where the camera is, for those that move it in the step.
    eye: Vec3,
    /// Commands that wait.
    late: Vec<(u64, Command)>,
    shake: f32,
    random: Random,
    #[reflect(skip)]
    drawn: Arc<Mutex<Option<Vec3>>>,
}

#[derive(Clone, Copy, Reflect, PartialEq)]
enum Command {
    Walk { x: f32, y: f32 },
    Jump,
    Blast,
    Door,
}

const BEHIND: Vec3 = Vec3::new(0., 3.4, 6.5);

impl Game for Yard {
    const NAME: &str = "yard";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.bindings.axis("right", ["a/d"]).axis("ahead", ["s/w"]);
        settings.bindings.action("jump", ["space"]).action("blast", ["b"]).action("door", ["e"]);
    }
    fn new(start: &mut Start) -> Result<Self> {
        let how = start.scene.clone().unwrap_or_default();
        let mut world = start.load("yard")?;
        let hero = world.find("hero").unwrap();
        match how.as_str() {
            "without a pace" => world.get_mut::<Animator>(hero).unwrap().graph = "plain".into(),
            "wrong speed" => world.get_mut::<Animator>(hero).unwrap().graph = "own".into(),
            "in the ground" => {
                let place = Vec3::UP * 0.8;
                world.with(hero, Collider { offset: place, ..Collider::capsule(0.3, 1.8) });
            }
            _ => {}
        }
        let random = start.random.clone();
        Ok(Self {
            world,
            physics: Physics::new(),
            how,
            eye: BEHIND,
            late: Vec::new(),
            shake: 0.,
            random,
            drawn: Arc::default(),
        })
    }
    fn step(&mut self, step: &mut Step<Command>) {
        let hero = self.world.find("hero").unwrap();
        let how = self.how.as_str();
        let wait = if how.starts_with("late") { 6 } else { 0 };
        self.late.extend(step.commands.iter().map(|command| (step.tick.0 + wait, *command)));
        let (now, later) = self.late.iter().partition(|(tick, _)| *tick <= step.tick.0);
        self.late = later;
        let (mut walk, mut jump) = (Vec3::ZERO, 0.);
        let now: Vec<(u64, Command)> = now;
        for (_, command) in now {
            match command {
                Command::Walk { x, y } => walk = Vec3::new(x, 0., -y).limit_length(1.) * 4.5,
                Command::Jump => jump = if how == "floaty" { 5. } else { 9. },
                Command::Blast => self.shake = 1.,
                Command::Door if how == "another world" => {
                    let mut world = step.start(0, None).world();
                    assert!(step.load_scene(&mut world, "yard"));
                    (self.world, self.physics) = (world, Physics::new());
                    step.cut_all();
                    self.world.get_mut::<Transform>(hero).unwrap().position += Vec3::new(-12., 3., 3.);
                }
                Command::Door => {
                    let place = self.world.get_mut::<Transform>(hero).unwrap();
                    place.position += Vec3::new(-12., 0., 3.);
                    if how != "no cut" {
                        step.cut(hero);
                    }
                }
            }
        }
        let character = self.world.get_mut::<Character>(hero).unwrap();
        character.gravity_scale = if how == "floaty" { 0.4 } else { 2.5 };
        character.walk = walk;
        if character.on_ground {
            character.jump = jump;
        }
        if how == "snaps" && walk != Vec3::ZERO {
            let place = self.world.get_mut::<Transform>(hero).unwrap();
            *place = place.look_at(place.position + walk);
        }
        let lift = self.world.find("lift").unwrap();
        let height = 0.5 + 0.5 * agentengine_core::math::real::sin(step.tick.seconds() * 1.5);
        let place = self.world.get_mut::<Transform>(lift).unwrap();
        place.position = Vec3::new(-6., height as f32 - 0.1, (height * 3.) as f32);
        step.physics(&mut self.world, &mut self.physics);
        if how == "trembles" {
            // Two rules that pull at it.
            let side = if step.tick.0.is_multiple_of(2) { 0.015 } else { -0.015 };
            self.world.get_mut::<Transform>(hero).unwrap().position.x += side;
        }
        if how == "wrong speed" {
            self.world.get_mut::<Animator>(hero).unwrap().set("pace", 1.6);
        }
        if how == "slow step" && step.tick.0.is_multiple_of(40) {
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        if how == "blows" && step.tick.0 % 9 == 5 {
            step.freeze(&mut self.world, 4);
        }
        let goal = self.world.global(hero).origin + BEHIND;
        let share = 1. - agentengine_core::math::real::pow(0.5, step.seconds / 0.08);
        self.eye = match how {
            // In at once, out slowly, where the way is free only in every second tick.
            "at a wall" if step.tick.0.is_multiple_of(2) => self.eye + (goal - self.eye) * 0.1,
            "at a wall" => goal - BEHIND * 0.5,
            "eased" => self.eye + (goal - self.eye) * share,
            _ => goal,
        };
        self.shake = (self.shake - 0.03).max(0.);
        let eye = self.world.find("eye").unwrap();
        let place = self.world.get_mut::<Transform>(eye).unwrap();
        *place = Transform::at(self.eye).look_at(self.eye - BEHIND + Vec3::UP);
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        let walk = input.vector("right", "ahead");
        if walk != Vec2::ZERO {
            send.push(Command::Walk { x: walk.x, y: walk.y });
        }
        for (name, command) in [("jump", Command::Jump), ("blast", Command::Blast), ("door", Command::Door)] {
            if input.pressed(name) {
                send.push(command);
            }
        }
    }
    fn ui(&self, ui: &mut Ui, _: &mut Vec<Command>) {
        // It closes at once, and what it was opened for comes later.
        if self.how == "late behind a page" && self.late.is_empty() {
            ui.anchor(Anchor::Center).panel(|ui| {
                for name in ["Play", "Levels", "Settings", "Quit"] {
                    let _ = ui.button(name);
                }
            });
        }
    }
    fn draw(&self, frame: &mut Frame) {
        let hero = self.world.find("hero").unwrap();
        let at = frame.place(hero).origin;
        let up = Vec3::UP;
        match self.how.as_str() {
            // It has the place of the last tick, while the figure is between two.
            "in step" => frame.look(self.eye, self.eye - BEHIND + up, 50.),
            "by picture" => {
                let goal = at + BEHIND;
                let mut drawn = self.drawn.lock().unwrap();
                let eye = drawn.unwrap_or(goal).lerp(goal, 0.1);
                *drawn = Some(eye);
                frame.look(eye, eye - BEHIND + up, 50.);
            }
            // The camera of the scene.
            "at a wall" | "eased" => {}
            _ => {
                let mut random = self.random.clone();
                let mut wave =
                    |rate: f64| (frame.time * rate + random.range(0., 0.1)).sin() as f32 * self.shake.powi(2);
                let shaken = Vec3::new(wave(90.), wave(71.), 0.) * 0.15;
                frame.look(at + BEHIND + shaken, at + up + shaken, 50.);
            }
        }
    }
}

const SCENE: &str = r##"
[entities.sky]
sky.mood = "day"
[entities.ground]
at = [0, -0.5, 0]
mesh.box.size = [80, 1, 80]
solid = {}
[entities.eye]
at = [0, 3.4, 6.5]
camera = {}
[entities.hero]
at = [0, 0, 0]
character = {}
animator = { model = "mannequin", graph = "person" }
turns = {}
[entities.stair]
at = [[6, 0.1, 0], [6.5, 0.3, 0], [7, 0.5, 0], [7.5, 0.7, 0], [8, 0.9, 0], [8.5, 1.1, 0]]
mesh.box.size = [0.5, 0.2, 3]
solid = {}
[entities.top]
at = [12, 0.7, 0]
mesh.box.size = [6.5, 1.4, 3]
solid = {}
[entities.lift]
at = [-6, 0, 0]
mesh.box.size = [3, 0.2, 3]
solid = {}
body.kind = "kinematic"
"##;

/// A flat world, a board and what a game draws by hand.
#[derive(Clone, Reflect)]
struct Plane {
    world: World,
    physics: Physics2,
    how: String,
    ball: Vec2,
    before: Vec2,
    /// From where to where a stone goes, and for how many ticks already.
    way: Option<(Vec2, Vec2, u32)>,
}

impl Game for Plane {
    const NAME: &str = "plane";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        Yard::settings(settings);
    }
    fn new(start: &mut Start) -> Result<Self> {
        let how = start.scene.clone().unwrap_or_default();
        let world = start.load(&how)?;
        Ok(Self { world, physics: Physics2::new(), how, ball: Vec2::ZERO, before: Vec2::ZERO, way: None })
    }
    fn step(&mut self, step: &mut Step<Command>) {
        self.before = self.ball;
        let hero = self.world.find("hero").unwrap();
        if let Some(character) = self.world.get_mut::<Character2>(hero) {
            (character.walk, character.gravity_scale) = (Vec2::ZERO, if self.how == "flat floaty" { 0.3 } else { 1. });
            for command in step.commands {
                match command {
                    Command::Walk { x, .. } => character.walk = Vec2::new(x * 6., 0.),
                    Command::Jump if character.on_ground => {
                        character.jump = if self.how == "flat floaty" { 5. } else { 9.5 };
                    }
                    _ => {}
                }
            }
            if step.commands.contains(&Command::Blast) {
                let eye = self.world.find("eye").unwrap();
                self.world.get_mut::<Camera2>(eye).unwrap().shake(0.8);
            }
            step.physics2(&mut self.world, &mut self.physics);
            return;
        }
        for command in step.commands {
            if let (Command::Walk { x, .. }, None) = (command, self.way) {
                let from = self.world.get::<Transform2>(hero).unwrap().position;
                self.way = Some((from, from + Vec2::new(*x, 0.), 0));
            }
        }
        if let Some((from, to, ticks)) = &mut self.way {
            *ticks += 1;
            let part = if self.how == "stone hops" { 1. } else { f64::from(*ticks) / 16. };
            let place = &mut self.world.get_mut::<Transform2>(hero).unwrap().position;
            *place = from.lerp(*to, part * part * (3. - 2. * part));
            if part >= 1. {
                self.way = None;
            }
        }
        self.ball += Vec2::new(4., 0.);
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        let walk = input.axis("right");
        if walk != 0. {
            send.push(Command::Walk { x: walk, y: 0. });
        }
        for (name, command) in [("jump", Command::Jump), ("blast", Command::Blast)] {
            if input.pressed(name) {
                send.push(command);
            }
        }
    }
    fn draw(&self, frame: &mut Frame) {
        let at = Vec2::new(100., 300.);
        match self.how.as_str() {
            "ball in ticks" => frame.canvas.draw_circle(at + self.ball, 20., Color::WHITE, true, -1., true),
            "ball" => {
                let ball = self.before.lerp(self.ball, frame.weight);
                frame.canvas.draw_circle(at + ball, 20., Color::WHITE, true, -1., true);
            }
            _ => {}
        }
    }
}

const LEVEL: &str = r##"
[entities.eye]
at = [0, 3]
camera2 = { height = 12, follow = "hero", smoothing = 0.12, pixel_perfect = "snap", pixels_per_unit = 16 }
[entities.ground]
at = [0, -0.5]
shape2.form.rect.size = [200, 1]
collider2.shape.box.size = [200, 1]
[entities.post]
at = { line = 20, from = [-20, 1], to = [60, 1] }
shape2.form.rect.size = [0.3, 2]
[entities.hero]
at = [0, 0.5]
character2 = {}
shape2.form.capsule = { radius = 0.36, height = 0.96 }
"##;
const BOARD: &str = r##"
[entities.eye]
at = [3, 0]
camera2.height = 8
[entities.hero]
at = [0, 0]
shape2.form.circle.radius = 0.4
"##;

/// Nothing of it can be seen.
const PAGE: &str = "[entities.hero]\nat = [0, 0]\n";

/// The graph of the engine without its pace, and one that listens to a number of the game.
fn graphs() -> [(&'static str, String); 2] {
    let person = include_str!("../person.toml");
    let own = person.replace("pace = \"speed\"", "pace = \"pace\"").replace("speed = 0.0", "speed = 0.0\npace = 0.0");
    [("plain", person.replace("pace = \"speed\"", "")), ("own", own)]
}

/// In a scene whose name says what is wrong.
fn begin<G: Game>(how: &str, scene: &str) -> (tempfile::TempDir, Play<G>) {
    let folder = tempfile::tempdir().unwrap();
    let write = |file: &str, text: &str| {
        let path = folder.path().join("assets").join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("scenes/yard.toml", scene);
    write(&format!("scenes/{how}.toml"), scene);
    for (name, text) in graphs() {
        write(&format!("animations/{name}.toml"), &text);
    }
    let mut play = Play::<G>::at(folder.path().into(), 1, Some(how)).unwrap();
    play.step(20);
    (folder, play)
}
fn motion<G: Game>(how: &str, scene: &str, script: &str) -> Motion {
    let (_folder, mut play) = begin::<G>(how, scene);
    let motion = play.motion(|play| act(play, script)).unwrap();
    // To look at them: MOTION_PLOTS=FOLDER cargo test -p agentengine-game motion
    if let Some(folder) = std::env::var_os("MOTION_PLOTS") {
        play.plot(&motion, std::path::Path::new(&folder).join(format!("{how}.png"))).unwrap();
        println!("--- {how}\n{motion}");
    }
    motion
}

/// One thing after another, in words: `right 1`, `step 20`, `press jump`.
fn act<G: Game>(play: &mut Play<G>, script: &str) {
    for words in script.split("; ") {
        match words.split_once(' ').unwrap() {
            ("step", ticks) => play.step(ticks.parse().unwrap()),
            ("press", action) => play.press(action),
            ("set", change) => {
                let (path, value) = change.split_once(' ').unwrap();
                play.set(path, value.parse::<f64>().unwrap()).unwrap();
                continue;
            }
            (axis, value) => play.axis(axis, value.parse().unwrap()),
        };
    }
}
fn yard(how: &str, script: &str) -> Motion {
    motion::<Yard>(how, SCENE, script)
}
fn plane(how: &str, scene: &str, script: &str) -> Motion {
    motion::<Plane>(how, scene, script)
}

/// It says this fault about this entity with this cause, and nothing else that is bad.
fn finds(motion: &Motion, how: &str, (about, entity, fault, cause): (About, &str, &str, &str)) {
    let bad: Vec<_> = motion.findings.iter().filter(|one| one.bad && one.about != About::Pictures).collect();
    let [one] = bad[..] else { panic!("{how}: not one fault\n{motion}") };
    let told = one.about == about && one.entity.starts_with(entity) && one.fault == fault && one.cause.contains(cause);
    assert!(told, "{how}: {one:?}\n{motion}");
    assert!(motion.check().unwrap_err().to_string().contains(&one.what), "{how}");
}
/// Without a word. How long pictures take is up to the computer.
fn is_quiet(motion: &Motion, how: &str) {
    assert!(motion.findings.iter().all(|one| one.about == About::Pictures), "{how}\n{motion}");
    motion.check().unwrap();
}

#[test]
fn each_fault_is_found_with_its_cause() {
    let walks = "right 1; step 70";
    let (camera, hero) = ("camera", "hero");
    for (how, script, fault) in [
        ("in step", walks, (About::Camera, camera, "trembles", "only with the ticks")),
        ("by picture", walks, (About::Camera, camera, "depends on pictures", "twice as fast on a screen of 120")),
        ("at a wall", "step 60", (About::Camera, camera, "trembles", "In at once and out slowly")),
        ("trembles", walks, (About::Figures, hero, "trembles", "back and forth from tick to tick")),
        ("snaps", "right 1; step 30; right -1; step 30", (About::Figures, hero, "snaps", "at once")),
        ("without a pace", walks, (About::Feet, hero, "slides", "pace")),
        ("wrong speed", walks, (About::Feet, hero, "slides", "`pace`")),
        ("in the ground", walks, (About::Feet, hero, "floats", "collider")),
        (
            "late answer",
            "press jump; step 60",
            (About::Answer, "jump", "late", "nothing that can be seen has changed before tick 27"),
        ),
        ("floaty", "press jump; step 200", (About::Jump, hero, "floats", "less than on the earth")),
    ] {
        finds(&yard(how, script), how, fault);
    }
}

#[test]
fn good_movement_is_left_alone() {
    let around = "right 1; step 20; right 0; ahead 1; step 20; ahead 0; right -1; step 20; right 0; ahead -1; step 20";
    for (how, script) in [
        ("stands", "step 60"),
        ("walks", "right 1; step 70"),
        ("blows", "right 1; step 100"),
        ("slowly", "right 0.3; step 120"),
        ("turns", &format!("{around}; ahead 0; {around}")),
        ("jumps", "right 1; step 20; press jump; step 60"),
        ("cut", "step 10; press door; step 30"),
        ("shake", "right 1; step 20; press blast; step 60"),
        ("stairs", "right 1; step 150"),
        ("lift", "right -1; step 75; right 0; step 150"),
        ("eased", "right 1; step 150"),
    ] {
        is_quiet(&yard(how, script), how);
    }
}

#[test]
fn a_flat_world_a_board_and_a_canvas_are_judged_too() {
    let walks = "right 1; step 120";
    for (how, scene, script) in [
        ("flat walks", LEVEL, walks),
        ("flat shake", LEVEL, "press blast; step 100"),
        ("stone eases", BOARD, walks),
        ("ball", PAGE, "step 100"),
    ] {
        is_quiet(&plane(how, scene, script), how);
    }
    let floaty = plane("flat floaty", LEVEL, "press jump; step 260");
    finds(&floaty, "flat floaty", (About::Jump, "hero", "floats", "less than on the earth"));
    let ball = plane("ball in ticks", PAGE, "step 100");
    finds(&ball, "ball in ticks", (About::Figures, "circle 1 of draw", "trembles", "takes its place from the state"));
    // A stone that goes at once can be meant like that, and who is still in the air has no jump yet.
    let hops = plane("stone hops", BOARD, "right 1; step 1; right 0; step 20; right 1; step 1; right 0; step 20");
    assert!(hops.is_good() && hops.find(About::Figures).unwrap().fault == "leaps", "{hops}");
    let open = plane("flat unfinished", LEVEL, "press jump; step 80");
    assert!(open.is_good() && open.find(About::Jump).unwrap().fault == "unfinished", "{open}");
}

#[test]
fn a_leap_is_a_fault_until_the_game_calls_it_a_cut() {
    let script = "step 10; press door; step 30";
    let motion = yard("no cut", script);
    for about in [About::Camera, About::Figures] {
        let found = motion.find(about).unwrap();
        assert!(found.bad && found.fault == "leaps" && found.fix.contains("step.cut"), "{motion}");
    }
    assert_eq!(yard("cut", script).camera.unwrap().cuts, 1);
    // Whoever has the same number in the next level did not fly there, and not jump.
    let other = yard("another world", "step 10; press door; step 60");
    assert!(other.jumps.is_empty() && other.findings.iter().all(|one| !one.bad), "{other}");
}

#[test]
fn a_jump_and_an_answer_have_numbers() {
    let motion = yard("jumps", "step 5; press jump; step 60");
    let jump = &motion.jumps[0];
    // 9 metres a second against 24.5 of them.
    assert!((jump.height - 1.6).abs() < 0.1 && (jump.up + jump.down - 0.72).abs() < 0.05, "{jump:?}");
    assert_eq!(jump.key, Some(("jump".into(), 1)));
    // Only the first three of a key are looked at closely, but each one is known.
    let many = yard("jumps", &format!("{}right 1; step 20; press jump; step 60", "press jump; step 60; ".repeat(3)));
    assert!(many.jumps.len() == 4 && many.jumps.iter().all(|jump| jump.key == Some(("jump".into(), 1))), "{many}");
    assert_eq!(motion.answers[0].first, Some((1, "`hero`".into())));
    let value = motion.to_value();
    assert_eq!(value["good"], true);
    assert!(value["jumps"][0]["curve"].as_array().unwrap().len() > 30, "{value}");
    let late = yard("late answer", "press jump; step 60");
    assert_eq!(late.answers[0].first.as_ref().unwrap().0, 7);
    let blames = |motion: &Motion| motion.findings.iter().any(|one| one.bad && one.about == About::Answer);
    assert!(blames(&late));
    let page = yard("late behind a page", "step 30; press jump; step 60");
    assert!(!blames(&page) && page.answers[0].first.as_ref().unwrap().0 < 3, "{page}");
    // After `set` things can still fall, so the same is no fault of the game.
    let moved = "set world/hero/transform/position/x 1; ";
    let soon = yard("late answer", &format!("{moved}press jump; step 60"));
    assert!(soon.answers[0].edited && !blames(&soon), "{soon}");
    assert!(blames(&yard("late answer", &format!("{moved}step 40; press jump; step 60"))));
    // In the air a key can have to wait for the ground.
    let high = "set world/hero/transform/position/y 14; step 40; ";
    let air = yard("late answer", &format!("{high}right 1; step 15"));
    assert!(air.answers[0].busy && !air.answers[0].edited && air.answers[0].first.is_some() && !blames(&air), "{air}");
}

#[test]
fn the_curves_become_a_picture() {
    let (folder, mut play) = begin::<Yard>("in step", SCENE);
    let motion = play.motion(|play| act(play, "right 1; step 60")).unwrap();
    let file = folder.path().join("curves.png");
    play.plot(&motion, &file).unwrap();
    let picture = crate::picture::Pixels::read_png(&file).unwrap();
    // The camera has a curve of its own, and what is bad is marked behind it.
    let has = |color: [u8; 3]| picture.rgba.chunks(4).filter(|pixel| pixel[..3] == color).count() > 100;
    assert!(picture.width == 1280 && has([0x25, 0x7d, 0xe0]) && has([252, 239, 239]), "{}", picture.height);
}

#[test]
fn a_slow_tick_makes_a_picture_late() {
    let motion = yard("slow step", "step 200");
    let late = motion.late.as_ref().unwrap();
    assert!(late.late60 >= 5 && late.worst.iter().sum::<f64>() > 20., "{motion}");
    // It is up to the computer, so no test fails about it.
    motion.check().unwrap();
}

/// They have feet that nobody sees, and jump with whoever looks.
#[test]
fn hands_before_the_eyes_are_no_figure() {
    let mut world = agentengine_world::World::default();
    let [hero, eye, hands] = ["hero", "eye", "hands"].map(|name| world.spawn(name));
    world.insert(eye, crate::look::Camera::default());
    for one in [hero, hands] {
        world.insert(one, agentengine_animation::Animator::default());
    }
    world.attach(hands, Some(eye)).unwrap();
    assert_eq!(super::record::figures(&world), [(hero, hero)]);
}
