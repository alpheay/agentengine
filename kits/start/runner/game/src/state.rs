//! Chasing Morning: the state of the game, its rules, and what the player sees.
use super::pilot;
use super::sky::{self, DAY};
use super::things::{self, Met};
use super::way::{self, Land, Map, Passes, Piece, Way};
use crate::kit::hud::{self, Hud};
use crate::kit::menus::{self, Menus, Outcome, Page};
use crate::kit::platformer::{self, Looks, Platformer};
use crate::kit::saves::{PROGRESS, Progress};
use agentengine_game::Surface;
use agentengine_game::prelude::*;
use agentengine_game::sprite::{SpriteAnimation, Tilemap};

/// The scene behind the title, where the fox runs by itself.
const TITLE: &str = "title";

/// Everything that a later tick depends on. Agents see it and set it by path.
#[derive(Clone, Reflect)]
pub struct State {
    pub world: World,
    pub physics: Physics2,
    pub menus: Menus,
    pub hud: Hud,
    pub way: Way,
    pub run: Run,
    pub mode: Mode,
    /// How many runs there were ever, so that a way without end is another one each time.
    pub runs: u64,
    /// How often in a row the player has lost.
    pub lost: u32,
    /// The fox plays by itself, as behind the title: `set auto true`, for pictures and to look at a new piece.
    pub auto: bool,
}

/// What counts since this run has begun.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Run {
    pub metres: f32,
    pub speed: f32,
    pub gems: u32,
    pub cherries: u32,
    /// How often a cherry has saved the runner.
    pub hits: u32,
    /// Animals without touching the ground between them.
    pub chain: u32,
    /// Ticks for which nothing can hurt.
    pub safe: u32,
    /// Ticks that it runs against something.
    pub stuck: u32,
    /// The farthest before this run, and whether the runner is beyond that.
    pub best: f32,
    pub beaten: bool,
    /// How many lands lie behind the newest piece of the way.
    pub stretch: usize,
    /// How many signs stand there, and whether that at the best distance does.
    pub signs: i32,
    pub marked: bool,
    pub ends: Option<Ending>,
    /// The runner's last jump, when it is over.
    pub falls: Vec2,
    /// How much of the light of the day is here, and of the lamps.
    pub light: f32,
    pub lamps: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Ending {
    Home,
    Down,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Mode {
    Calm,
    #[default]
    Brisk,
    Wild,
}
/// `assets/modes.toml`.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Modes {
    pub calm: Numbers,
    pub brisk: Numbers,
    pub wild: Numbers,
}
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Numbers {
    pub name: String,
    /// All speeds times this.
    #[reflect(min = 0.3)]
    pub speed: f32,
    pub cherries: u32,
    /// So many gems are a cherry.
    #[reflect(min = 1)]
    pub gems: u32,
    /// Seconds of even ground between two pieces.
    #[reflect(min = 0.3)]
    pub rest: f32,
}
static MODES: Tuning<Modes> = Tuning::new("assets/modes.toml", include_str!("../assets/modes.toml"));

impl Mode {
    const ALL: [Self; 3] = [Self::Calm, Self::Brisk, Self::Wild];
    pub fn numbers(self) -> &'static Numbers {
        let all = MODES.get();
        match self {
            Self::Calm => &all.calm,
            Self::Brisk => &all.brisk,
            Self::Wild => &all.wild,
        }
    }
}

/// What a scene says about its run.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Course {
    /// Metres to the house. 0 is a way without end.
    #[reflect(min = 0)]
    pub long: f32,
    /// How fast it begins and how fast it gets, in metres per second.
    pub speed: [f32; 2],
    /// After so many metres half of that is reached.
    #[reflect(min = 1)]
    pub half: f32,
    /// When it begins, and how many metres a whole day is long.
    pub hour: f32,
    #[reflect(min = 1)]
    pub day: f32,
    /// Files of `assets/lands`, one after the other, and again from the first. Each is so many metres long, and each
    /// but the first one begins with a cherry.
    pub lands: Vec<String>,
    #[reflect(min = 20)]
    pub each: f32,
    /// The pieces that come first, in this order, and which come after them. An empty list is all of them.
    pub first: Vec<String>,
    pub pieces: Vec<String>,
    /// The same number is the same way. 0 is another way in each run.
    pub dice: u64,
    /// So many metres are one star, two and three, for a way without end.
    pub medals: Vec<f32>,
}

