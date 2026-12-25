//! The game: what it knows, what changes it, and one step of it. The rules are in `rules.rs`, rooms in `house.rs`, what
//! one sees and hears of a turn in `show.rs`, and the pages in `pages.rs`.
use super::house;
use super::level::{self, Level};
use super::rules::{At, Moved, Now, Plan, Way, Who};
use super::show::Shown;
use super::solve::{self, Answer};
use crate::kit::grid::{self, OnGrid, Wish};
use crate::kit::hud::Hud;
use crate::kit::menus::{self, Menus, Outcome, Page};
use crate::kit::queue::Queue;
use agentengine_game::prelude::*;

/// Numbers that a person may want to change: how strict the game is, and how fast.
#[derive(Clone, Debug, Reflect)]
pub struct Tune {
    /// Ticks from one cell to the next: for a step, for whatever slides, and for a step back.
    #[reflect(min = 2, max = 60)]
    pub step: u32,
    #[reflect(min = 2, max = 60)]
    pub slide: u32,
    #[reflect(min = 2, max = 60)]
    pub back: u32,
    /// How high the robot hops, in metres.
    #[reflect(min = 0, max = 2)]
    pub hop: f32,
    /// Ticks until a held key takes back one step after the other.
    pub back_wait: u32,
    /// How the player wants it. The first one is easy.
    pub ease: Vec<Ease>,
}
#[derive(Clone, Debug, Reflect)]
pub struct Ease {
    pub name: String,
    pub about: String,
    /// More steps in the battery, in percent.
    pub power: u32,
    /// So many steps more than needed still give three stars, and two, in percent.
    pub three: u32,
    pub two: u32,
    /// How often one can ask for a hint in a level.
    pub hints: u32,
}
pub static TUNE: Tuning<Tune> = Tuning::new("assets/tune.toml", include_str!("../assets/tune.toml"));

#[derive(Clone, Reflect)]
pub struct State {
    pub world: World,
    pub menus: Menus,
    pub hud: Hud,
    /// The file of the level, without its ending. The scene behind the title is `title`.
    pub level: String,
    pub plan: Plan,
    pub now: Now,
    /// How everything was before each turn.
    pub before: Vec<Now>,
    pub steps: u32,
    /// What is still to be seen of the last turn, while the rules are done with it.
    pub queue: Queue<Shown>,
    /// The next steps to a solution, as cells and the way out of the last one.
    pub hint: Vec<(u8, Way)>,
    pub hints: u32,
    /// The steps to where the player has clicked.
    pub walk: Vec<Way>,
    /// Where nothing gave way while the key is held.
    pub against: Option<Way>,
    /// For so many ticks the key to take back has been held.
    pub held: u32,
    /// The place of `Tune::ease`.
    pub ease: usize,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// What the keys say in this tick. Held, it goes on step by step.
    Move(Wish),
    /// One step at once, for a script: `send {go: right}`.
    Go(Way),
    /// Walk to a cell, or push what is beside the robot. That is a click.
    To(At),
    /// Take a step back, and with the key held one after the other.
    Undo,
    Again,
    /// Show the next steps to a solution.
    Hint,
    /// Enough of the dance: the result, please.
    Hurry,
    Ease(usize),
    Menu(menus::Command),
}

