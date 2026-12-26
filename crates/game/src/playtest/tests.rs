//! Small levels with one mistake each, and one without.
use super::diary::Diary;
use super::moves::Move;
use super::rules::Rules;
use super::runner::Runner;
use super::{Options, playtest, program};
use crate::base::Base;
use crate::host::Host;
use crate::prelude::*;
use agentengine_reflect::Value;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// `S` is the start, `G` the end, `^` kills, `*` is a gem.
const LEVELS: [(&str, [&str; 8]); 10] = [
    (
        "good",
        [
            "###############",
            "#.............#",
            "#......*......#",
            "#.............#",
            "#.....###.....#",
            "#S..###.......#",
            "#####^^#..#..G#",
            "###############",
        ],
    ),
    (
        "pit",
        [
            "###############",
            "#.............#",
            "#.............#",
            "#S...........G#",
            "####...########",
            "#..#...########",
            "#..#...########",
            "###############",
        ],
    ),
    (
        "wall",
        [
            "###############",
            "#......#......#",
            "#......#......#",
            "#......#......#",
            "#......#......#",
            "#S.....#.....G#",
            "###############",
            "###############",
        ],
    ),
    (
        "hole",
        [
            "###############",
            "#.............#",
            "#.............#",
            "#S....*......G#",
            "#####..########",
            "#####..########",
            "#####..########",
            "#####..########",
        ],
    ),
    (
        "crash",
        [
            "###############",
            "#.............#",
            "#......*......#",
            "#....#####....#",
            "#S.*.......*.G#",
            "###############",
            "###############",
            "###############",
        ],
    ),
    (
        "menu",
        [
            "###############",
            "#.............#",
            "#.............#",
            "#.............#",
            "#S...........G#",
            "###############",
            "###############",
            "###############",
        ],
    ),
    (
        "growth",
        [
            "###############",
            "#.............#",
            "#.............#",
            "#.............#",
            "#S...........G#",
            "###############",
            "###############",
            "###############",
        ],
    ),
    (
        "plan",
        [
            "###############",
            "#.............#",
            "#.............#",
            "#.............#",
            "#S...........G#",
            "#####^^##^^####",
            "###############",
            "###############",
        ],
    ),
    (
        "clock",
        [
            "###############",
            "#.............#",
            "#.............#",
            "#.............#",
            "#S...........G#",
            "###############",
            "###############",
            "###############",
        ],
    ),
    (
        "dead",
        [
            "###############",
            "#.............#",
            "#.............#",
            "#.............#",
            "#S...........G#",
            "###############",
            "###############",
            "###############",
        ],
    ),
];

#[derive(Clone, Reflect)]
struct Hop {
    level: String,
    page: Page,
    at: Vec2,
    up: f32,
    gems: Vec<Vec2>,
    deaths: u32,
    marks: Vec<u32>,
    noise: u32,
}
#[derive(Clone, Copy, PartialEq, Reflect)]
enum Page {
    Title,
    Help,
    Playing,
    Won,
}
#[derive(Clone, Reflect)]
enum Order {
    Walk(f32),
    Jump,
    Wave,
    Show(Page),
}

impl Hop {
    fn cell(&self, x: f32, y: f32) -> u8 {
        let rows = LEVELS.iter().find(|(name, _)| *name == self.level).map_or(LEVELS[0].1, |(_, rows)| rows.to_owned());
        let row = 7 - y.floor() as i32;
        if row > 7 { b'.' } else { rows[row.max(0) as usize].as_bytes()[(x.floor() as usize).min(14)] }
    }
    fn is_free(&self, at: Vec2) -> bool {
        [(-0.3, 0.), (0.3, 0.), (-0.3, 0.8), (0.3, 0.8)].iter().all(|(x, y)| self.cell(at.x + x, at.y + y) != b'#')
    }
    fn find(&self, letter: u8) -> Vec<Vec2> {
        let all = (0..15_u8).flat_map(|x| (0..8_u8).map(move |y| Vec2::new(x.into(), y.into())));
        all.filter(|at| self.cell(at.x, at.y) == letter).collect()
    }
    fn begin(&mut self) {
        let start = self.find(b'S')[0];
        (self.at, self.up) = (start + Vec2::new(0.5, 0.), 0.);
    }
}

