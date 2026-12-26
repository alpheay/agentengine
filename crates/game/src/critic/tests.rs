//! Each fault that the critic is for, made on purpose in a small game, and the same game without it, about which it has
//! to be quiet.
use super::{Critique, Part, Topic};
use crate::prelude::*;

/// A yard with a person, somebody to strike, things to take and menus. `how` says what is wrong with it.
#[derive(Clone, Reflect)]
struct Court {
    world: World,
    physics: Physics,
    how: String,
    page: Page,
    volume: f32,
    taken: u32,
}

#[derive(Clone, Copy, Reflect, PartialEq)]
enum Page {
    Title,
    Play,
    Pause,
    Settings,
}

#[derive(Clone, Copy, Reflect, PartialEq)]
enum Command {
    Walk { x: f32, y: f32 },
    Jump,
    Strike,
    Go(Page),
    Volume(f32),
    Quit,
}

#[derive(Clone, Reflect, Component)]
struct Life {
    health: f32,
}
#[derive(Clone, Reflect, Component)]
struct Coin {}
/// What is wrong with the game. It is in the scene, for so it is known from the start and after each new start.
#[derive(Clone, Reflect, Component)]
struct Wrong {
    how: String,
}

impl Court {
    fn is(&self, how: &str) -> bool {
        self.how == how
    }
}