impl Game for State {
    const NAME: &str = "puzzle";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Tidy Up".into();
        settings.tables.push(&TUNE);
        grid::keys(&mut settings.bindings);
        settings.bindings.action("again", ["r", "pad north"]).label("again", "Begin again");
        settings.bindings.action("hint", ["h", "pad east"]).label("hint", "Hint");
        menus::settings(settings);
    }
    fn types(types: &mut Types) {
        crate::kit::types(types);
        level::types(types);
        super::show::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let level = start.scene.take();
        let mut menus = Menus { levels: level::list(&start.world()), ..Menus::default() };
        if let Some(level) = &level {
            start.scene = Some(level::level(&start.world(), level)?.title);
            menus = Menus { levels: menus.levels, ..Menus::new(start) };
            start.scene = None;
        } else {
            menus.transition.reveal();
        }
        let mut state = Self {
            world: start.world(),
            menus,
            hud: Hud::default(),
            level: String::new(),
            plan: Plan::default(),
            now: Now::default(),
            before: Vec::new(),
            steps: 0,
            queue: Queue::default(),
            hint: Vec::new(),
            hints: 0,
            walk: Vec::new(),
            against: None,
            held: 0,
            ease: start.kept("ease").unwrap_or(1),
        };
        state.enter(start, level.as_deref().unwrap_or("title"))?;
        Ok(state)
    }

    fn step(&mut self, step: &mut Step<Command>) {
        let mut holds = false;
        for command in step.commands {
            match command {
                Command::Menu(command) => {
                    self.menus.obey(command, step);
                    // Levels are short here, so one is not kept waiting.
                    self.menus.transition.hold = self.menus.transition.hold.min(0.55);
                }
                Command::Ease(ease) => {
                    self.ease = (*ease).min(TUNE.ease.len() - 1);
                    step.keep("ease", self.ease);
                }
                Command::Hurry if self.menus.ends.is_some() => self.menus.ends = Some(0.),
                _ if self.menus.is_paused() || self.menus.is_over() => {}
                Command::Move(wish) => {
                    self.walk.clear();
                    wish.give(&mut self.world);
                }
                Command::To(at) => self.walk = solve::walk(&self.plan, &self.now, *at),
                Command::Go(way) => self.walk.push(*way),
                Command::Undo => {
                    holds = true;
                    self.held += 1;
                    let more = self.held.checked_sub(TUNE.back_wait);
                    if self.held == 1 || more.is_some_and(|more| more.is_multiple_of(TUNE.back)) {
                        self.back(step);
                    }
                }
                Command::Again if !self.before.is_empty() && self.steps > 0 => {
                    // It can be taken back too.
                    let first = self.before[self.before.len() - self.steps as usize].clone();
                    self.before.push(std::mem::replace(&mut self.now, first));
                    self.walk.clear();
                    self.arrange(step);
                    self.steps = 0;
                    step.sound("page", ());
                }
                Command::Again => {}
                Command::Hint => self.think(step),
                Command::Hurry => self.hurry(step),
            }
        }
        if !holds {
            self.held = 0;
        }
        if !step.commands.iter().any(|command| matches!(command, Command::Move(_))) {
            self.against = None;
        }
        if self.menus.step(&mut self.world, step) {
            let playing = self.menus.playing.clone();
            let level = level::all(&self.world).into_iter().find(|(_, level)| level.title == playing);
            let level = level.map_or_else(|| "title".into(), |(name, _)| name);
            if let Err(fault) = self.enter(&step.start(0, None), &level) {
                step.fault(fault);
            }
            // Nothing flies from its place in the old room to that in the new one.
            self.world.all::<Transform>().for_each(|(entity, _)| step.cut(entity));
        }
        if self.menus.is_paused() && self.menus.page != Page::End && !self.menus.playing.is_empty() {
            return;
        }
        self.hud.step(step.seconds);
        // `move/grid` tells what the player wants and when, and moves the pictures. What a step does is the matter of
        // this game.
        for (_, way) in grid::wishes(&mut self.world, step) {
            self.go(step, Way::of(way));
        }
        let is_there = self.world.first::<OnGrid>().is_none_or(|(_, one)| !one.is_moving());
        if !self.walk.is_empty() && is_there {
            let way = self.walk.remove(0);
            self.go(step, way);
        }
        if self.menus.playing.is_empty() {
            self.demo(step);
        }
        grid::show(&mut self.world, step);
        self.show(step);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    fn preferences(&self) -> Preferences {
        self.menus.preferences()
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if !self.menus.controls(input, send, Command::Menu) {
            return;
        }
        // A new press. Whoever still holds the key of the last push sees the dance.
        if self.now.is_won(&self.plan)
            && ["enter", "space", "mouse left", "pad south"].into_iter().any(|key| input.pressed(key))
        {
            send.push(Command::Hurry);
        }
        send.extend(Wish::read(&self.world, input).map(Command::Move));
        if input.pressed("mouse left")
            && let Some(at) = input.ground(0.).and_then(|at| house::at(&self.plan, at))
        {
            send.push(Command::To(at));
        }
        send.extend(input.held("undo").then_some(Command::Undo));
        send.extend(input.pressed("again").then_some(Command::Again));
        send.extend(input.pressed("hint").then_some(Command::Hint));
    }
    fn mouse(&self) -> Mouse {
        Mouse::Visible
    }
    fn draw(&self, frame: &mut Frame) {
        self.fit(frame);
        if !self.menus.is_open() {
            self.draw_signs(frame);
            self.hud.draw(frame);
        }
    }
    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        self.pages(ui, send);
    }

    /// One level: the first one, or that of `agentengine playtest --scene hall-3`. The bots know the solver, so they
    /// play as well as their skill lets them, and find whatever else is wrong.
    fn playtest(&self, bot: &mut Bot) {
        bot.won(self.menus.is_over());
        bot.progress(self.now.at_home(&self.plan) as f64);
        bot.value("steps", self.steps);
        bot.score(if self.menus.is_over() { self.stars().into() } else { 0. });
        if self.menus.page == Page::Title {
            return bot.click("title/entries/play");
        }
        if self.menus.is_open() || self.now.is_won(&self.plan) {
            return;
        }
        bot.plan(|bot| match solve::solve(&self.plan, &self.now).0 {
            Answer::Way(way) => match way[0] {
                Way::Up => bot.push("up", 1.),
                Way::Right => bot.push("right", 1.),
                Way::Down => bot.push("up", -1.),
                Way::Left => bot.push("right", -1.),
            },
            _ => bot.press("undo"),
        });
    }
}