impl Default for Course {
    fn default() -> Self {
        let (lands, first, pieces, medals) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let (long, speed, half, hour, day, each) = (0., [7., 12.], 400., 8., 1200., 200.);
        Self { long, speed, half, hour, day, lands, each, first, pieces, dice: 0, medals }
    }
}

impl Course {
    pub fn speed_at(&self, metres: f32, mode: Mode) -> f32 {
        let part = metres.max(0.) / (metres.max(0.) + self.half);
        (self.speed[0] + (self.speed[1] - self.speed[0]) * part) * mode.numbers().speed
    }
    pub fn hour_at(&self, metres: f32) -> f32 {
        (self.hour + metres / self.day * 24.).rem_euclid(24.)
    }
}

/// The camera: so far it looks ahead of the runner, and so high above the ground.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Eye {
    pub ahead: f32,
    pub above: f32,
    /// What `ahead` is by now, because it goes over slowly.
    #[reflect(memory)]
    pub now: Option<Vec2>,
}

/// Who runs.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
pub struct Runs {}

#[derive(Clone, Reflect)]
pub enum Command {
    /// The one key is down in this tick. The longer it is held, the higher the jump.
    Jump,
    Mode(Mode),
    Menu(menus::Command),
}

impl State {
    pub fn runner(&self) -> Option<Entity> {
        self.world.first::<Runs>().map(|(runner, _)| runner)
    }
    pub fn course(&self) -> Course {
        self.world.first::<Course>().map(|(_, course)| course.clone()).unwrap_or_default()
    }

    /// Another run begins.
    fn arrive(&mut self, step: &mut Step<Command>) {
        let course = self.course();
        let is_title = self.menus.playing.is_empty() || self.menus.playing == TITLE;
        if !is_title {
            self.runs += 1;
            step.keep("runs", self.runs);
        }
        (self.physics, self.hud) = (Physics2::new(), Hud::default());
        self.way = Way::new(if course.dice > 0 { course.dice } else { self.runs * 7919 + 1 });
        let best = progress(step).levels.get(&self.menus.playing).and_then(|level| level.score).unwrap_or(0.);
        let cherries = self.mode.numbers().cherries;
        self.run = Run { cherries, best: if course.long > 0. { 0. } else { best as f32 }, light: 1., ..Run::default() };
        self.way.enter(course.lands.first().map_or("meadow", String::as_str));
        self.way.rest(&mut self.world, step, 24 + 8);
        for name in &course.first {
            self.way.piece(&mut self.world, step, name);
            let rest = self.rest(self.run.speed);
            self.way.rest(&mut self.world, step, rest);
        }
        self.grow(&course, step);
        sky::show(&mut self.world, course.hour, 1., 0.);
    }

    /// Even ground for whoever runs so fast.
    fn rest(&self, speed: f32) -> i32 {
        (speed.max(6.) * self.mode.numbers().rest).ceil() as i32
    }

    /// The way is always there before anybody sees it.
    fn grow(&mut self, course: &Course, step: &mut Step<Command>) {
        while (self.way.end as f32) < self.run.metres + 34. {
            let metres = self.way.end as f32;
            if course.long > 0. && metres >= course.long {
                self.arrive_home(course, step);
                return;
            }
            let stretch = (metres / course.each).max(0.) as usize;
            let land = course.lands.get(stretch % course.lands.len().max(1));
            self.way.enter(land.map_or("meadow", String::as_str));
            let speed = course.speed_at(metres, self.mode);
            if stretch > self.run.stretch {
                self.run.stretch = stretch;
                self.way.piece(&mut self.world, step, "cherry");
            } else if let Some(name) = self.way.choose(&self.world, &course.pieces, metres, speed) {
                let long = self.world.files::<Piece>().get(&name).map_or(0, Piece::long);
                if course.long > 0. && metres + long as f32 > course.long {
                    // It would reach beyond the end. So the last metres are even, and one sees the house from far.
                    self.way.rest(&mut self.world, step, (course.long - metres).ceil() as i32);
                    continue;
                }
                self.way.piece(&mut self.world, step, &name);
            }
            let rest = self.rest(speed);
            self.way.rest(&mut self.world, step, rest);
        }
        // A sign at each hundred metres, and one where the player has never been before.
        let far = self.way.end - 26;
        while self.run.signs * 100 + 100 < far {
            self.run.signs += 1;
            self.sign(self.run.signs * 100, &(self.run.signs * 100).to_string(), step);
        }
        if self.run.best >= 50. && !self.run.marked && (self.run.best as i32) < far {
            self.run.marked = true;
            self.sign(self.run.best as i32, "Best", step);
        }
    }
    fn sign(&mut self, metres: i32, text: &str, step: &mut Step<Command>) {
        let Some(at) = way::ground(&self.world, metres) else { return };
        let text = json!({"at": [at.x, at.y], "passes": {}, "parts": {"text": {"text2": {"text": text}}}});
        step.spawn(&mut self.world, "run/sign", "", text);
    }
    /// The house at the end of the way.
    fn arrive_home(&mut self, course: &Course, step: &mut Step<Command>) {
        if (self.way.end as f32) < course.long + 60. {
            self.way.stands = i32::MAX;
            let ground = self.way.ground + 1;
            let at = json!({"at": [course.long + 7., ground], "passes": {}});
            step.spawn(&mut self.world, "run/house", "house", at);
            self.way.rest(&mut self.world, step, 80);
        }
    }