impl Game for Court {
    const NAME: &str = "court";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "The Court".into();
        settings.bindings.axis("right", ["a/d"]).axis("ahead", ["s/w"]);
        settings.bindings.action("jump", ["space"]).action("strike", ["f"]).action("whistle", ["g"]);
    }
    fn types(types: &mut Types) {
        types.add::<Life>().add::<Coin>().add::<Wrong>();
    }
    fn new(start: &mut Start) -> Result<Self> {
        let world = start.load("court")?;
        let how = world.first::<Wrong>().map(|(_, wrong)| wrong.how.clone()).unwrap_or_default();
        let page = if how == "no title" { Page::Play } else { Page::Title };
        let volume = start.kept("volume").unwrap_or(0.8);
        Ok(Self { world, physics: Physics::new(), how, page, volume, taken: 0 })
    }
    fn step(&mut self, step: &mut Step<Command>) {
        let (mut walk, mut jump, mut strike) = (Vec3::ZERO, false, false);
        for command in step.commands {
            match *command {
                Command::Walk { x, y } => walk = Vec3::new(x, 0., -y).limit_length(1.) * 4.5,
                Command::Jump => jump = true,
                Command::Strike => strike = true,
                Command::Go(page) => self.page = page,
                Command::Volume(volume) => {
                    self.volume = volume;
                    if !self.is("forgets") {
                        step.keep("volume", volume);
                    }
                }
                Command::Quit => step.quit(),
            }
        }
        if self.page != Page::Play && !(self.is("no rest") && self.page == Page::Pause) {
            return;
        }
        if self.is("no rest") {
            walk = Vec3::new(1.5, 0., 0.);
        }
        // Another level has other walls, and the same numbers for them. Once the game says so, and once it does not.
        if self.is("another level") && [100, 180].contains(&step.tick.0) {
            for wall in (0..12).filter_map(|i| self.world.find(&format!("wall-{i}"))).collect::<Vec<_>>() {
                self.world.get_mut::<Transform>(wall).unwrap().position.x += 3.;
                if step.tick.0 == 100 {
                    step.cut(wall);
                }
            }
        }
        // The map gives way to a level, with other names for the same numbers and some of them less.
        if self.is("another world") && step.tick.0 == 100 {
            let mut next = step.start(1, None).load("court").unwrap();
            for i in 0..12 {
                let wall = next.find(&format!("wall-{i}")).unwrap();
                next.rename(wall, &format!("rock-{i}"));
            }
            (0..4).filter_map(|i| next.find(&format!("cell-{i}"))).collect::<Vec<_>>().into_iter().for_each(|cell| {
                next.despawn(cell);
            });
            (self.world, self.physics) = (next, Physics::new());
        }
        let hero = self.world.find("hero").unwrap();
        let at = self.world.global(hero).origin;
        let character = self.world.get_mut::<Character>(hero).unwrap();
        (character.walk, character.gravity_scale) = (walk, 2.5);
        if jump && character.on_ground {
            character.jump = 8.;
            if !self.is("silent jump") {
                step.sound("jump", at);
            }
        }
        if strike {
            self.strike(step, at);
        }
        let coins: Vec<(Entity, Vec3)> =
            self.world.all::<Coin>().map(|(coin, _)| (coin, self.world.global(coin).origin)).collect();
        for (coin, place) in coins.into_iter().filter(|(_, place)| (*place - at).length() < 1.3) {
            self.world.despawn(coin);
            self.taken += 1;
            if !self.is("silent coin") {
                step.sound("coin", place);
            }
        }
        step.physics(&mut self.world, &mut self.physics);
        if self.is("slow ticks") && step.tick.0.is_multiple_of(12) {
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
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
        let strike = if self.is("dead key") { "whistle" } else { "strike" };
        for (name, command) in [("jump", Command::Jump), (strike, Command::Strike), ("whistle", Command::Strike)] {
            if input.pressed(name) {
                send.push(command);
            }
        }
        if input.pressed("escape") && self.page == Page::Play && !self.is("no pause") {
            send.push(Command::Go(Page::Pause));
        }
    }
    fn draw(&self, frame: &mut Frame) {
        if self.is("still") {
            frame.rect(Rect2 { position: Vec2::ZERO, size: frame.size }, Color::hex(0x203040ff));
        }
        // Only the sky is seen above it.
        if self.is("still film") {
            let position = Vec2::new(0., frame.size.y * 0.1);
            frame.rect(Rect2 { position, size: frame.size }, Color::hex(0x203040ff));
        }
        if self.page != Page::Play {
            return;
        }
        let (size, white) = (frame.size, Color::WHITE);
        let at = Vec2::new(24., size.y - 60.);
        match self.how.as_str() {
            "camera inside" => frame.look(Vec3::new(4., 0.9, -2.), Vec3::new(0., 1., 0.), 60.),
            "hidden" => frame.look(Vec3::new(0., 1.6, 13.), Vec3::new(0., 1., 0.), 40.),
            "lost" => frame.look(Vec3::new(0., 2., -4.), Vec3::new(0., 1., -12.), 50.),
            "tiny" => {
                frame.rect(Rect2 { position: at - Vec2::new(10., 10.), size: Vec2::new(420., 30.) }, Color::BLACK);
                frame.text("Take all the coins", at, 8., white);
            }
            "faint" => {
                frame.rect(
                    Rect2 { position: at - Vec2::new(10., 10.), size: Vec2::new(420., 50.) },
                    Color::hex(0x606060ff),
                );
                frame.text("Take all the coins", at, 28., Color::hex(0x6c6c6cff));
            }
            "sticks out" => {
                frame.rect(Rect2 { position: at - Vec2::new(10., 10.), size: Vec2::new(180., 50.) }, Color::BLACK);
                frame.text("Take all the coins", at, 28., white);
            }
            // Small print that is shown larger to whoever looks at it, as on a card.
            "looked at" => {
                let large = if (90..200).contains(&frame.tick.0) { 28. } else { 8. };
                frame.rect(Rect2 { position: at - Vec2::new(10., 10.), size: Vec2::new(420., 50.) }, Color::BLACK);
                frame.text("Take all the coins", at, large, white);
            }
            // A page that closes in two halves, over texts that nobody has to read now.
            "closed" => {
                frame.text("Take all the coins", at, 28., white);
                frame.text("Mind the guard", at + Vec2::new(20., 6.), 28., white);
                for left in [0., size.x * 0.5] {
                    let corners = [[0., 0.], [0.5, 0.], [0.5, 1.], [0., 1.]];
                    let corners = corners.map(|[x, y]: [f32; 2]| Vec2::new(left + size.x * x, size.y * y));
                    frame.canvas.draw_primitive(&corners, &[Color::hex(0x203040ff); 4], &[], None);
                }
            }
            "written over" => {
                frame.rect(Rect2 { position: at - Vec2::new(10., 10.), size: Vec2::new(420., 50.) }, Color::BLACK);
                frame.text("Take all the coins", at, 28., white);
                frame.text("Mind the guard", at + Vec2::new(20., 6.), 28., white);
            }
            // The height is no measure for how far to the right something can be.
            "narrow window" => frame.text("Take all the coins", Vec2::new(size.y * 1.2, 40.), 28., Color::BLACK),
            _ => {}
        }
    }
    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        match self.page {
            Page::Title => ui.anchor(Anchor::Center).width(480).id("title").panel(|ui| {
                ui.title("The Court");
                if ui.primary().autofocus().button("Play").clicked() {
                    send.push(Command::Go(Page::Play));
                }
                if ui.button("Settings").clicked() {
                    send.push(Command::Go(Page::Settings));
                }
                if ui.button("Quit").clicked() {
                    send.push(Command::Quit);
                }
            }),
            Page::Pause => ui.anchor(Anchor::Center).width(380).id("pause").panel(|ui| {
                ui.heading("Paused");
                if ui.primary().autofocus().button("Resume").clicked() || ui.back() {
                    send.push(Command::Go(Page::Play));
                }
                if self.is("cut off") {
                    ui.width(60).column(|ui| ui.label("All that was taken is lost at the title"));
                }
                if ui.button("To the title").clicked() {
                    send.push(Command::Go(Page::Title));
                }
            }),
            Page::Settings => ui.anchor(Anchor::Center).width(420).id("settings").panel(|ui| {
                ui.heading("Settings");
                let mut volume = self.volume;
                if ui.slider("Volume", &mut volume, 0.0..=1.0).changed() {
                    send.push(Command::Volume(volume));
                }
                if ui.button("Done").clicked() || ui.back() {
                    send.push(Command::Go(Page::Title));
                }
            }),
            Page::Play => ui.anchor(Anchor::TopLeft).id("coins").panel(|ui| {
                ui.heading(format!("{} coins", self.taken));
            }),
        };
    }
}