impl State {
    /// A level from its beginning, or the scene behind the title.
    fn enter(&mut self, start: &Start, level: &str) -> Result<()> {
        let more = if level == "title" { 0 } else { TUNE.ease[self.ease.min(TUNE.ease.len() - 1)].power };
        (self.world, self.plan, self.now) = house::build(start, level, more)?;
        self.menus.levels = level::list(&self.world);
        self.level = level.into();
        (self.before, self.steps, self.hint, self.hints) = (Vec::new(), 0, Vec::new(), 0);
        self.walk.clear();
        (self.queue, self.hud) = (Queue::default(), Hud::default());
        Ok(())
    }
    /// What the file of the level says.
    pub fn file(&self) -> Level {
        level::level(&self.world, &self.level).unwrap_or_default()
    }

    /// A whole turn. The rules are done with it at once, and then it is shown.
    fn go(&mut self, step: &mut Step<Command>, way: Way) {
        self.queue.skip_all();
        self.show(step);
        let (old, mut seen) = (self.now.clone(), Vec::<Moved>::new());
        let goes = self.now.go(&self.plan, way, &mut seen);
        if !goes && self.against.replace(way) == Some(way) {
            return;
        }
        self.bump(way, &seen);
        if !goes {
            self.hear(step, "thud", (), 0.25, 1.);
            return;
        }
        self.against = None;
        self.steps += 1;
        self.hint.clear();
        self.turn(step, &old, &seen);
        self.before.push(old);
        if self.now.is_won(&self.plan) {
            self.queue.push(Shown::Won, 0.);
            self.cheer(step);
        }
    }

    /// Behind the title the robot tidies up by itself, and then everything goes back quickly.
    fn demo(&mut self, step: &mut Step<Command>) {
        let ticks = step.tick.0;
        if self.now.is_won(&self.plan) || self.held > 0 {
            self.held += 1;
            if self.held > 260 && ticks.is_multiple_of(5) {
                self.back(step);
                self.held *= u32::from(!self.before.is_empty());
            }
        } else if ticks.is_multiple_of(32) {
            let way = match self.file().demo.as_bytes().get(self.steps as usize) {
                Some(b'U') => Way::Up,
                Some(b'R') => Way::Right,
                Some(b'D') => Way::Down,
                Some(b'L') => Way::Left,
                _ => return,
            };
            self.go(step, way);
        }
    }

    fn back(&mut self, step: &mut Step<Command>) {
        let Some(old) = self.before.pop() else {
            if self.held == 1 {
                self.hear(step, "refuse", (), 0.4, 1.);
            }
            return;
        };
        self.now = old;
        // Behind a new beginning there are the steps before it.
        self.steps = match self.steps.checked_sub(1) {
            Some(steps) => steps,
            None => self.before.len() as u32,
        };
        self.hint.clear();
        self.walk.clear();
        self.arrange(step);
        self.hear(step, "card", (), 0.5, 0.9 + f64::from(self.steps % 5) * 0.04);
    }

    /// The way to the next push, or the advice to go back.
    fn think(&mut self, step: &mut Step<Command>) {
        if self.now.is_won(&self.plan) || !self.hint.is_empty() {
            return;
        }
        if self.hints >= self.strictness().hints {
            self.hud.say("", "No more hints in this level");
            step.sound("refuse", ());
            return;
        }
        match solve::solve(&self.plan, &self.now).0 {
            Answer::Way(way) => {
                self.hints += 1;
                let (mut now, mut seen) = (self.now.clone(), Vec::new());
                for way in way {
                    let robot = now.place(Who::Robot(0));
                    self.hint.push((robot, way));
                    seen.clear();
                    now.go(&self.plan, way, &mut seen);
                    if seen.iter().any(|one| matches!(one.who, Who::Thing(_))) {
                        break;
                    }
                }
                step.sound("notice", ());
            }
            _ => {
                self.hud.say("", "It cannot be solved from here. Take some steps back.");
                step.sound("refuse", ());
            }
        }
    }

    pub fn strictness(&self) -> &'static Ease {
        &TUNE.get().ease[self.ease.min(TUNE.ease.len() - 1)]
    }
    /// The fewest steps that are possible, and so many percent more.
    pub fn within(&self, percent: u32) -> u32 {
        self.file().best * (100 + percent) / 100
    }
    /// Three stars for the fewest steps, or a few more.
    pub fn stars(&self) -> u32 {
        let strict = self.strictness();
        1 + u32::from(self.steps <= self.within(strict.two)) + u32::from(self.steps <= self.within(strict.three))
    }
    pub fn is_last(&self) -> bool {
        level::all(&self.world).last().is_some_and(|(name, _)| *name == self.level)
    }
    pub fn win(&mut self, step: &mut Step<Command>) {
        let (best, steps, three) = (self.file().best, self.steps, self.within(self.strictness().three));
        let mut outcome = Outcome::new().stars(self.stars()).text(if steps <= best {
            format!("{steps} steps. Nobody can do it with fewer.")
        } else if steps <= three {
            format!("{steps} steps. {best} are possible.")
        } else {
            format!("{steps} steps. For three stars it takes {three} or fewer.")
        });
        if self.is_last() {
            outcome.title = "The house is tidy".into();
            outcome.text = "Everything has its place, and the dog has slept through all of it.".into();
        }
        self.menus.win(step, outcome);
        // The dance was long enough.
        self.menus.ends = Some(0.);
    }
}