    /// Something that ends the run, unless there is a cherry.
    fn hurt(&mut self, at: Vec2, step: &mut Step<Command>) {
        let Some(runner) = self.runner().filter(|_| self.run.ends.is_none()) else { return };
        if self.run.safe > 0 {
            // It is still thrown up by what it falls into.
            platformer::bounce(&mut self.world, runner, 5.);
            return;
        }
        step.shake(&mut self.world, 0.5, at);
        step.freeze(&mut self.world, 5);
        step.rumble(0.7, 0.25);
        if self.run.cherries > 0 {
            self.run.cherries -= 1;
            self.run.hits += 1;
            self.run.safe = 110;
            platformer::bounce(&mut self.world, runner, 5.);
            step.sound("power", at).pitch = 0.8;
            step.effect(&mut self.world, "pixel-ring", at);
            step.effect(&mut self.world, "pixel-star", at);
            self.hud.say("heart", "The cherry has saved you");
            return;
        }
        self.run.ends = Some(Ending::Down);
        self.run.falls = Vec2::new(-3., 15.);
        self.lost += 1;
        step.sound("hit", at);
        step.stinger("lost");
        step.effect(&mut self.world, "pixel-puff", at);
        self.world.remove::<Platformer>(runner);
        self.world.remove::<Looks>(runner);
        self.world.remove::<Character2>(runner);
        self.world.remove::<Collider2>(runner);
        self.world.insert(runner, SpriteAnimation::new("hurt"));
        let metres = f64::from(self.run.metres.floor());
        let course = self.course();
        if course.long == 0. {
            let stars = course.medals.iter().filter(|medal| self.run.metres >= **medal).count() as u32;
            let outcome = Outcome::new().title(format!("{metres} metres")).score(metres).stars(stars);
            self.menus.win(step, outcome.count("Gems", self.run.gems).earns(medals(&course.medals)));
        } else {
            let left = (course.long - self.run.metres).ceil().max(1.);
            let text = if self.lost < 4 {
                format!("The house was only {left} metres away.")
            } else {
                "In the settings there is a calmer pace.".into()
            };
            self.menus.lose(step, Outcome::new().text(text).count("Metres", metres).count("Gems", self.run.gems));
        }
        self.menus.ends = Some(0.8);
    }

    fn come_home(&mut self, course: &Course, step: &mut Step<Command>) {
        let Some(runner) = self.runner() else { return };
        (self.run.ends, self.lost) = (Some(Ending::Home), 0);
        step.stinger("won");
        let at = self.world.get::<Transform2>(runner).map_or(Vec2::ZERO, |place| place.position);
        step.effect(&mut self.world, "confetti", at + Vec2::new(0., 3.));
        let stars = 1 + u32::from(self.run.gems >= self.gems(course)) + u32::from(self.run.hits == 0);
        let text = format!("Come home, take {} gems, lose no heart", self.gems(course));
        let outcome = Outcome::new().count_of("Gems", self.run.gems, self.gems(course)).stars(stars).earns(text);
        self.menus.win(step, outcome);
        // The page stands at the left, and the fox beside it before the house.
        self.world.each::<&mut Eye>(|_, eye| eye.ahead = -1.2);
    }
    /// So many are a star: about two of three that there are.
    fn gems(&self, course: &Course) -> u32 {
        course.medals.first().map_or(40, |gems| *gems as u32)
    }