impl Court {
    fn strike(&mut self, step: &mut Step<Command>, at: Vec3) {
        if self.is("missing states") {
            return;
        }
        if !self.is("silent strike") {
            step.sound("whoosh", at);
        }
        let Some(guard) = self.world.find("guard") else { return };
        let place = self.world.global(guard).origin;
        let life = self.world.get_mut::<Life>(guard).unwrap();
        life.health -= 10.;
        let left = life.health;
        if !self.is("silent strike") {
            step.sound("hit", place);
        }
        if left > 0. {
            if !self.is("no reaction") {
                self.world.insert(guard, Flash::new(Color::WHITE, 8));
            }
        } else {
            self.world.despawn(guard);
            if !self.is("vanishes") {
                step.effect_for(&mut self.world, "smoke", place, 0.5);
            }
        }
    }
}

/// Everything has a surface of its own, stands where it belongs, and can be heard.
const SCENE: &str = r##"
[entities.sky]
sky.mood = "day"
sound = { file = "wind", volume = 0.2 }
[entities.ground]
at = [0, -0.5, 0]
mesh.box.size = [40, 1, 40]
material = { color = "#8fae7c", vary = "tone" }
solid = {}
[entities.eye]
camera = { fov = 60 }
rig = { kind = "behind", target = "hero", distance = 5 }
[entities.hero]
at = [0, 0, 4]
character = {}
turns = {}
sounds = {}
animator = { model = "mannequin", graph = "person" }
material.color = "#39506b"
parts.hat = { attached = { bone = "head", position = [0, 0.12, 0] }, mesh.cylinder = { radius = 0.16, height = 0.2 }, material = { color = "#a03030", vary = "tone" } }
[entities.guard]
at = [1.6, 0, 0]
character = {}
sounds = {}
life.health = 20
animator = { model = "mannequin", graph = "person" }
material.color = "#8a3b2e"
parts.hat = { attached = { bone = "head", position = [0, 0.12, 0] }, mesh.cone = { radius = 0.2, height = 0.3 }, material = { color = "#d0b040", vary = "tone" } }
[entities.block]
at = [-3, 0.5, 0]
mesh.box.size = [1, 1, 1]
material = { color = "#b07a4a", vary = "tone" }
solid = {}
[entities.coin]
at = [0, 0.9, 1]
coin = {}
mesh.cylinder = { radius = 0.25, height = 0.06 }
material = { color = "#ffcc33", emission = "#ffaa00", energy = 1.2 }
"##;