/// Files of a kind of its own, as games have them for how hard they are.
#[derive(Clone, Reflect)]
struct Grade {
    #[allow(dead_code)]
    harm: f64,
}

impl Game for Hop {
    const NAME: &str = "hop";
    type Command = Order;
    fn types(types: &mut Types) {
        types.files::<Grade>("grades");
    }
    fn settings(settings: &mut Settings) {
        settings.bindings.axis("walk", ["a/d"]).action("jump", ["space"]).action("wave", ["w"]);
    }
    fn new(start: &mut Start) -> Result<Self> {
        let level = start.scene.clone().unwrap_or_else(|| "good".into());
        let mut hop = Self {
            page: if level == "menu" { Page::Title } else { Page::Playing },
            level,
            at: Vec2::ZERO,
            up: 0.,
            gems: Vec::new(),
            deaths: 0,
            marks: Vec::new(),
            noise: 0,
        };
        hop.gems = hop.find(b'*');
        hop.begin();
        Ok(hop)
    }
    fn scenes() -> Vec<String> {
        LEVELS.iter().map(|(name, _)| (*name).into()).collect()
    }
    fn controls(&self, input: &Controls, send: &mut Vec<Order>) {
        if self.page != Page::Playing {
            return;
        }
        if input.axis("walk") != 0. {
            send.push(Order::Walk(input.axis("walk")));
        }
        send.extend(input.pressed("jump").then_some(Order::Jump));
        send.extend((self.level == "dead" && input.pressed("wave")).then_some(Order::Wave));
    }
    fn ui(&self, ui: &mut Ui, send: &mut Vec<Order>) {
        let all: &[(&str, Page)] = match self.page {
            Page::Title => &[("Play", Page::Playing), ("Help", Page::Help)],
            // Somebody has forgotten where it leads to.
            Page::Help => &[("Back", Page::Help)],
            _ => &[],
        };
        for (text, page) in all {
            if ui.button(text).clicked() {
                send.push(Order::Show(*page));
            }
        }
    }
    /// Somebody who runs, and jumps a little before each edge. It says so for where it is, and not for later.
    fn playtest(&self, bot: &mut Bot) {
        bot.won(self.page == Page::Won);
        bot.deaths(self.deaths);
        if self.level == "plan" {
            bot.push("walk", 1.);
            if self.cell(self.at.x + 1.2, self.at.y - 0.5) == b'^' && self.cell(self.at.x, self.at.y - 0.5) == b'#' {
                bot.press("jump");
            }
        }
    }
    fn step(&mut self, step: &mut Step<Order>) {
        let (mut walk, mut jump) = (0., false);
        for order in step.commands {
            match order {
                Order::Walk(by) => walk = *by,
                Order::Jump => jump = true,
                Order::Wave => {}
                Order::Show(page) => self.page = *page,
            }
        }
        if self.page != Page::Playing {
            return;
        }
        let on_ground = !self.is_free(self.at - Vec2::new(0., 0.02));
        if self.at.y > -1. && on_ground {
            self.up = if jump { 0.21 } else { 0. };
        }
        self.up = (self.up - 0.01).max(-0.4);
        let next = self.at + Vec2::new(walk * 0.08, 0.);
        if self.is_free(next) {
            self.at = next;
        }
        for _ in 0..4 {
            let next = self.at + Vec2::new(0., self.up / 4.);
            if self.is_free(next) {
                self.at = next;
            }
        }
        let cell = Vec2::new(self.at.x.floor(), (self.at.y + 0.3).floor());
        let taken = self.gems.iter().position(|gem| *gem == cell);
        if let Some(taken) = taken {
            // The last of three gems, and only if it is not taken as the last one.
            if self.level == "crash" && self.gems.len() == 2 && taken == 0 {
                let none = self.gems[self.gems.len()..].len();
                self.gems.remove(none + 7);
            }
            self.gems.remove(taken);
        }
        match self.cell(self.at.x, self.at.y + 0.3) {
            b'^' => {
                self.deaths += 1;
                self.begin();
            }
            b'G' => self.page = Page::Won,
            _ => {}
        }
        if self.level == "growth" {
            self.marks.push(1);
        }
        if self.level == "clock" && step.tick.0.is_multiple_of(60) {
            static CLOCK: AtomicU32 = AtomicU32::new(0);
            self.noise = CLOCK.fetch_add(1, Relaxed);
        }
    }
}