    /// One tick of somebody who runs.
    fn run(&mut self, jump: bool, step: &mut Step<Command>) {
        let course = self.course();
        let Some(runner) = self.runner() else { return };
        let is_home = self.run.ends == Some(Ending::Home);
        self.run.speed = course.speed_at(self.run.metres, self.mode);
        if let Some(me) = self.world.get_mut::<Platformer>(runner) {
            me.speed = self.run.speed;
            me.wish.walk = if is_home { Vec2::ZERO } else { Vec2::new(1., 0.) };
            me.wish.jump = jump && !is_home;
        }
        let told = platformer::step(&mut self.world, step);
        platformer::show(&mut self.world, step, &told);
        step.physics2(&mut self.world, &mut self.physics);
        if step.is_frozen(&self.world) {
            return;
        }
        let Some(feet) = self.world.get::<Transform2>(runner).map(|place| place.position) else { return };
        let body = self.world.get::<Character2>(runner);
        let (on_ground, is_slow) = body.map_or((true, false), |body| (body.on_ground, body.velocity.x < 1.));
        self.run.metres = self.run.metres.max(feet.x);
        self.run.chain = if on_ground { 0 } else { self.run.chain };
        if !on_ground || self.run.safe > 1 {
            self.run.safe = self.run.safe.saturating_sub(1).max(u32::from(self.run.safe > 0));
        } else {
            self.run.safe = 0;
        }

        things::move_on(&mut self.world, feet.x);
        for met in things::meet(&mut self.world, runner, self.run.safe > 0) {
            self.meet(met, step);
        }
        // What the ground does.
        let cell = |x: f32, y: f32| [(feet.x + x).floor() as i32, (feet.y + y).floor() as i32];
        let is = |letter: char, y: f32| [-0.25, 0.25].iter().any(|x| way::letter(&self.world, cell(*x, y)) == letter);
        let is_wet = is('~', 0.4);
        if is_wet || feet.y < self.lowest(feet.x) - 1.2 || is('^', 0.1) && feet.y - feet.y.floor() < 0.6 {
            if is_wet {
                step.effect(&mut self.world, "pixel-splash", feet);
                step.sound("splash", feet);
            }
            self.hurt(feet, step);
        }
        self.run.stuck = if is_slow && !is_home { self.run.stuck + 1 } else { 0 };
        if self.run.stuck > 22 {
            self.run.stuck = 0;
            self.hurt(feet, step);
        }
        if self.run.ends.is_none() {
            if course.long > 0. && self.run.metres >= course.long {
                self.come_home(&course, step);
            }
            if self.run.best >= 50. && self.run.metres > self.run.best && !self.run.beaten {
                self.run.beaten = true;
                step.stinger("found");
                step.effect(&mut self.world, "confetti", feet + Vec2::new(2., 3.));
                self.hud.say("flag", "Farther than ever before!");
            }
        }
        if is_home && let Some(clip) = self.world.get_mut::<SpriteAnimation>(runner).filter(|_| on_ground) {
            clip.play("cheer");
        }
        if let Some(sprite) = self.world.get_mut::<Sprite>(runner) {
            let blinks = self.run.safe > 0 && (step.tick.0 / 4).is_multiple_of(2);
            sprite.tint = if blinks { Color::WHITE.with_alpha(0.35) } else { Color::WHITE };
        }
    }

    /// The camera goes along with the ground and not with the runner, so that a jump or a ledge never hides what comes.
    fn look(&mut self) {
        if self.run.ends == Some(Ending::Down) {
            return;
        }
        let Some(feet) = self.runner().and_then(|runner| self.world.get::<Transform2>(runner)) else { return };
        let feet = feet.position;
        let level =
            |x: f32| self.way.levels.iter().rev().find(|(begin, _)| *begin as f32 <= x).map(|(_, y)| *y as f32 + 1.);
        let ground = level(feet.x + 5.).unwrap_or(0.);
        self.world.each::<(&mut Eye, &mut Transform2)>(|_, (eye, place)| {
            let to = Vec2::new(eye.ahead, (ground + eye.above).max(feet.y + 1.8 - 5.6));
            let now = eye.now.get_or_insert(to);
            let rises = to.y > now.y && to.y > ground + eye.above;
            *now += (to - *now) * Vec2::new(0.06, if rises { 0.12 } else { 0.05 });
            place.position = Vec2::new(feet.x + now.x, now.y);
        });
    }