/// The scene with something wrong in it, or else the fault is in the code above.
fn scene(how: &str) -> String {
    let person = "animator = { model = \"mannequin\", graph = \"person\" }\nmaterial.color = \"#39506b\"\n";
    let hat = SCENE.lines().find(|line| line.starts_with("parts.hat")).unwrap();
    let with = |from: &str, to: &str| {
        assert!(SCENE.contains(from), "{how}: {from}");
        SCENE.replacen(from, to, 1)
    };
    let and = |more: &str| format!("{SCENE}\n[entities.wrong]\n{more}\n");
    let crate_like = "mesh.box.size = [1, 1, 1]\nmaterial = { color = \"#9a6a3a\", vary = \"tone\" }\n";
    match how {
        "box hero" => with(&format!("{person}{hat}"), "mesh.capsule = { radius = 0.3, height = 1.8 }\n"),
        "mannequin" => with(&format!("{person}{hat}"), "animator = { model = \"mannequin\", graph = \"person\" }\n"),
        "bare ground" => with("material = { color = \"#8fae7c\", vary = \"tone\" }\n", ""),
        "grid" => {
            with("vary = \"tone\" }\nsolid = {}\n[entities.eye]", "texture = \"grid\" }\nsolid = {}\n[entities.eye]")
        }
        "burnt out" => with("sky.mood = \"day\"\n", "sky = { mood = \"day\", exposure = 6 }\n"),
        "still film" => with("sky.mood = \"day\"\n", "sky = { mood = \"day\", tone = \"agx\", grain = 0.5 }\n"),
        "silent jump" => with("sounds = {}", "sounds = { jump = \"\", land = \"\" }"),
        "silent steps" => with("sounds = {}", "sounds = { footstep = \"\" }"),
        "no music" => with("sound = { file = \"wind\", volume = 0.2 }\n", ""),
        "stiff" => with("graph = \"person\"", "graph = \"statue\""),
        "never plays" => with("graph = \"person\"", "graph = \"lost\""),
        "misnamed" => with("sounds = {}", "sounds = { jump = \"boink\" }"),
        "dark" => {
            with("sky.mood = \"day\"\n", "sky = { mood = \"night\", strength = 0, ambient = 0, sun_energy = 0 }\n")
        }
        "another level" | "another world" => (0..16).fold(SCENE.to_owned(), |scene, i| {
            let (x, z) = (-6. + f64::from(i % 6), -4. - f64::from(i / 6));
            let look = "mesh.box.size = [0.9, 1.5, 0.9]\nmaterial.color = \"#9a6a3a\"\n";
            match (i, how) {
                (0..12, _) => format!("{scene}\n[entities.wall-{i}]\nat = [{x}, 0.75, {z}]\n{look}solid = {{}}\n"),
                (_, "another level") => scene,
                _ => format!(
                    "{scene}\n[entities.cell-{}]\nat = [{x}, 0, {z}]\ncharacter = {{}}\nlife.health = 9\n{look}",
                    i - 12
                ),
            }
        }),
        "no camera" => with(
            "[entities.eye]\ncamera = { fov = 60 }\nrig = { kind = \"behind\", target = \"hero\", distance = 5 }\n",
            "",
        ),
        // Nothing there stands still for ever: the code could move all of it.
        "falls off a platform" => {
            let all = with("at = [0, 0, 4]", "at = [0, 0, -17]")
                .replace("solid = {}", "solid = {}\nbody.kind = \"kinematic\"");
            all.replace("coin = {}", "coin = {}\nbody.kind = \"kinematic\"")
        }
        // The ground ends before it. A crate has fallen further already.
        "falls out" | "falls after a crate" => {
            let out = with("at = [0, 0, 4]", "at = [0, 0, -17]");
            let falls = format!("[entities.wrong]\nat = [3, -9, -19]\n{crate_like}solid = {{}}\nbody.mass = 4\n");
            if how == "falls out" { out } else { format!("{out}\n{falls}") }
        }
        "floats" => and(&format!("at = [-1.5, 0.85, 0]\n{crate_like}solid = {{}}")),
        "sinks" => and(&format!("at = [-1.5, -0.35, 1]\n{crate_like}solid = {{}}")),
        "no collider" => and(&format!("at = [-1.6, 0.5, 1]\n{crate_like}")),
        "flickers" => and(
            "at = [-1.5, -0.05, 1]\nmesh.box.size = [2.3, 0.1, 1.7]\nmaterial = { color = \"#3040ff\", vary = \"tone\" }",
        ),
        "camera inside" => and(
            "at = [4, 0.9, -2]\nmesh.box.size = [1.5, 1.8, 1.5]\nmaterial = { color = \"#9a6a3a\", vary = \"tone\" }\nsolid = {}",
        ),
        "hidden" => and(
            "at = [0, 1.5, 11]\nmesh.box.size = [6, 3, 0.5]\nmaterial = { color = \"#9a6a3a\", vary = \"tone\" }\nsolid = {}",
        ),
        _ => SCENE.to_owned(),
    }
}