/// What the bots say about one level.
fn told(level: &str, seconds: f64) -> Value {
    let folder = tempfile::tempdir().unwrap();
    let options = Options { seconds, jobs: 3, scene: Some(level.into()), pictures: false, ..Options::default() };
    let told = playtest::<Hop>(folder.path(), &options).unwrap();
    println!(
        "{}",
        told["text"].as_array().unwrap().iter().map(|line| line.as_str().unwrap()).collect::<Vec<_>>().join("\n")
    );
    told
}
fn kinds(told: &Value) -> Vec<String> {
    told["findings"].as_array().unwrap().iter().map(|one| one["kind"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn a_good_level_is_won_and_has_no_findings() {
    let told = told("good", 3.);
    assert_eq!(kinds(&told), [""; 0], "{told}");
    let skills = told["skills"].as_array().unwrap();
    assert!(skills.iter().all(|one| one["won"].as_u64() > Some(0)), "{skills:?}");
}

/// Nobody has to find the keys that win a level by trial.
#[test]
fn the_best_game_becomes_a_test() {
    let folder = tempfile::tempdir().unwrap();
    for file in ["win.replay", "win.play"] {
        let keep = folder.path().join("tests").join(file);
        let options = Options {
            seconds: 2.,
            jobs: 3,
            scene: Some("good".into()),
            pictures: false,
            keep: Some(keep.clone()),
            ..Options::default()
        };
        let told = playtest::<Hop>(folder.path(), &options).unwrap();
        let text = told["text"].to_string();
        assert!(text.contains("won in 0:0") && text.contains(&format!("kept in tests/{file}")), "{text}");
        let best = std::fs::read_to_string(folder.path().join(".x/playtest/best.play")).unwrap();
        assert!(best.starts_with("# The best game: won in") && best.contains("step "), "{best}");
        let bytes = std::fs::read(keep).unwrap();
        if file == "win.replay" {
            let replay = agentengine_sim::Replay::from_bytes(&bytes).unwrap();
            assert!(replay.verify().is_ok() && replay.until.0 > 60, "{} ticks", replay.until.0);
        } else {
            let text = String::from_utf8(bytes).unwrap();
            assert!(text.contains("start --scene good") && text.contains("\nstep "), "{text}");
        }
    }
}

#[test]
fn a_file_of_a_folder_can_be_compared_and_a_mistake_is_told_at_once() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(folder.path().join("assets/grades")).unwrap();
    std::fs::write(folder.path().join("assets/grades/easy.toml"), "harm = 1").unwrap();
    let compare = |key: &str, with: [&str; 2]| {
        let with = with.map(str::to_owned).to_vec();
        let options =
            Options { seconds: 2., jobs: 3, compare: Some((key.into(), with)), pictures: false, ..Options::default() };
        playtest::<Hop>(folder.path(), &options).map(|told| told["text"].to_string())
    };
    let text = compare("grades/easy.toml:harm", ["1", "0.5"]).unwrap();
    assert!(text.contains("harm of assets/grades/easy.toml, with the same") && text.contains("with 0.5"), "{text}");
    let began = std::time::Instant::now();
    for (key, value, told) in [
        ("grades/easy.toml:hram", "1", "did you mean `harm`"),
        ("grades/esy.toml:harm", "1", "did you mean `grades/easy.toml`"),
        ("harm", "much", "expected a number"),
    ] {
        let fault = compare(key, ["1", value]).unwrap_err().to_string();
        assert!(fault.contains(told), "{key}: {fault}");
    }
    assert!(began.elapsed().as_secs_f64() < 1.5, "before anybody plays");
}

#[test]
fn a_beginner_with_a_plan_thinks_of_where_it_will_be() {
    let told = told("plan", 2.);
    let beginner = &told["skills"][0];
    // Without that half of its jumps begin behind the edge, and 4 of 10 games come to their end.
    let [won, games] = ["won", "games"].map(|key| beginner[key].as_f64().unwrap());
    assert!(won > games * 0.9, "{beginner}");
}

#[test]
fn each_mistake_is_found() {
    let expected = [
        ("pit", "no way out"),
        ("wall", "never won"),
        ("hole", "falls forever"),
        ("crash", "crash"),
        ("menu", "menu trap"),
        ("growth", "growth"),
        ("clock", "not deterministic"),
        ("dead", "no effect"),
    ];
    for (level, kind) in expected {
        let mut told = self::told(level, 2.);
        // Each check has a part of that time, and a busy computer does not get through all of them.
        if told["findings"][0]["kind"] != kind {
            told = self::told(level, 20.);
        }
        let first = &told["findings"][0];
        assert_eq!(first["kind"], kind, "{level}: {told}");
        // Each can be repeated, and a crash in a few steps.
        assert!(first["file"].is_string() || kind == "never won" || kind == "no effect", "{first}");
        assert!(kind != "crash" || first["more"][0].as_str().unwrap().starts_with("after "), "{first}");
    }
}

/// What `agentengine watch` asks for.
fn watched(level: &str, more: Value, folder: &std::path::Path) -> Value {
    let mut options = json!({"time": 1, "scene": level, "pictures": false, "watch": {"time": 20, "scenes": [level]}});
    for (key, value) in more.as_object().into_iter().flatten() {
        options["watch"][key] = value.clone();
    }
    program::<Hop>(folder, &options.to_string(), true)
}
fn text(told: &Value) -> String {
    told["text"].as_array().unwrap().iter().map(|line| line.as_str().unwrap()).collect::<Vec<_>>().join("\n")
}

#[test]
fn a_game_is_told_as_it_was() {
    let folder = tempfile::tempdir().unwrap();
    let told = watched("plan", json!({}), folder.path());
    let said = text(&told);
    assert!(told["won"] == true && told["same"] == true && said.contains("won in 0:0"), "{said}");
    // The same seed is the same game, whoever helps to think.
    let again = text(&watched("plan", json!({}), folder.path()));
    assert_eq!(said, again);
    // The script leads to the same end, and what is told of a tick is what is there then.
    let script = std::fs::read_to_string(folder.path().join(told["script"].as_str().unwrap())).unwrap();
    assert!(script.contains("agentengine run --scene plan .x/watch/plan-good-1.play"), "{script}");
    let last = told["lines"].as_array().unwrap().last().unwrap();
    assert!(last["what"].as_str().unwrap().contains("won") && last["tick"] == told["ticks"], "{last}");
}

#[test]
fn games_of_several_kinds_are_counted() {
    let folder = tempfile::tempdir().unwrap();
    let told = watched("plan", json!({"games": 3, "skills": ["good"], "set": [["deaths", ["0", "7"]]]}), folder.path());
    let rows = told["rows"].as_array().unwrap();
    assert_eq!((rows.len(), &told["games"], &told["missing"]), (2, &json!(6), &json!(0)), "{}", text(&told));
    assert!(rows.iter().all(|row| row["seeds"]["won"] == json!([1, 2, 3])), "{told}");
    let fault = program::<Hop>(folder.path(), &json!({"watch": {"set": [["deahts", ["1"]]]}}).to_string(), true);
    assert!(fault["fault"].as_str().unwrap().contains("deahts"));
}

/// Somebody who walks past a mark with a camera above, and looks where the pointer is.
#[derive(Clone, Reflect)]
struct Walk {
    world: World,
    /// Of all places that it has looked at, so that one wrong tick is seen in the end.
    looks: Vec3,
    ticks: u32,
}
#[derive(Clone, Reflect)]
enum Go {
    Walk(f32),
    Look(Vec3),
}
impl Game for Walk {
    const NAME: &str = "walk";
    type Command = Go;
    fn settings(settings: &mut Settings) {
        settings.bindings.axis("walk", ["a/d"]);
    }
    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.world();
        let (hero, eye) = (world.spawn("hero"), world.spawn("eye"));
        world.with(hero, Transform::default());
        let above = Transform::at(Vec3::new(0., 10., 6.)).look_at(Vec3::ZERO);
        world.with(eye, above).with(eye, Camera::fov(50.));
        Ok(Self { world, looks: Vec3::ZERO, ticks: 0 })
    }
    fn controls(&self, controls: &Controls, commands: &mut Vec<Go>) {
        commands.push(Go::Walk(controls.axis("walk")));
        commands.extend(controls.ground(0.).map(Go::Look));
    }
    fn step(&mut self, step: &mut Step<Go>) {
        self.ticks += 1;
        for command in step.commands {
            match command {
                Go::Look(at) => self.looks += *at,
                Go::Walk(by) => {
                    for name in ["hero", "eye"] {
                        let place = self.world.find(name).and_then(|one| self.world.get_mut::<Transform>(one));
                        place.into_iter().for_each(|place| place.position.x += by * 0.1);
                    }
                }
            }
        }
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn playtest(&self, bot: &mut Bot) {
        let Some(hero) = self.world.find("hero") else { return };
        bot.player(hero, &self.world);
        bot.won(self.ticks > 300);
        bot.plan(|bot| {
            bot.push("walk", if self.ticks % 120 < 90 { 1. } else { -1. });
            // Now and then, so that it thinks with the pointer and without it.
            if self.ticks % 50 > 25 {
                bot.aim(Vec3::new(4., 0., -2.));
            }
        });
    }
}

#[test]
fn whoever_aims_with_a_camera_that_moves_plays_the_same_a_second_time() {
    let folder = tempfile::tempdir().unwrap();
    for skill in ["beginner", "average", "good"] {
        let options = json!({"time": 1, "pictures": false, "watch": {"time": 20, "skills": [skill]}});
        let told = program::<Walk>(folder.path(), &options.to_string(), true);
        assert!(told["won"] == true && told["same"] == true, "{skill}: {}", text(&told));
    }
}

/// A game that runs in one of the levels.
fn running(level: &str, folder: &std::path::Path) -> Host<Hop> {
    let base = Base::open::<Hop>(folder).unwrap();
    Runner::begin(base, Some(level), 1).unwrap().host
}
/// The step `bot` of a script, in parts as long as `ms`.
fn bot(host: &mut Host<Hop>, mut ask: Value, ms: Option<u64>) -> Value {
    loop {
        ask["ms"] = json!(ms);
        let told = host.other("bot", &ask).unwrap().unwrap();
        if told["unfinished"] != true {
            return told;
        }
        ask = json!({});
    }
}

#[test]
fn a_bot_plays_on_in_a_game_that_runs() {
    let folder = tempfile::tempdir().unwrap();
    let mut game = running("plan", folder.path());
    let start = game.session.moment();
    let told = bot(&mut game, json!({"ticks": 900}), None);
    assert!(told["end"] == "won" && game.session.state.game.page == Page::Won, "{}", text(&told));
    assert_eq!((&told["steps"], text(&told).contains("warning")), (&json!(game.session.tick.0), false), "{told}");
    let (end, tick) = (game.session.hash(), game.session.tick);
    // It lets go of what it has held, and gives the keys back.
    assert!(game.session.controls.fingers().is_empty(), "{:?}", game.session.controls.fingers());

    // In small parts it is the same game, and so it is with somebody new.
    for mut other in [game, running("plan", folder.path())] {
        other.session.back_to(&start);
        let again = bot(&mut other, json!({"ticks": 900}), Some(1));
        assert_eq!((text(&again), other.session.hash(), other.session.tick), (text(&told), end, tick));
        // Whoever goes on after the end does not end again at once.
        assert_eq!(bot(&mut other, json!({"ticks": 70}), None)["steps"], 70);
    }

    // One time after the other, with a look in between.
    let halves = || {
        let mut game = running("plan", folder.path());
        let told = [0, 1, 2].map(|_| text(&bot(&mut game, json!({"ticks": 40, "skill": "average"}), None)));
        (told, game.session.hash(), game.session.tick.0)
    };
    assert_eq!((halves(), halves().2), (halves(), 120));
    let mut game = running("plan", folder.path());
    let fault = |game: &mut Host<Hop>, ask: Value| game.other("bot", &ask).unwrap().unwrap_err();
    assert!(fault(&mut game, json!({"ticks": 5, "skill": "god"})).fix.contains("good"));
    assert!(fault(&mut game, json!({})).fix.contains("bot 10s"));
}

/// A bot tries the page of settings too. With a larger interface the next try would find other buttons.
#[test]
fn settings_go_back_with_the_moment() {
    let folder = tempfile::tempdir().unwrap();
    let mut game = running("plan", folder.path());
    let (start, usual) = (game.session.moment(), game.session.player.profile.clone());
    game.session.change_player("preferences/interface", &json!(2)).unwrap();
    game.session.change_player("keys/jump", &json!(["j"])).unwrap();
    let changed = game.session.moment();
    game.session.back_to(&start);
    assert_eq!(game.session.player.profile, usual);
    game.session.back_to(&changed);
    assert_eq!((game.session.preferences().interface, game.session.player.profile.keys.len()), (2., 1));
    game.session.settle(&usual);
    assert_eq!(game.session.player.profile, usual);
}

/// The copy in which the bot thinks cannot know it, so the bot looks again at the game itself.
#[test]
fn a_bot_goes_on_where_the_game_is_and_not_where_it_thought() {
    let folder = tempfile::tempdir().unwrap();
    let mut game = running("clock", folder.path());
    let told = bot(&mut game, json!({"ticks": 200}), None);
    assert_eq!(told["steps"], 200);
    let said = text(&told);
    assert!(said.contains("Something counts that is not in the state") && said.contains("only tries keys"), "{said}");
}

#[test]
fn hands_that_do_nothing_are_told() {
    let folder = tempfile::tempdir().unwrap();
    let mut game = running("good", folder.path());
    let mut diary = Diary::new(&game, Default::default(), None);
    diary.look(&game, &Rules::default());
    // It holds a key for ten seconds, but for a moment now and then, and does nothing for nine.
    let hold = |ticks| Move { held: vec!["wave".into()], ticks, ..Move::default() };
    let jump = Move { taps: vec!["jump".into()], ticks: 1, ..Move::default() };
    let moves = [hold(300), Move::wait(2), hold(298), jump.clone(), Move::wait(540), jump, Move::wait(200)];
    for one in &moves {
        for i in 0..one.ticks {
            diary.hands(&if i == 0 { one.clone() } else { one.after() });
            game.step();
            diary.look(&game, &Rules::default());
        }
    }
    let told = diary.finish("goes on".into(), usize::MAX);
    let idle = told.lines.iter().map(super::diary::Line::what).filter(|what| what.contains("for"));
    assert_eq!(idle.collect::<Vec<_>>(), ["only holds wave for 10 s", "does nothing for 9 s"]);
}