    /// The lowest ground near here: below that there is nothing any more.
    fn lowest(&self, x: f32) -> f32 {
        let near = self.way.levels.iter().filter(|(begin, _)| (*begin as f32 - x).abs() < 30.);
        near.map(|(_, ground)| *ground as f32).fold(self.way.ground as f32, f32::min)
    }

    fn meet(&mut self, met: Met, step: &mut Step<Command>) {
        match met {
            Met::Took(true, at) => {
                self.run.cherries = (self.run.cherries + 1).min(3);
                step.sound("power", at);
                step.effect(&mut self.world, "pixel-star", at);
            }
            Met::Took(false, at) => {
                self.gem(1, at, step);
            }
            Met::Stomped(at) => {
                self.run.chain += 1;
                step.freeze(&mut self.world, 4);
                step.shake(&mut self.world, 0.25, at);
                step.sound("punch", at).pitch = 0.9 + 0.12 * self.run.chain.min(6) as f32;
                step.effect(&mut self.world, "pixel-puff", at + Vec2::new(0., 0.4));
                self.gem(5 * self.run.chain, at, step);
            }
            Met::Bitten(at) => self.hurt(at, step),
            Met::Thrown(at) => {
                step.sound("jump", at).pitch = 0.7;
                step.effect(&mut self.world, "pixel-ring", at);
            }
        }
    }
    fn gem(&mut self, many: u32, at: Vec2, step: &mut Step<Command>) {
        let each = self.mode.numbers().gems.max(1);
        let before = self.run.gems / each;
        self.run.gems += many;
        // Several in a row go up the scale.
        step.sound("coin", at).pitch = 1. + (self.run.gems % 8) as f32 * 0.06;
        if self.run.gems / each > before && self.run.cherries < 3 {
            self.run.cherries += 1;
            step.sound("level-up", ());
            self.hud.say("heart", "Gems for a cherry!");
        }
    }

    /// What is over the game while it is played.
    fn show(&mut self) {
        let course = self.course();
        let each = self.mode.numbers().gems.max(1);
        self.hud.count("heart", self.run.cherries, None);
        self.hud.count("gem", self.run.gems % each, Some(each));
        if course.long > 0. {
            self.hud.bar("house", self.run.metres / course.long).at(Anchor::TopRight);
        }
        let piece = self.way.piece_at(self.run.metres + 5.).unwrap_or_default();
        let hint = self.world.files::<Piece>().get(piece).and_then(|piece| piece.hint.clone());
        if let Some((action, does)) = hint.filter(|_| self.runs < 12 && self.run.ends.is_none()) {
            let feet =
                self.runner().and_then(|runner| self.world.get::<Transform2>(runner)).map(|place| place.position);
            match feet.filter(|_| action == "-") {
                Some(feet) => self.hud.sign(feet + Vec2::new(0., 2.3), "", &does),
                None => _ = self.hud.hint(&action, &does),
            }
        }
    }
}

fn medals(all: &[f32]) -> String {
    let all: Vec<String> = all.iter().map(|medal| medal.to_string()).collect();
    format!("Stars at {} metres", all.join(", "))
}
fn progress(step: &mut Step<Command>) -> Progress {
    step.kept(PROGRESS).unwrap_or_default()
}