const GRAPHS: [(&str, &str); 2] = [
    ("statue", "[states.stand]\nclip = \"idle\"\n"),
    (
        "lost",
        "start = \"stand\"\n[parameters]\nspeed = 0.0\n[states.stand]\nclip = \"idle\"\n[states.go]\nclip = \"walk\"\npace = \"speed\"\n[states.bow]\nclip = \"jump\"\n\
         [[transitions]]\nto = \"go\"\nfrom = [\"stand\"]\nwhen = \"speed > 0.2\"\n\
         [[transitions]]\nto = \"stand\"\nfrom = [\"go\"]\nwhen = \"speed < 0.2\"\n",
    ),
];

fn judge(how: &str, parts: &[Part]) -> Critique {
    let folder = tempfile::tempdir().unwrap();
    let write = |file: &str, text: &str| {
        let path = folder.path().join("assets").join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    if how == "missing states" {
        write("../src/main.rs", "fn main() { [\"jump\", \"strike\", \"whistle\"] }");
    }
    if how == "never plays" {
        // Whether something is used says the code.
        write("../src/main.rs", include_str!("tests.rs"));
    }
    write("scenes/court.toml", &format!("{}\n[entities.fault]\nwrong.how = \"{how}\"\n", scene(how)));
    GRAPHS.iter().for_each(|(name, text)| write(&format!("animations/{name}.toml"), text));
    let mut play = Play::<Court>::at(folder.path().into(), 1, None).unwrap();
    if how == "no camera" {
        let mut bindings = play.host.session.controls.bindings().clone();
        bindings.axis("tilt", ["pad right y"]);
        play.host.session.controls = crate::controls::Controls::new(bindings).unwrap();
    }
    let critique = play.critic_of(parts, |play| {
        play.step(12);
        if !["no title", "still", "still film"].contains(&how) {
            play.click("title/play").unwrap();
        }
        play.step(20).axis("ahead", 1.).step(75).axis("ahead", 0.).step(20);
        play.press("jump").step(60).press("strike").step(30).press("strike").step(60);
        play.axis("ahead", -1.).step(60).axis("ahead", 0.).step(20);
    });
    let critique = critique.unwrap();
    // To look at them: CRITIC_SHEETS=FOLDER cargo test -p agentengine-game critic
    if let Some(folder) = std::env::var_os("CRITIC_SHEETS") {
        println!("--- {how}\n{critique}");
        play.critic_sheet(&critique, std::path::Path::new(&folder).join(format!("{how}.png"))).unwrap();
    }
    critique
}

/// What is wrong with the critique of a game with a fault: it has to say this, and nothing else that is bad.
fn differs(how: &str, about: Topic, fault: &str, entity: &str) -> Option<String> {
    let part = match about {
        Topic::Menu | Topic::Keys => Part::Hands,
        Topic::Speed => Part::Time,
        // On a page that nobody opens in the run.
        _ if how == "cut off" || fault == "silent key" => Part::Hands,
        _ => Part::Look,
    };
    let critique = judge(how, &[part]);
    let Some(found) = critique.flaws.iter().find(|one| one.about == about && one.fault == fault) else {
        return Some(format!("{how}: `{fault}` was not found\n{critique}"));
    };
    if !found.entity.contains(entity) || found.fix.is_empty() {
        return Some(format!("{how}: {found:?}"));
    }
    for one in &critique.flaws {
        let [width, height] = one.window.unwrap_or(critique.size).map(|side| side as i32);
        if one.at.is_some_and(|[x, y, w, h]| x < 0 || y < 0 || w < 1 || h < 1 || x + w > width || y + h > height) {
            return Some(format!("{how}: a mark outside of the picture: {one:?}"));
        }
    }
    // One fault can have another one for the same thing: a figure without legs has no steps either.
    let more = critique.flaws.iter().any(|one| one.is_bad() && one.fault != fault && one.entity != found.entity);
    more.then(|| format!("{how}: too much is bad\n{critique}"))
}
fn finds(all: &[(&str, Topic, &str, &str)]) {
    let wrong: Vec<String> =
        all.iter().filter_map(|(how, about, fault, who)| differs(how, *about, fault, who)).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_good_game_is_left_alone() {
    let critique = judge("good", &Part::ALL);
    assert!(critique.is_good(), "{critique}");
    critique.check().unwrap();
    // Two figures that wear something, and only the wind is heard. More is not said.
    assert!(critique.flaws.iter().all(|one| ["mannequin", "no music"].contains(&one.fault.as_str())), "{critique}");
    assert!((3..=8).contains(&critique.questions.len()), "{critique}");
}

#[test]
fn a_judged_game_goes_on_as_if_nobody_had_looked() {
    let go = |play: &mut Play<Court>| {
        play.axis("ahead", 1.).step(40).press("jump").step(30);
    };
    let court = |judged: bool| {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(folder.path().join("assets/scenes")).unwrap();
        let text = format!("{}\n[entities.fault]\nwrong.how = \"no title\"\n", scene("no title"));
        std::fs::write(folder.path().join("assets/scenes/court.toml"), text).unwrap();
        let mut play = Play::<Court>::at(folder.path().into(), 1, None).unwrap();
        if judged {
            play.critic(go).unwrap();
        } else {
            go(&mut play);
        }
        go(&mut play);
        (play.hash(), format!("{:?}", play.heard()))
    };
    assert_eq!(court(true), court(false));
}

#[test]
fn placeholders_are_found() {
    finds(&[
        ("box hero", Topic::Art, "placeholder", "hero"),
        ("mannequin", Topic::Art, "mannequin", "hero"),
        ("bare ground", Topic::Art, "bare ground", "ground"),
        ("grid", Topic::Art, "bare ground", "ground"),
    ]);
}

#[test]
fn walls_of_another_level_do_not_move_through_the_scene() {
    let critique = judge("another level", &[Part::Look]);
    assert!(critique.flaws.iter().all(|one| !one.what.contains("moves through")), "{critique}");
}

#[test]
fn whoever_another_world_does_not_have_has_not_died() {
    let critique = judge("another world", &[Part::Look]);
    assert!(critique.flaws.iter().all(|one| !one.what.contains("cell-") || !one.what.contains("dies")), "{critique}");
}

#[test]
fn texts_that_cannot_be_read_are_found() {
    finds(&[
        ("tiny", Topic::Text, "too small", "Take all"),
        ("faint", Topic::Text, "faint", "Take all"),
        ("sticks out", Topic::Text, "sticks out", "Take all"),
        ("written over", Topic::Text, "overlap", "Mind"),
        ("narrow window", Topic::Text, "outside", "Take all"),
        ("cut off", Topic::Text, "cut off", "pause"),
    ]);
}

#[test]
fn texts_that_nobody_has_to_read_are_left_alone() {
    for how in ["looked at", "closed"] {
        let critique = judge(how, &[Part::Look]);
        assert!(critique.flaws.iter().all(|one| one.about != Topic::Text), "{how}\n{critique}");
    }
}

#[test]
fn silence_is_found() {
    finds(&[
        ("silent jump", Topic::Sound, "silent", "hero"),
        ("silent jump", Topic::Sound, "silent key", "jump"),
        ("silent steps", Topic::Sound, "silent steps", "hero"),
        ("silent coin", Topic::Sound, "silent", "coin"),
        ("silent strike", Topic::Sound, "silent", "guard"),
        ("no music", Topic::Sound, "no music", ""),
    ]);
}

#[test]
fn figures_that_do_not_move_as_they_should_are_found() {
    finds(&[
        ("stiff", Topic::Animation, "stiff", "hero"),
        ("never plays", Topic::Animation, "never plays", "hero"),
        ("no reaction", Topic::Animation, "no reaction", "guard"),
        ("vanishes", Topic::Animation, "vanishes", "guard"),
        ("missing states", Topic::Animation, "missing states", "guard"),
    ]);
}

#[test]
fn cameras_and_pictures_are_judged() {
    finds(&[
        ("camera inside", Topic::Camera, "camera inside", "wrong"),
        ("hidden", Topic::Camera, "hidden player", "hero"),
        ("lost", Topic::Camera, "lost player", "hero"),
        ("no camera", Topic::Camera, "no camera", ""),
        ("dark", Topic::Picture, "too dark", ""),
        ("burnt out", Topic::Picture, "burnt out", ""),
        ("still", Topic::Picture, "still", ""),
        ("still film", Topic::Picture, "still", ""),
        ("slow ticks", Topic::Speed, "slow ticks", ""),
    ]);
}

#[test]
fn things_in_wrong_places_are_found() {
    finds(&[
        ("floats", Topic::World, "floats", "wrong"),
        ("sinks", Topic::World, "sinks", "wrong"),
        ("no collider", Topic::World, "no collider", "wrong"),
        ("flickers", Topic::World, "flickers", "ground"),
        ("falls out", Topic::World, "fell out", "hero"),
        ("falls after a crate", Topic::World, "fell out", "hero"),
        ("falls off a platform", Topic::World, "fell out", "hero"),
    ]);
}

#[test]
fn menus_and_keys_are_tried() {
    finds(&[
        ("no title", Topic::Menu, "no title", ""),
        ("no pause", Topic::Menu, "no pause", ""),
        ("no rest", Topic::Menu, "no rest", ""),
        ("forgets", Topic::Menu, "forgets", "volume"),
        ("dead key", Topic::Keys, "no answer", "strike"),
        ("misnamed", Topic::Errors, "problem", ""),
    ]);
    // What turns a camera is not to blame for one that is missing.
    let critique = judge("no camera", &[Part::Hands]);
    assert!(!critique.flaws.iter().any(|one| one.about == Topic::Keys), "{critique}");
}