impl Game for State {
    const NAME: &str = "runner";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Chasing Morning".into();
        let keys = &mut settings.bindings;
        keys.action("jump", ["space", "up", "w", "mouse left", "pad south", "pad right trigger"]).label("jump", "Jump");
        menus::settings(settings);
        settings.tables.push(&hud::TABLE);
        settings.tables.push(&MODES);
        settings.tables.push(&DAY);
    }

    fn types(types: &mut Types) {
        types.texts::<Piece>("pieces", "txt", way::ABOUT, Piece::read).files::<Land>("lands");
        types.add::<Course>().add::<Runs>().add::<Eye>().add::<Map>().add::<Passes>();
        things::types(types);
        sky::types(types);
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let menus = Menus::new(start);
        let scene = start.scene.clone().unwrap_or_else(|| TITLE.into());
        let world = start.load(&scene)?;
        let mode = start.kept("mode").unwrap_or_default();
        let runs = start.kept("runs").unwrap_or_default();
        let (physics, hud, way, run) = (Physics2::new(), Hud::default(), Way::default(), Run::default());
        Ok(Self { world, physics, menus, hud, way, run, mode, runs, lost: 0, auto: false })
    }

    /// Compute one tick, a sixtieth of a second.
    fn step(&mut self, step: &mut Step<Command>) {
        let mut jump = false;
        for command in step.commands {
            match command {
                Command::Jump => jump = true,
                Command::Mode(mode) => {
                    self.mode = *mode;
                    step.keep("mode", *mode);
                }
                Command::Menu(command) => self.menus.obey(command, step),
            }
        }
        if self.menus.step(&mut self.world, step) || self.way.made.is_empty() {
            self.arrive(step);
        }
        let is_title = self.menus.playing.is_empty();
        if self.menus.is_paused() && !is_title {
            return;
        }
        self.hud.step(step.seconds);
        if is_title || self.auto {
            // It thinks in every second tick, and in between it goes on.
            let holds = |me: Entity| self.world.get::<Platformer>(me).is_some_and(|me| me.notes.jump);
            jump = if step.tick.0.is_multiple_of(2) { pilot::jumps(self) } else { self.runner().is_some_and(holds) };
        }
        let course = self.course();
        match self.run.ends {
            Some(Ending::Down) => {
                self.run.falls.y -= if step.is_frozen(&self.world) { 0. } else { 0.75 };
                let falls = self.run.falls * Tick::DT;
                self.world.each::<(&Runs, &mut Transform2)>(|_, (_, place)| place.position += falls);
                things::move_on(&mut self.world, self.run.metres);
            }
            _ => self.run(jump, step),
        }
        if is_title && self.run.ends.is_some() {
            // Nobody is there to try again.
            self.run.ends = None;
        }
        self.look();
        self.grow(&course, step);
        self.way.forget(&mut self.world, self.run.metres as i32 - 26);
        let land = self.way.land_at(self.run.metres).and_then(|name| self.world.files::<Land>().get(name).cloned());
        let land = land.unwrap_or_default();
        for map in self.world.having::<(&Map, &Tilemap)>() {
            self.world.insert(map, Surface(land.steps.clone()));
        }
        self.run.light += (land.light - self.run.light) * 0.04;
        self.run.lamps += (land.lamps - self.run.lamps) * 0.04;
        sky::show(&mut self.world, course.hour_at(self.run.metres), self.run.light, self.run.lamps);
        step.heat((self.run.metres / 900.).min(1.));
        if !is_title {
            self.show();
        }
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if self.menus.controls(input, send, Command::Menu) && input.held("jump") {
            send.push(Command::Jump);
        }
    }
    fn preferences(&self) -> Preferences {
        self.menus.preferences()
    }

    fn draw(&self, frame: &mut Frame) {
        if self.menus.is_open() {
            return;
        }
        self.hud.draw(frame);
        let metres = format!("{} m", self.run.metres.max(0.) as u32);
        let (at, size) = (Vec2::new(frame.size.x / 2., 24.), 40.);
        let wide = frame.text_width(&metres, size) + 40.;
        frame.rounded(Rect2::new(at - Vec2::new(wide / 2., 0.), Vec2::new(wide, 54.)), 27., Color::hex(0x0e131fc4));
        let gold = self.run.beaten || self.run.ends == Some(Ending::Home);
        frame.text_centered(
            &metres,
            at + Vec2::new(0., 3.),
            size,
            if gold { Color::hex(0xffd35cff) } else { Color::WHITE },
        );
    }
    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        self.menus.ui_rows(ui, send, Command::Menu, &|ui, send| {
            let mut chosen = Mode::ALL.iter().position(|mode| *mode == self.mode).unwrap_or(1);
            if ui.dropdown("Pace", &mut chosen, &Mode::ALL.map(|mode| &mode.numbers().name)).changed() {
                send.push(Command::Mode(Mode::ALL[chosen]));
            }
        });
    }

    fn playtest(&self, bot: &mut Bot) {
        let is_over = self.menus.page == Page::End;
        bot.won(is_over && self.run.ends == Some(Ending::Home));
        bot.lost(is_over && self.run.ends == Some(Ending::Down));
        bot.score(self.run.metres);
        bot.value("gems", self.run.gems);
        if let Some(runner) = self.runner() {
            bot.player(runner, &self.world);
        }
        bot.plan(|bot| if pilot::jumps(self) { bot.press("jump") } else { bot.wait() });
    }
}
