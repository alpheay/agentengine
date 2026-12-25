//! The pages around a game: the title over a living scene, levels, saved games, settings, credits, the pause, and what
//! comes when a level is won or lost. One value of the state, and all texts in `assets/menus.toml`.
use super::saves::{self, Progress, Reached, Record, Saves, light};
use super::transition::{Cover, Transition};
use agentengine_game::canvas::{Align as Side, Canvas, Image};
use agentengine_game::fonts;
use agentengine_game::math::real;
use agentengine_game::prelude::*;
use agentengine_game::ui::{Align, Icon, Justify, Length, Tone};

/// All texts and levels, and how it looks.
pub static TABLE: Tuning<Table> =
    Tuning::new("assets/menus.toml", include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/menus.toml")));
pub static CALM: Tuning<Theme> =
    Tuning::new("assets/ui/calm.toml", include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/ui/calm.toml")));
pub static PLAYFUL: Tuning<Theme> =
    Tuning::new("assets/ui/playful.toml", include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/ui/playful.toml")));
pub static DARK: Tuning<Theme> =
    Tuning::new("assets/ui/dark.toml", include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/ui/dark.toml")));
/// Who made the files of others. `agentengine add` writes it, because the sounds of these pages are of others too.
const CREDITS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/CREDITS.md"));

/// Under this name the player keeps which saved game is being loaded: the state is another one afterwards.
const LOADING: &str = "menus.loading";
/// After so many seconds without a save there is a question before the level begins again.
const LITTLE: f64 = 5.;
/// Seconds between the end of a level and its page, so that the last moment is seen.
const LAST: f64 = 0.9;
/// When the first line of a result begins to count, how much later the next one does, and for how long each counts.
const FIRST: f64 = 0.45;
const EVERY: f64 = 0.35;
const COUNT: f64 = 0.6;

/// How the pages look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Style {
    #[default]
    Calm,
    Playful,
    Dark,
    /// Whatever `settings.theme` says.
    Game,
}

impl Style {
    fn theme(self) -> Option<&'static Tuning<Theme>> {
        match self {
            Self::Calm => Some(&CALM),
            Self::Playful => Some(&PLAYFUL),
            Self::Dark => Some(&DARK),
            Self::Game => None,
        }
    }
}

/// What `assets/menus.toml` has. Its comments say what everything does.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Table {
    pub style: Style,
    pub title: String,
    pub subtitle: String,
    #[reflect(min = -0.35, max = 0.35)]
    pub aside: f32,
    pub scene: String,
    pub turn: f32,
    pub music: String,
    #[reflect(min = 0, max = 30)]
    pub places: u32,
    pub autosave: bool,
    pub saved: Sign,
    #[reflect(min = -0.35, max = 0.35)]
    pub end_aside: f32,
    pub all_open: bool,
    pub levels_at_hand: bool,
    pub counted: bool,
    pub pauses: bool,
    pub settings: Vec<Preference>,
    pub cover: Option<Color>,
    pub tips: Vec<String>,
    pub levels: Vec<Level>,
    pub entries: Vec<Mode>,
    pub hidden: Vec<String>,
    pub credits: Vec<Credit>,
    pub words: Words,
}
impl Default for Table {
    fn default() -> Self {
        Self {
            style: Style::Calm,
            title: String::new(),
            subtitle: String::new(),
            aside: 0.,
            scene: String::new(),
            turn: 3.,
            music: String::new(),
            places: 4,
            autosave: true,
            saved: Sign::default(),
            end_aside: 0.,
            all_open: false,
            levels_at_hand: false,
            counted: true,
            pauses: true,
            settings: Preference::ALL.to_vec(),
            cover: None,
            tips: Vec::new(),
            levels: Vec::new(),
            entries: Vec::new(),
            hidden: Vec::new(),
            credits: Vec::new(),
            words: Words::default(),
        }
    }
}

/// Where "Saved" is told.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Sign {
    pub place: Anchor,
    /// So many pixels farther inside of the window.
    pub offset: Vec2,
}
impl Default for Sign {
    fn default() -> Self {
        Self { place: Anchor::BottomRight, offset: Vec2::ZERO }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Level {
    /// Of `assets/scenes`. Without one the game makes the world of this level itself, when `step` returns `true`.
    pub scene: String,
    pub name: String,
    /// While it loads, in place of the `tips`.
    pub tip: String,
    /// For the page with the levels, such as `sprites/levels/cellar.webp`, twice as wide as high.
    pub picture: String,
}

impl Level {
    /// By this it is known to the commands, the progress of the player and `Menus::playing`: the scene, or else the name.
    pub fn key(&self) -> &str {
        if self.scene.is_empty() { &self.name } else { &self.scene }
    }
}

/// An entry of the game's own on the title, such as a time trial or a game for two.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Mode {
    /// What `Command::Entry` and `Menus::mode` say.
    pub name: String,
    pub label: String,
    /// Small, below the label.
    pub more: String,
    /// The scene of the level that begins with it, or its name if it has none. Without one the game does what it wants.
    pub level: String,
}

/// People and what they did.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Credit {
    pub what: String,
    pub who: Vec<String>,
}

macro_rules! words {
    ($($name:ident)+) => {
        /// The texts of the pages, as `[words]` in `assets/menus.toml`. `{n}` and `{time}` are filled in.
        #[derive(Clone, Debug, Default, PartialEq, Reflect)]
        #[reflect(default)]
        pub struct Words {
            $(pub $name: String,)+
            /// Those of the page with the saved games.
            pub saves: saves::Words,
        }
    };
}
words! {
    play fresh resume levels load save settings credits quit back pause again leave
    won lost done next retry time score best star
    game keys volume music sounds speech interface rumble shake smoothing full
    locked pieces
    again_title again_text leave_title leave_text leave_level quit_title yes no broken_title broken_text okay
}

impl Words {
    fn of(&self, what: Preference) -> &str {
        match what {
            Preference::Volume => &self.volume,
            Preference::Music => &self.music,
            Preference::Sounds => &self.sounds,
            Preference::Speech => &self.speech,
            Preference::Interface => &self.interface,
            Preference::Rumble => &self.rumble,
            Preference::Shake => &self.shake,
            Preference::Smoothing => &self.smoothing,
            Preference::Full => &self.full,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Page {
    /// None: the player plays.
    Game,
    #[default]
    Title,
    Levels,
    Save,
    Load,
    Settings,
    Credits,
    Pause,
    /// The level is over, one way or the other.
    End,
}

/// What the pages send. An agent and a test can send the same.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Command {
    Open(Page),
    /// To the page before, and from the pause into the game.
    Back,
    /// Begin a level by its scene, or by its name if it has none.
    Play(String),
    /// An entry of the game's own on the title, by its name.
    Entry(String),
    /// The same level from its beginning.
    Again,
    /// The same from where it was saved the last time, if that was after its beginning.
    Retry,
    /// The level after this one.
    Next,
    /// Leave the level.
    Title,
    Quit,
    /// Open a question.
    Ask(Question),
    Yes,
    No,
    /// Another part of the settings.
    Tab(usize),
    Saves(saves::Command),
    /// Show the whole result at once.
    Skip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Question {
    Again,
    Leave,
    Quit,
    /// No question: a saved game could not be loaded.
    Broken,
}

/// What happens as soon as nobody can see the picture.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Goes {
    Level(String),
    Title,
    Load(String),
}

/// The pages of a game. Keep it in the state as `menus`.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Menus {
    pub page: Page,
    /// Where `Back` leads.
    pub below: Vec<Page>,
    /// The page that was left with it, whose entry has the focus then.
    pub came: Page,
    pub asks: Option<Question>,
    /// Seconds since the page has opened.
    pub time: f64,
    pub tab: usize,
    /// The scene of the level that is played, or its name if it has none. Empty behind the title.
    pub playing: String,
    /// Seconds that the player has needed for this level so far.
    pub played: f64,
    /// `saves.played` at its beginning.
    pub began: f64,
    pub saves: Saves,
    /// How the level has ended, and after how many seconds the page about it comes.
    pub outcome: Option<Outcome>,
    pub ends: Option<f64>,
    pub goes: Option<Goes>,
    pub transition: Transition,
    /// The saved game that is loaded in this moment.
    pub loading: String,
    /// The first moments of a level, until it is saved for the first time.
    pub fresh: bool,
    /// How the camera behind the title stood, if it is one that stands still.
    pub eye: Option<Transform>,
    pub eye2: Option<Transform2>,
    pub turns: bool,

    /// In place of what `assets/menus.toml` has, for a game that makes its levels itself.
    pub levels: Vec<Level>,
    pub title: String,
    pub style: Option<Style>,

    /// The entry of the game's own by which the level was begun. Empty after `play`.
    #[reflect(added)]
    pub mode: String,
    /// The `title` of the settings, for pages without one.
    #[reflect(added)]
    pub named: String,
}

impl Default for Menus {
    fn default() -> Self {
        Self {
            page: Page::Title,
            below: Vec::new(),
            asks: None,
            time: 0.,
            tab: 0,
            playing: String::new(),
            played: 0.,
            began: 0.,
            came: Page::Game,
            saves: unsaved(),
            outcome: None,
            ends: None,
            goes: None,
            transition: Transition { close: 0.35, hold: 0.1, open: 0.45, ..Transition::default() },
            loading: String::new(),
            fresh: false,
            eye: None,
            eye2: None,
            turns: false,
            levels: Vec::new(),
            title: String::new(),
            style: None,
            mode: String::new(),
            named: String::new(),
        }
    }
}

/// Nobody has played yet.
fn unsaved() -> Saves {
    Saves { places: TABLE.places, place: TABLE.saved.place, offset: TABLE.saved.offset, ..Saves::default() }
}

/// In `settings` of the game: the theme, the file with the texts, and the key for the pause, if the game has none.
pub fn settings(settings: &mut Settings) {
    settings.tables.push(&TABLE);
    if let Some(theme) = TABLE.style.theme() {
        settings.theme = Some(theme);
    }
    if !settings.bindings.actions().contains_key("pause") {
        settings.bindings.action("pause", ["escape", "p", "pad start"]).label("pause", "Pause");
    }
}

/// How a level has ended: `Outcome::new().count("Coins", 12).time(83.2).stars(2)`. Lines count up one after the other.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Outcome {
    pub end: End,
    /// In place of the usual one.
    pub title: String,
    pub text: String,
    pub rows: Vec<Row>,
    /// Out of three.
    pub stars: Option<u32>,
    /// What was better than ever before.
    pub record: Record,
    /// Small, below the stars.
    #[reflect(added)]
    pub earns: String,
    #[reflect(added)]
    pub next: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum End {
    Won,
    Lost,
    /// Neither, such as the third place in a race.
    #[default]
    Done,
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Row {
    pub name: String,
    pub value: f64,
    /// `12 of 20`.
    pub of: Option<f64>,
    pub kind: Kind,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Kind {
    #[default]
    Count,
    Time,
    Score,
}

impl Outcome {
    pub fn new() -> Self {
        Self::default()
    }
    /// Large letters in place of `You did it`.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }
    /// A line below the title.
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }
    pub fn count(mut self, name: impl Into<String>, value: impl Into<f64>) -> Self {
        self.rows.push(Row { name: name.into(), value: value.into(), ..Row::default() });
        self
    }
    /// So many of all.
    pub fn count_of(mut self, name: impl Into<String>, value: impl Into<f64>, of: impl Into<f64>) -> Self {
        self.rows.push(Row { name: name.into(), value: value.into(), of: Some(of.into()), ..Row::default() });
        self
    }
    /// The seconds that it took. The shortest ones are kept for the player.
    pub fn time(mut self, seconds: impl Into<f64>) -> Self {
        self.rows.push(Row { value: seconds.into(), kind: Kind::Time, ..Row::default() });
        self
    }
    /// Another time with a name of its own, such as that of the whole game: `.time_of("All levels", self.menus.saves.played)`.
    pub fn time_of(mut self, name: impl Into<String>, seconds: impl Into<f64>) -> Self {
        self.rows.push(Row { name: name.into(), value: seconds.into(), kind: Kind::Time, ..Row::default() });
        self
    }
    /// The highest one is kept for the player.
    pub fn score(mut self, points: impl Into<f64>) -> Self {
        self.rows.push(Row { value: points.into(), kind: Kind::Score, ..Row::default() });
        self
    }
    /// From 0 to 3. The most are kept for the player.
    pub fn stars(mut self, stars: u32) -> Self {
        self.stars = Some(stars.min(3));
        self
    }
    /// What earns the stars, as a line below them: "One for the end, one for all coins, one for less than a minute".
    pub fn earns(mut self, text: impl Into<String>) -> Self {
        self.earns = text.into();
        self
    }
    /// What the first button says, also after the last level: "To the ship". It sends `Command::Next`, which a game that
    /// has a camp or a map between its levels answers itself. Else it leads to the next level, or to the title.
    pub fn next(mut self, text: impl Into<String>) -> Self {
        self.next = text.into();
        self
    }

    fn value(&self, kind: Kind) -> Option<f64> {
        self.rows.iter().find(|row| row.kind == kind && row.name.is_empty()).map(|row| row.value)
    }
    /// How far the lines and the stars are at this time of the page, each from 0 to 1.
    fn row_at(&self, row: usize, time: f64) -> f64 {
        ((time - FIRST - EVERY * row as f64) / COUNT).clamp(0., 1.)
    }
    fn star_at(&self, star: u32, time: f64) -> f64 {
        let rows = FIRST + EVERY * self.rows.len() as f64 + if self.rows.is_empty() { 0. } else { COUNT * 0.5 };
        ((time - rows - 0.3 * f64::from(star)) / 0.32).clamp(0., 1.)
    }
    /// When the last line and the last star stand there.
    fn length(&self) -> f64 {
        let rows = FIRST + EVERY * self.rows.len() as f64;
        let stars = if self.rows.is_empty() { rows } else { rows + COUNT * 0.5 };
        let line = if self.rows.is_empty() { 0. } else { rows - EVERY + COUNT };
        let last = self.stars.filter(|stars| *stars > 0).map_or(0., |all| stars + 0.3 * f64::from(all - 1) + 0.32);
        line.max(last)
    }
}

impl Menus {
    /// Begins with the title, or in the level that was asked for with `run --scene cellar` or `Play::scene(1, "cellar")`.
    pub fn new(start: &Start) -> Self {
        let mut own = Self { named: start.title().to_owned(), ..Self::default() };
        match &start.scene {
            Some(scene) => {
                own.begin(scene);
                own.fresh = false;
            }
            None => own.transition.reveal(),
        }
        own
    }

    fn shown_title(&self) -> &str {
        [&self.title, &TABLE.title].into_iter().find(|title| !title.is_empty()).unwrap_or(&self.named)
    }

    /// The world stands still: a page is open, or the picture changes. A `step` that returns then pauses everything, also
    /// figures and pieces.
    pub fn is_paused(&self) -> bool {
        self.page != Page::Game || self.goes.is_some()
    }
    /// A page is open or a level loads, so the mouse is for that: `if self.menus.is_open() { Mouse::Visible } else
    /// { Mouse::Captured }`. Bars and other signs of the game would be in the way then.
    pub fn is_open(&self) -> bool {
        self.page != Page::Game || self.transition.is_covered()
    }
    /// The level has ended, and its page comes in a moment.
    pub fn is_over(&self) -> bool {
        self.ends.is_some() || self.page == Page::End
    }

    /// The levels in their order.
    pub fn all(&self) -> &[Level] {
        if self.levels.is_empty() { &TABLE.levels } else { &self.levels }
    }
    /// The one that is played.
    pub fn level(&self) -> Option<&Level> {
        self.all().iter().find(|level| level.key() == self.playing)
    }
    /// The one after it.
    pub fn next(&self) -> Option<&Level> {
        let at = self.all().iter().position(|level| level.key() == self.playing)?;
        self.all().get(at + 1)
    }

    /// The level is won. What was better than before is kept for the player, and the next level opens. Only the first
    /// call counts, so it can stand in each tick.
    pub fn win<C>(&mut self, step: &mut Step<C>, mut outcome: Outcome) {
        if self.is_over() || self.goes.is_some() {
            return;
        }
        let now = Reached {
            seconds: outcome.value(Kind::Time),
            score: outcome.value(Kind::Score),
            stars: outcome.stars.unwrap_or(0),
            ..Reached::default()
        };
        outcome.record = saves::won(step, &self.playing, &now);
        if let Some(next) = self.next() {
            saves::open(step, next.key());
        }
        self.end(step, End::Won, outcome);
    }
    /// The level is lost. The player can try again.
    pub fn lose<C>(&mut self, step: &mut Step<C>, outcome: Outcome) {
        self.end(step, End::Lost, outcome);
    }
    /// It is over, and neither won nor lost.
    pub fn finish<C>(&mut self, step: &mut Step<C>, outcome: Outcome) {
        self.end(step, End::Done, outcome);
    }
    fn end<C>(&mut self, step: &mut Step<C>, end: End, outcome: Outcome) {
        if self.is_over() || self.goes.is_some() {
            return;
        }
        step.log(json!({"level": self.playing.clone(), "end": format!("{end:?}").to_lowercase()}));
        let outcome = Outcome { end, ..outcome };
        self.outcome = Some(outcome);
        self.ends = Some(LAST);
    }

    fn open(&mut self, page: Page) {
        (self.came, self.page, self.time) = (self.page, page, 0.);
    }
    /// A level from its beginning, as soon as its world is there.
    fn begin(&mut self, scene: &str) {
        self.playing = scene.to_owned();
        self.open(Page::Game);
        self.below.clear();
        (self.played, self.outcome, self.ends, self.asks) = (0., None, None, None);
        (self.fresh, self.turns, self.eye, self.eye2) = (true, false, None, None);
        self.began = self.saves.played;
        self.saves.level = self.level().map_or_else(|| scene.to_owned(), |level| level.name.clone());
    }

    /// Do what a page has sent.
    pub fn obey<C>(&mut self, command: &Command, step: &mut Step<C>) {
        // The picture closes already.
        if self.goes.is_some() {
            return;
        }
        match command {
            Command::Open(Page::Game) => self.resume(step),
            Command::Open(Page::Pause) if self.page == Page::Game && self.ends.is_none() => {
                step.sound("open", ()).volume = 0.6;
                self.open(Page::Pause);
            }
            Command::Open(Page::Pause) => {}
            Command::Open(page) => {
                if self.page != *page {
                    self.tab = 0;
                    self.below.push(self.page);
                    self.open(*page);
                }
            }
            Command::Back => match self.below.pop() {
                Some(page) => {
                    step.sound("back", ()).volume = 0.7;
                    self.open(page);
                    // The result has counted already.
                    if let Some(outcome) = self.outcome.as_ref().filter(|_| page == Page::End) {
                        self.time = outcome.length();
                    }
                }
                None if self.page == Page::Pause => self.resume(step),
                None => {}
            },
            Command::Play(scene) => {
                self.mode.clear();
                self.leave(step, Goes::Level(scene.clone()));
            }
            Command::Entry(name) => {
                self.mode.clone_from(name);
                let level = TABLE.entries.iter().find(|entry| entry.name == *name).map(|entry| entry.level.clone());
                if let Some(level) = level.filter(|level| !level.is_empty()) {
                    self.leave(step, Goes::Level(level));
                }
            }
            Command::Again => self.leave(step, Goes::Level(self.playing.clone())),
            Command::Retry if self.saves.saved > self.began => {
                self.leave(step, Goes::Load(self.saves.last.clone()));
            }
            Command::Retry => self.leave(step, Goes::Level(self.playing.clone())),
            Command::Next => match self.next().map(|level| level.key().to_owned()) {
                Some(scene) => self.leave(step, Goes::Level(scene)),
                None => self.leave(step, Goes::Title),
            },
            Command::Title => self.leave(step, Goes::Title),
            Command::Quit => step.quit(),
            Command::Ask(question) => self.asks = Some(*question),
            Command::No => self.asks = None,
            Command::Yes => match self.asks.take() {
                Some(Question::Again) => self.obey(&Command::Again, step),
                Some(Question::Leave) => self.obey(&Command::Title, step),
                Some(Question::Quit) => step.quit(),
                Some(Question::Broken) | None => {}
            },
            Command::Tab(tab) => self.tab = *tab,
            Command::Saves(command) => {
                if let Some(name) = self.saves.obey(command, step) {
                    self.leave(step, Goes::Load(name));
                }
            }
            Command::Skip => {
                if let Some(outcome) = &self.outcome {
                    self.time = self.time.max(outcome.length());
                }
            }
        }
    }

    fn resume<C>(&mut self, step: &mut Step<C>) {
        if self.playing.is_empty() || matches!(self.page, Page::End | Page::Game) {
            return;
        }
        step.sound("close", ()).volume = 0.6;
        self.below.clear();
        self.asks = None;
        self.open(Page::Game);
    }

    /// Cover the picture, and then go there.
    fn leave<C>(&mut self, step: &mut Step<C>, goes: Goes) {
        if goes != Goes::Title {
            step.sound("start", ());
        }
        self.asks = None;
        let level = matches!(goes, Goes::Level(_));
        // Long enough to read the name.
        self.transition.hold = if level { 0.9 } else { 0.15 };
        self.goes = Some(goes);
        self.transition.start();
    }

    /// Once in each tick, after the commands. `true` when the world is another one now: a level from its beginning, or
    /// the scene behind the title. Then the game sets back whatever else it has, such as its physics and its points.
    pub fn step<C>(&mut self, world: &mut World, step: &mut Step<C>) -> bool {
        self.look_for_loaded(step);
        self.time += step.seconds;
        if let Some(style) = self.style.or(Some(TABLE.style)) {
            self.transition.cover = match style {
                Style::Playful => Cover::Circle,
                _ => Cover::Fade,
            };
            (self.transition.color, self.transition.accent) = match style {
                Style::Calm => (CALM.colors.background, CALM.colors.accent),
                Style::Playful => (PLAYFUL.colors.background, PLAYFUL.colors.accent),
                Style::Dark => (DARK.colors.background, DARK.colors.accent),
                Style::Game => (Color::hex(0x0b0e14ff), Color::hex(0xffb13dff)),
            };
            self.transition.color = TABLE.cover.unwrap_or(self.transition.color);
        }
        // The names of the levels can come after `Menus::new`.
        if let Some(level) = self.level().filter(|level| level.name != self.saves.level) {
            self.saves.level = level.name.clone();
        }
        let mut other = false;
        if self.transition.step(step.seconds) {
            other = self.arrive(world, step);
        }
        self.sound_result(step);
        if self.playing.is_empty() {
            // The game may put its own scene there now, so the place of the camera counts from the next tick on.
            if !other {
                self.turn(world);
            }
            if !TABLE.music.is_empty() {
                step.music(&TABLE.music);
            }
        }
        if self.is_paused() {
            step.waits();
            // The scene behind the title lives, and somebody who has won goes on cheering.
            if !self.playing.is_empty() && self.page != Page::End {
                step.freeze(world, 2);
            }
            return other;
        }
        self.saves.step(step.seconds);
        if let Some(left) = &mut self.ends {
            *left -= step.seconds;
            if *left <= 0. {
                self.ends = None;
                self.below.clear();
                self.open(Page::End);
                let sound = match self.outcome.as_ref().map(|outcome| outcome.end) {
                    Some(End::Won) => "win",
                    Some(End::Lost) => "lose",
                    _ => "notice",
                };
                step.sound(sound, ());
            }
        } else {
            self.played += step.seconds;
        }
        if self.fresh && !self.transition.is_covered() {
            // Now everything stands at its place, and the picture is still nearly closed.
            self.fresh = false;
            if TABLE.autosave && TABLE.places > 0 {
                self.saves.checkpoint(step);
                self.saves.sign = 0.;
            }
        }
        other
    }

    /// Nobody sees the picture now.
    fn arrive<C>(&mut self, world: &mut World, step: &mut Step<C>) -> bool {
        match self.goes.take() {
            Some(Goes::Load(name)) => {
                step.keep(LOADING, name.clone());
                step.load(&name);
                self.loading = name;
                false
            }
            Some(Goes::Level(scene)) => {
                if self.playing.is_empty() {
                    self.saves = unsaved();
                }
                // One without a file is made by the game.
                let file = self.all().iter().find(|level| level.key() == scene).map_or(&scene, |level| &level.scene);
                if !load(world, step, file) {
                    return false;
                }
                self.begin(&scene);
                step.log(json!({"level": scene}));
                true
            }
            Some(Goes::Title) => {
                let scene =
                    if TABLE.scene.is_empty() { self.all().first().map(|level| level.scene.clone()) } else { None };
                load(world, step, &scene.unwrap_or_else(|| TABLE.scene.clone()));
                self.begin("");
                self.mode.clear();
                self.fresh = false;
                self.saves = unsaved();
                self.open(Page::Title);
                true
            }
            None => false,
        }
    }

    /// A saved game brings its own `menus`, as they were then. What the player has kept is not a part of it, and so tells
    /// that this state has just been loaded.
    fn look_for_loaded<C>(&mut self, step: &mut Step<C>) {
        if step.kept::<String>(LOADING).is_none() {
            return;
        }
        step.keep(LOADING, None::<String>);
        if self.loading.is_empty() {
            let (level, played, began) = (self.playing.clone(), self.played, self.began);
            self.begin(&level);
            (self.played, self.began, self.fresh, self.goes) = (played, began, false, None);
            (self.saves.sign, self.saves.asks) = (0., None);
            self.transition.hold = 0.15;
            self.transition.reveal();
        } else {
            // It is still this state.
            self.loading.clear();
            self.asks = Some(Question::Broken);
            step.sound("error", ());
        }
    }

    /// Whatever camera the scene has, behind the title it moves slowly.
    fn turn(&mut self, world: &mut World) {
        let turn = TABLE.turn;
        if !self.turns {
            self.turns = true;
            world.each::<&mut Rig>(|_, rig| {
                if matches!(rig.kind, RigKind::Still | RigKind::Free | RigKind::Side) {
                    return;
                }
                let far = rig.distance.unwrap_or(if rig.kind == RigKind::Orbit { 6. } else { 3.6 }).max(2.) * 1.35;
                (rig.kind, rig.spin, rig.change) = (RigKind::Orbit, turn, 0.);
                (rig.distance, rig.pitch) = (Some(far), Some(rig.pitch.unwrap_or(-10.).clamp(-24., -7.)));
                // The menu is on the left, so whoever stands there is on the right.
                (rig.side, rig.mouse, rig.stick, rig.wheel) = (Some(-far * 0.22), 0., 0., [1., 1.]);
            });
        }
        let (yaw, up) = (real::sin(self.time * 0.16), real::sin(self.time * 0.11 + 1.));
        // One that stands still looks around a little, from side to side.
        let still = world.first::<Camera>().map(|(entity, _)| entity).filter(|entity| !world.has::<Rig>(*entity));
        if let Some(place) = still.and_then(|entity| world.get_mut::<Transform>(entity)) {
            let base = *self.eye.get_or_insert(*place);
            let pivot = base.position + base.forward() * 9.;
            let round = Transform::default().turned(Vec3::UP, (yaw * f64::from(turn)) as f32).rotation;
            place.position = pivot + round * (base.position - pivot) + Vec3::UP * (up * 0.12);
            place.rotation = round * base.rotation;
        }
        let flat = world.first::<Camera2>().map(|(entity, camera)| (entity, camera.height));
        if let Some((entity, height)) = flat
            && let Some(place) = world.get_mut::<Transform2>(entity)
        {
            let base = *self.eye2.get_or_insert(*place);
            // Whoever wants none of it can let it follow somebody who runs on behind the title.
            if turn == 0. {
                return;
            }
            let way = Vec2::from_angle(0.) * yaw + Vec2::from_angle(std::f64::consts::FRAC_PI_2) * (up * 0.4);
            place.position = base.position + way * (f64::from(height) * 0.012 * f64::from(turn));
        }
    }

    /// The numbers of a result are heard while they run.
    fn sound_result<C>(&self, step: &mut Step<C>) {
        let Some(outcome) = self.outcome.as_ref().filter(|_| self.page == Page::End) else { return };
        let before = self.time - step.seconds;
        for i in 0..outcome.rows.len() {
            let part = outcome.row_at(i, self.time);
            if part > 0. && outcome.row_at(i, before) < 1. && step.tick.0.is_multiple_of(4) {
                let sound = step.sound("count", ());
                (sound.volume, sound.pitch) = (0.5, 1. + part as f32 * 0.6);
            }
        }
        for star in 0..outcome.stars.unwrap_or(0) {
            if outcome.star_at(star, self.time) > 0. && outcome.star_at(star, before) <= 0. {
                step.sound(&format!("star-{}", star + 1), ());
            }
        }
    }

    /// In `controls` of the game. `false`: the player does not play now, so the game reads no key.
    pub fn controls<C>(&self, input: &Controls, send: &mut Vec<C>, wrap: impl Fn(Command) -> C) -> bool {
        if self.is_paused() || self.is_over() {
            // The key that has opened the pause closes it too.
            if self.page == Page::Pause && self.asks.is_none() && self.time > 0. && input.pressed("pause") {
                send.push(wrap(Command::Open(Page::Game)));
            }
            return false;
        }
        if input.pressed("pause") || (TABLE.pauses && !input.focused()) {
            send.push(wrap(Command::Open(Page::Pause)));
            return false;
        }
        true
    }

    /// Music and sounds of the world are quieter behind the pause: `fn preferences(&self) -> Preferences
    /// { self.menus.preferences() }`.
    pub fn preferences(&self) -> Preferences {
        let quiet = if self.is_paused() && !self.playing.is_empty() { 0.45 } else { 1. };
        Preferences { music: quiet, ..Preferences::default() }
    }
}

/// The world of a scene, in place of the one before. `false`: there is none, and everything stays. Without a name the
/// game makes it.
fn load<C>(world: &mut World, step: &mut Step<C>, scene: &str) -> bool {
    if scene.is_empty() {
        return true;
    }
    let mut new = step.start(0, None).world();
    let done = step.load_scene(&mut new, scene);
    if done {
        *world = new;
        // Nothing flies from its place in the old scene to that in the new one, also not what the game puts into it.
        step.cut_all();
    }
    done
}

/// What the pages look like. All of it follows from the state and the theme.
#[derive(Clone, Copy)]
struct Look {
    /// Entries as large buttons in the middle, as a theme with pictures wants it. Otherwise letters on the left.
    middle: bool,
    capitals: bool,
}

impl Look {
    fn write(self, text: &str) -> String {
        if self.capitals { text.to_uppercase() } else { text.to_owned() }
    }
}

/// Draws the small picture of a level.
pub type Drawn<'a> = dyn Fn(&mut Canvas, Vec2, &Level) + 'a;
/// Something of the game below the levels.
pub type Below<'a> = dyn Fn(&mut Ui) + 'a;
/// Rows of the game's own in the settings, with what they send.
pub type Rows<'a, C> = dyn Fn(&mut Ui, &mut Vec<C>) + 'a;

/// An entry of the title or the pause.
struct Entry<'a> {
    name: &'a str,
    label: &'a str,
    /// Below the label.
    more: String,
    sends: Command,
}

impl Menus {
    /// At the end of `ui` of the game: `self.menus.ui(ui, send, Command::Menu)`.
    pub fn ui<C>(&self, ui: &mut Ui, send: &mut Vec<C>, wrap: impl Fn(Command) -> C) {
        self.pages(ui, send, wrap, None, None, None);
    }

    /// The same with something of the game below the levels, such as how hard it shall be:
    /// `self.menus.ui_below(ui, send, Command::Menu, &|ui| _ = ui.label("Hard"))`.
    pub fn ui_below<C>(&self, ui: &mut Ui, send: &mut Vec<C>, wrap: impl Fn(Command) -> C, below: &Below) {
        self.pages(ui, send, wrap, None, Some(below), None);
    }

    /// The same with small pictures of the levels that the game draws, such as the board of a puzzle, in place of files:
    /// `self.menus.ui_drawn(ui, send, Command::Menu, &|canvas, size, level| small(canvas, size, level.key()))`.
    pub fn ui_drawn<C>(&self, ui: &mut Ui, send: &mut Vec<C>, wrap: impl Fn(Command) -> C, draw: &Drawn) {
        self.pages(ui, send, wrap, Some(draw), None, None);
    }

    /// The same with rows of the game's own below those of the settings, such as how hard it is:
    /// `self.menus.ui_rows(ui, send, Command::Menu, &|ui, send| { .. })`. The game keeps what they change.
    pub fn ui_rows<C>(&self, ui: &mut Ui, send: &mut Vec<C>, wrap: impl Fn(Command) -> C, rows: &Rows<C>) {
        self.pages(ui, send, wrap, None, None, Some(rows));
    }

    /// With all that a game can bring. The others are short for this.
    pub fn pages<C>(
        &self,
        ui: &mut Ui,
        send: &mut Vec<C>,
        wrap: impl Fn(Command) -> C,
        draw: Option<&Drawn>,
        below: Option<&Below>,
        rows: Option<&Rows<C>>,
    ) {
        let style = self.style.unwrap_or(TABLE.style);
        if let Some(theme) = self.style.and_then(Style::theme)
            && ui.theme() != theme.get()
        {
            ui.set_theme(theme.get().clone());
        }
        let pictures = !ui.theme().pictures.image.is_empty();
        let look = Look { middle: style == Style::Playful || pictures, capitals: style == Style::Dark };
        let (mut out, mut own) = (Vec::new(), Vec::new());
        match self.page {
            Page::Game => self.saves.show_in(ui, &TABLE.words.saves),
            Page::Title => self.title_page(ui, look, &mut out),
            Page::Pause => self.pause_page(ui, look, &mut out),
            Page::Levels => self.levels_page(ui, look, draw, below, &mut out),
            Page::Save | Page::Load => self.saves_page(ui, look, &mut out),
            Page::Settings => {
                let mut more = |ui: &mut Ui| rows.iter().for_each(|rows| rows(ui, &mut own));
                self.settings_page(ui, look, &mut out, &mut more);
            }
            Page::Credits => self.credits_page(ui, look, &mut out),
            Page::End => self.end_page(ui, look, &mut out),
        }
        out.extend(self.question(ui));
        self.transition.cover(ui);
        self.loading_text(ui, look);
        send.extend(out.into_iter().map(wrap));
        send.append(&mut own);
    }

    fn title_page(&self, ui: &mut Ui, look: Look, out: &mut Vec<Command>) {
        let words = &TABLE.words;
        let newest = saves::newest(ui).filter(|_| TABLE.places > 0);
        let progress = Progress::of(ui);
        let entry = |name, label, sends| Entry { name, label, more: String::new(), sends };
        let mut entries = Vec::new();
        if let Some(saved) = &newest {
            let level = saved.about["level"].as_str().unwrap_or_default();
            entries.push(Entry {
                more: format!("{level} · {}", words.saves.ago(saved.ago)),
                ..entry("resume", &words.resume, Command::Saves(saves::Command::Load(saved.name.clone())))
            });
        }
        // The first level that is not won yet, and after the last one all from the beginning.
        let all = self.all();
        let first = all.iter().find(|level| !progress.is_won(level.key())).or(all.first());
        // Whoever has a saved game begins a new one.
        let first = if newest.is_some() { all.first() } else { first };
        if let Some(level) = first {
            entries.push(entry(
                "play",
                if newest.is_some() { &words.fresh } else { &words.play },
                Command::Play(level.key().into()),
            ));
        }
        for own in TABLE.entries.iter() {
            let sends = Command::Entry(own.name.clone());
            entries.push(Entry { more: own.more.clone(), ..entry(&own.name, &own.label, sends) });
        }
        if all.len() > 1 {
            entries.push(entry("levels", &words.levels, Command::Open(Page::Levels)));
        }
        if newest.is_some() {
            entries.push(entry("load", &words.load, Command::Open(Page::Load)));
        }
        entries.push(entry("settings", &words.settings, Command::Open(Page::Settings)));
        entries.push(entry("credits", &words.credits, Command::Open(Page::Credits)));
        entries.push(entry("quit", &words.quit, Command::Quit));
        entries.retain(|entry| !TABLE.hidden.iter().any(|name| name == entry.name));

        let title = self.shown_title();
        let (size, margin) = (ui.size(), ui.theme().space.margin);
        let low = size.y < 560.;
        let large = ui.theme().text.title * if low { 0.7 } else { 1. };
        let space = if low { 10. } else { 28. };
        let below = if TABLE.subtitle.is_empty() {
            0.
        } else if look.middle {
            44.
        } else {
            28.
        };
        if look.middle {
            // A long name gets smaller letters.
            let wide = size.x * (0.96 - 2. * TABLE.aside.abs());
            let letters = large.min(wide * 0.94 / (title.chars().count().max(1) as f32 * 0.55));
            let (aside, slide) = (size.x * TABLE.aside, 1. - smooth(self.time / 0.45));
            ui.anchor(Anchor::Center).offset(aside, slide * 26.).id("title").gap(0).align(Align::Center).column(|ui| {
                let (theme, time) = (ui.theme().clone(), self.time);
                ui.id(title)
                    .canvas(wide, letters * 1.5, |canvas, size| logo(canvas, size, title, letters, &theme, time));
                if below > 0. {
                    // The title has an edge. Small letters over a bright scene need a ground.
                    ui.padding_xy(14, 3).radius(14).background(Color::hex(0x0d111899)).row(|ui| {
                        ui.color(Color::WHITE).strong().label(&TABLE.subtitle);
                    });
                    ui.space(10.);
                }
                ui.space(space * 0.5);
                self.entry_list(ui, look, size.y - margin * 2. - letters * 1.5 - below - space, &entries, out);
            });
            return;
        }
        let wide = side(size) - margin * 2.;
        // A long name has two lines, and a long word smaller letters.
        let word = title.split(' ').map(|word| word.chars().count()).max().unwrap_or(1).max(1);
        let one = (wide / (title.chars().count().max(1) as f32 * 0.6)).min(large);
        // On one line, if it does not get small for that.
        let letters = if one > large * 0.62 { one } else { large.min(wide / (word as f32 * 0.6)) };
        let lines = (title.chars().count() as f32 * 0.5 * letters / wide).ceil().max(1.);
        self.side_page(ui, "title", 0.93, |ui| {
            ui.heading_font().strong().text_size(letters).paragraph(look.write(title));
            if below > 0. {
                ui.color(Tone::Muted).label(&TABLE.subtitle);
            }
            ui.space(space);
            self.entry_list(ui, look, size.y - margin * 2. - lines * letters * 1.3 - below - space, &entries, out);
        });
    }

    fn pause_page(&self, ui: &mut Ui, look: Look, out: &mut Vec<Command>) {
        let words = &TABLE.words;
        let entry = |name, label, sends| Entry { name, label, more: String::new(), sends };
        let mut entries = vec![entry("resume", &words.resume, Command::Open(Page::Game))];
        if TABLE.places > 0 {
            entries.push(entry("save", &words.save, Command::Open(Page::Save)));
            entries.push(entry("load", &words.load, Command::Open(Page::Load)));
        }
        if TABLE.levels_at_hand && self.all().len() > 1 {
            entries.push(entry("levels", &words.levels, Command::Open(Page::Levels)));
        }
        entries.push(entry("settings", &words.settings, Command::Open(Page::Settings)));
        let ask = |question, sends| if self.is_lost(question) { Command::Ask(question) } else { sends };
        entries.push(entry("again", &words.again, ask(Question::Again, Command::Again)));
        entries.push(entry("leave", &words.leave, ask(Question::Leave, Command::Title)));
        let (size, theme) = (ui.size(), ui.theme().clone());
        let time = words.saves.lasts(self.played);
        let more = format!("{} · {time}", self.saves.level);
        if look.middle {
            dim(ui, 0.8);
            let slide = 1. - smooth(self.time / 0.3);
            ui.anchor(Anchor::Center).offset(0., slide * 22. + 10.).id("pause").width(360.).gap(8).panel(|ui| {
                heading(ui, look, &words.pause);
                ui.text_align(Align::Center).caption(more);
                let room = size.y - theme.space.margin * 2. - theme.space.padding * 2. - 80.;
                self.entry_list(ui, look, room, &entries, out);
            });
        } else {
            dim(ui, 0.45);
            self.side_page(ui, "pause", 0.9, |ui| {
                let letters = theme.text.heading * 1.35;
                ui.text_size(letters).heading(look.write(&words.pause));
                ui.color(theme.colors.text.with_alpha(0.82)).caption(more);
                ui.space(14);
                self.entry_list(ui, look, size.y - theme.space.margin * 2. - letters * 1.3 - 44., &entries, out);
            });
        }
        if ui.back() {
            out.push(Command::Back);
        }
    }

    /// Letters on the left, on a ground that fades into the picture.
    fn side_page(&self, ui: &mut Ui, name: &str, strength: f64, add: impl FnOnce(&mut Ui)) {
        let (size, ground, margin) = (ui.size(), ui.theme().colors.background, ui.theme().space.margin);
        // A little beyond the window, so that no pixel of the picture is left at its edge.
        const OVER: f32 = 12.;
        let (wide, edge) = (side(size), f64::from(margin + OVER));
        let slide = 1. - smooth(self.time / 0.45);
        ui.anchor(Anchor::TopLeft).offset(f64::from(wide - margin), -edge).id("shade");
        ui.canvas(size.x * 0.34, size.y + OVER * 2., |canvas, size| {
            const PARTS: usize = 12;
            for i in 0..PARTS {
                let at = |i: usize| i as f32 / PARTS as f32;
                let color = |i: usize| ground.with_alpha(strength * (1. - smooth(f64::from(at(i)))));
                let (a, b) = (at(i) * size.x, at(i + 1) * size.x);
                let corners = [Vec2::new(a, 0.), Vec2::new(b, 0.), Vec2::new(b, size.y), Vec2::new(a, size.y)];
                canvas.draw_primitive(&corners, &[color(i), color(i + 1), color(i + 1), color(i)], &[], None);
            }
        });
        ui.anchor(Anchor::TopLeft).offset(-edge, -edge).id(name).width(wide + OVER).height(size.y + OVER * 2.);
        ui.background(ground.with_alpha(strength)).radius(0).padding(margin + OVER).justify(Justify::Center).gap(0);
        ui.column(|ui| ui.offset(slide * -34., 0.).gap(0).column(add));
    }

    /// Whether a question is needed before this.
    fn is_lost(&self, question: Question) -> bool {
        match question {
            Question::Again => self.played > LITTLE,
            _ if TABLE.places > 0 => self.saves.is_unsaved(),
            _ => self.played > LITTLE,
        }
    }

    /// The entries of the title and the pause, not higher than there is room.
    fn entry_list(&self, ui: &mut Ui, look: Look, room: f32, entries: &[Entry], out: &mut Vec<Command>) {
        let theme = ui.theme().clone();
        let more: f32 = entries.iter().map(|entry| if entry.more.is_empty() { 0. } else { 20. }).sum();
        let gap = if look.middle { 8. } else { 2. };
        let usual = theme.space.control * if look.middle { 1.12 } else { 1.2 };
        let high = ((room - more) / entries.len() as f32 - gap).min(usual).max(26.);
        // Back from another page the focus is where the player was.
        let came = entries.iter().position(|entry| entry.sends == Command::Open(self.came)).unwrap_or(0);
        let align = if look.middle { Align::Center } else { Align::Stretch };
        // What was used last is not what one wants first: whoever has left through the pause wants to go on in the next
        // one. It counts when the page appears, and after that the player moves the focus.
        ui.focus(&format!("entries/{}", entries[came].name));
        ui.id("entries").gap(gap).align(align).width(if look.middle { 300. } else { 360. }).column(|ui| {
            for (i, entry) in entries.iter().enumerate() {
                if i == came {
                    ui.autofocus();
                }
                ui.id(entry.name).height(high);
                let label = look.write(entry.label);
                let pressed = if look.middle {
                    ui.width(300.).text_size(theme.text.large.min(high * 0.46));
                    if i == 0 {
                        ui.primary();
                    }
                    ui.button(label)
                } else {
                    ui.text_size((theme.text.large + 3.).min(high * 0.52)).menu_item(label)
                };
                if pressed.clicked() {
                    out.push(entry.sends.clone());
                }
                if !entry.more.is_empty() {
                    if look.middle {
                        // Right on the picture, which can be bright or dark.
                        ui.padding_xy(12., 0.).background(Color::hex(0x10141dc8)).radius(9);
                    } else {
                        ui.padding_xy(21., 0.);
                    }
                    ui.height(19.).align(Align::Center).row(|ui| {
                        if look.middle {
                            ui.color(Color::WHITE);
                        }
                        ui.text_size(theme.text.caption + 1.).caption(&entry.more);
                    });
                }
            }
        });
    }

    /// A page with more on it: a heading, what is in it, and the way back.
    fn sheet(
        &self,
        ui: &mut Ui,
        look: Look,
        [name, heading]: [&str; 2],
        [narrow, wide]: [f32; 2],
        out: &mut Vec<Command>,
        add: impl FnOnce(&mut Ui, &mut Vec<Command>),
    ) {
        dim(ui, 0.8);
        let (size, margin) = (ui.size(), ui.theme().space.margin);
        let slide = 1. - smooth(self.time / 0.3);
        if look.middle {
            ui.anchor(Anchor::Center).offset(0., slide * 22.);
        } else {
            ui.anchor(Anchor::Left).offset(slide * -30., 0.);
        }
        // Room for a ribbon above the panel.
        let ribbon = if ui.theme().pictures.title.at[2] > 0. { 34. } else { 0. };
        let most = size.x - margin * 2.;
        ui.id(name).max_height(size.y - margin * 2. - ribbon * 2.);
        if narrow < wide {
            ui.min_width(narrow.min(most)).max_width(wide.min(most));
        } else {
            ui.width(wide.min(most));
        }
        ui.panel(|ui| {
            self::heading(ui, look, heading);
            add(ui, out);
            ui.space(2);
            ui.gap(0).row(|ui| {
                if ui.id("back").min_width(150).icon_before(Icon::Left).button(&TABLE.words.back).clicked() || ui.back()
                {
                    out.push(Command::Back);
                }
            });
        });
    }

    fn settings_page(&self, ui: &mut Ui, look: Look, out: &mut Vec<Command>, more: &mut dyn FnMut(&mut Ui)) {
        let words = &TABLE.words;
        // Wider only for the names of keys in a language with long words.
        self.sheet(ui, look, ["settings", &words.settings], [640., 800.], out, |ui, out| {
            let mut tab = self.tab;
            ui.tabs("part", &mut tab, &[&words.game, &words.keys]);
            if tab != self.tab {
                out.push(Command::Tab(tab));
            }
            ui.id("rows").scroll(|ui| {
                if tab == 1 {
                    ui.keys();
                    return;
                }
                for what in &TABLE.settings {
                    ui.id(format!("{what:?}").to_lowercase()).preference(words.of(*what), *what);
                }
                more(ui);
            });
        });
    }

    fn saves_page(&self, ui: &mut Ui, look: Look, out: &mut Vec<Command>) {
        let (saving, words) = (self.page == Page::Save, &TABLE.words);
        let heading = if saving { &words.save } else { &words.load };
        self.sheet(ui, look, ["saves", heading], [620.; 2], out, |ui, out| {
            let chosen = ui.id("places").scroll(|ui| {
                // The ring around the one with the focus needs room.
                ui.gap(4).padding(4).column(|ui| self.saves.page_in(ui, saving, &words.saves))
            });
            out.extend(chosen.map(Command::Saves));
        });
    }

    fn levels_page(
        &self,
        ui: &mut Ui,
        look: Look,
        draw: Option<&Drawn>,
        below: Option<&Below>,
        out: &mut Vec<Command>,
    ) {
        let words = &TABLE.words;
        let progress = Progress::of(ui);
        self.sheet(ui, look, ["levels", &words.levels], [760.; 2], out, |ui, out| {
            let columns = if ui.size().x < 800. { 2 } else { 3 };
            ui.id("all").scroll(|ui| {
                // The ring of the focus is around a card.
                ui.gap(12).padding(5).grid(columns, |ui| {
                    // Two rows of cards fit into 720 points.
                    let inside = if self.all().len() > columns { 10 } else { 14 };
                    let ground = ui.theme().colors.raised;
                    let [ink, soft, accent] = saves::inks(ui.theme(), ground);
                    for (i, level) in self.all().iter().enumerate() {
                        let open = i == 0 || TABLE.all_open || progress.is_open(level.key());
                        let reached = progress.levels.get(level.key()).cloned().unwrap_or_default();
                        ui.id(level.key()).disabled(!open).width(Length::Grow(1.)).padding_xy(16, inside);
                        let card = ui.clickable(&level.name, |ui| {
                            ui.width(Length::Grow(1.)).gap(3).column(|ui| {
                                if let Some(draw) = draw {
                                    ui.width(Length::Part(1.)).justify(Justify::Center).row(|ui| {
                                        ui.canvas(192., 96., |canvas, size| draw(canvas, size, level));
                                    });
                                } else if !level.picture.is_empty() {
                                    ui.width(Length::Part(1.)).height(96.).image(&Image::new(
                                        level.picture.as_str(),
                                        2,
                                        1,
                                    ));
                                }
                                ui.align(Align::Center).row(|ui| {
                                    ui.color(accent).text_size(34).heading((i + 1).to_string());
                                    ui.spacer();
                                    if open {
                                        stars_row(ui, reached.stars, 18., ground, ink);
                                    } else {
                                        ui.color(soft).icon(Icon::Lock);
                                    }
                                });
                                ui.color(ink).strong().label(&level.name);
                                ui.color(soft).caption(match (reached.seconds, reached.score) {
                                    _ if !open => words.locked.clone(),
                                    (Some(seconds), _) => clock(seconds),
                                    (None, Some(score)) => thousands(score.round()),
                                    // The stars say the rest. The line stays, so that all cards are equally high.
                                    _ => if reached.won > 0 { " " } else { "–" }.into(),
                                });
                            });
                        });
                        if card.clicked() {
                            out.push(Command::Play(level.key().into()));
                        }
                    }
                });
            });
            if let Some(below) = below {
                below(ui);
            }
        });
    }

    /// The names roll up over the scene, and begin again below.
    fn credits_page(&self, ui: &mut Ui, look: Look, out: &mut Vec<Command>) {
        const LINE: f32 = 27.;
        let words = &TABLE.words;
        let size = ui.size();
        // What it is, and how high it stands.
        enum Part {
            Room(f32),
            What(String),
            Who(String),
            Small(String),
        }
        let mut parts = vec![Part::What(self.shown_title().to_owned()), Part::Room(20.)];
        for credit in &TABLE.credits {
            parts.push(Part::Small(credit.what.clone()));
            parts.extend(credit.who.iter().map(|who| Part::Who(who.clone())));
            parts.push(Part::Room(26.));
        }
        let works = works(CREDITS);
        if !works.is_empty() {
            parts.push(Part::Small(words.pieces.clone()));
            for (who, what) in works {
                parts.push(Part::Room(8.));
                parts.push(Part::Who(who));
                parts.extend(lines(&what, ((size.x - 380.) / 7.) as usize).into_iter().map(Part::Small));
            }
        }
        let height = |part: &Part| match part {
            Part::Room(high) => *high,
            Part::What(_) => 58.,
            Part::Who(_) => LINE,
            Part::Small(_) => 21.,
        };
        let all: f32 = parts.iter().map(height).sum();
        let way = (self.time * 42.) % f64::from(all + size.y);
        let mut at = f64::from(size.y) * 0.62 - way;
        // The first time it begins in the picture, and after that below it.
        if self.time * 42. > f64::from(all) + f64::from(size.y) * 0.62 {
            at = f64::from(size.y)
                - ((self.time * 42. - f64::from(size.y) * 0.62 - f64::from(all)) % f64::from(all + size.y));
        }
        let wide = (size.x - 80.).min(860.);
        let (margin, scrim) = (f64::from(ui.theme().space.margin), ui.theme().colors.scrim);
        let [ink, ..] = saves::inks(ui.theme(), scrim);
        let soft = faint(ink, 0.88);
        ui.anchor(Anchor::TopLeft).offset(-margin, -margin).id("credits").width(size.x).height(size.y);
        ui.background(dimmed(scrim, 0.92)).radius(0).padding(0).column(|ui| {
            for (i, part) in parts.iter().enumerate() {
                let high = height(part);
                if at > 0. && at + f64::from(high) < f64::from(size.y) {
                    // Soft at the edges of the window.
                    let edge = at.min(f64::from(size.y - high) - at) / 80.;
                    let seen = smooth(edge);
                    let (ink, soft) = (faint(ink, seen), faint(soft, seen));
                    let large = ui.theme().text.large;
                    ui.anchor(Anchor::Top).offset(0., at).id(format!("line-{i}")).width(wide).text_align(Align::Center);
                    match part {
                        Part::Room(_) => ui.space(0),
                        Part::What(text) => ui.color(ink).text_size(40).heading(look.write(text)),
                        Part::Who(text) => ui.color(ink).text_size(large).strong().label(text),
                        Part::Small(text) => ui.color(soft).caption(text),
                    }
                }
                at += f64::from(high);
            }
            ui.anchor(Anchor::BottomLeft).offset(margin, margin).id("back").min_width(150).icon_before(Icon::Left);
            if ui.button(&words.back).clicked() || ui.back() {
                out.push(Command::Back);
            }
        });
    }

    fn end_page(&self, ui: &mut Ui, look: Look, out: &mut Vec<Command>) {
        let Some(outcome) = &self.outcome else { return };
        let words = &TABLE.words;
        dim(ui, 0.62 * smooth(self.time / 0.3));
        let (usual, tone) = match outcome.end {
            // The accent of a dark look is red, which is no colour for good news.
            End::Won => (&words.won, if look.capitals { Tone::Text } else { Tone::Accent }),
            End::Lost => (&words.lost, Tone::Bad),
            End::Done => (&words.done, Tone::Text),
        };
        let title = if outcome.title.is_empty() { usual } else { &outcome.title };
        let theme = ui.theme().clone();
        let small = ui.size().y < 560.;
        let slide = 1. - smooth(self.time / 0.35);
        if look.middle {
            let aside = ui.size().x * TABLE.end_aside;
            ui.anchor(Anchor::Center).offset(aside, slide * 40.);
        } else {
            // Beside whoever has won or lost.
            let right = f64::from(ui.size().x) * 0.04;
            ui.anchor(Anchor::Left).offset(slide * -40. + right, 0.);
        }
        ui.width(460.).id("end").gap(if small { 6. } else { 10. }).panel(|ui| {
            if theme.pictures.title.at[2] > 0. {
                heading(ui, look, title);
            } else {
                let size = theme.text.heading * if small { 1.2 } else { 1.5 };
                ui.text_align(Align::Center).color(tone).text_size(size).heading(look.write(title));
            }
            if !outcome.text.is_empty() {
                ui.text_align(Align::Center).color(Tone::Muted).paragraph(&outcome.text);
            }
            if let Some(stars) = outcome.stars {
                let side = if small { 50. } else { 74. };
                ui.align(Align::Center).column(|ui| {
                    let told = words.star.replace("{n}", &stars.to_string());
                    // A star that jumps up is larger for a moment.
                    ui.id(told).canvas(side * 3.6, side * 1.26, |canvas, size| {
                        for i in 0..3 {
                            let part = if i < stars { outcome.star_at(i, self.time) } else { 0. };
                            // The one in the middle is larger and higher.
                            let (radius, up) = if i == 1 { (0.5, 0.) } else { (0.42, 0.1) };
                            let center = Vec2::new(size.x * (0.5 + 0.33 * (i as f32 - 1.)), side * (0.61 + up));
                            star(canvas, center, side * radius, empty(theme.colors.text), 0.);
                            if part > 0. {
                                let turn = (1. - part) * 0.6;
                                star(
                                    canvas,
                                    center,
                                    side * radius * jump(part) as f32,
                                    gold(theme.colors.surface),
                                    turn,
                                );
                            }
                        }
                    });
                });
            }
            if !outcome.earns.is_empty() {
                ui.text_align(Align::Center).color(Tone::Muted).caption(&outcome.earns);
            }
            for (i, row) in outcome.rows.iter().enumerate() {
                let part = outcome.row_at(i, self.time);
                let (name, best) = match row.kind {
                    Kind::Time if !row.name.is_empty() => (&row.name, false),
                    Kind::Time => (&words.time, outcome.record.seconds),
                    Kind::Score => (&words.score, outcome.record.score),
                    Kind::Count => (&row.name, false),
                };
                let seen = ((part * 4.).min(1.) * 100.).round() / 100.;
                let color = theme.colors.text.with_alpha(f64::from(theme.colors.text.a) * seen);
                ui.id(format!("row-{i}")).height(if small { 26. } else { 32. }).align(Align::Center).row(|ui| {
                    ui.color(theme.colors.muted.with_alpha(seen)).label(name);
                    ui.spacer();
                    if best && part >= 1. {
                        ui.badge(&words.best);
                    }
                    ui.color(color).strong().text_size(theme.text.large).label(row.written(smooth(part)));
                });
            }
            ui.space(if small { 2 } else { 8 });
            self.end_buttons(ui, outcome, out);
        });
    }

    fn end_buttons(&self, ui: &mut Ui, outcome: &Outcome, out: &mut Vec<Command>) {
        let words = &TABLE.words;
        let next = self.next().is_some();
        let mut buttons: Vec<(&str, &String, Command)> = Vec::new();
        if outcome.end == End::Lost {
            buttons.push(("retry", &words.retry, Command::Retry));
        } else {
            if next || !outcome.next.is_empty() {
                let label = if outcome.next.is_empty() { &words.next } else { &outcome.next };
                buttons.push(("next", label, Command::Next));
            } else if TABLE.levels_at_hand && self.all().len() > 1 {
                buttons.push(("levels", &words.levels, Command::Open(Page::Levels)));
            }
            buttons.push(("again", &words.again, Command::Again));
        }
        buttons.push(("leave", &words.leave, Command::Title));
        ui.focus(&format!("buttons/{}", buttons[0].0));
        ui.id("buttons").column(|ui| {
            for (i, (name, label, sends)) in buttons.into_iter().enumerate() {
                if i == 0 {
                    ui.autofocus().primary();
                }
                if ui.id(name).button(label).clicked() {
                    // Whoever is in a hurry sees the result first, and does not leave by mistake.
                    let whole = self.time >= outcome.length() || outcome.rows.is_empty();
                    out.push(if whole { sends } else { Command::Skip });
                }
            }
        });
    }

    fn question(&self, ui: &mut Ui) -> Option<Command> {
        let words = &TABLE.words;
        let time = words.saves.lasts(self.saves.unsaved());
        let (title, text, yes) = match self.asks? {
            Question::Again => (&words.again_title, words.again_text.clone(), &words.again),
            Question::Leave if TABLE.places > 0 => {
                (&words.leave_title, words.leave_text.replace("{time}", &time), &words.yes)
            }
            Question::Leave => (&words.leave_title, words.leave_level.clone(), &words.yes),
            Question::Quit => (&words.quit_title, words.leave_text.replace("{time}", &time), &words.yes),
            Question::Broken => {
                let mut open = true;
                ui.id("question").modal(&words.broken_title, &mut open, |ui| {
                    ui.max_width(420).paragraph(&words.broken_text);
                    ui.space(6);
                    if ui.id("okay").autofocus().button(&words.okay).clicked() {
                        ui.close();
                    }
                });
                return (!open).then_some(Command::No);
            }
        };
        saves::ask(ui, title, &text, yes, &words.no).map(|yes| if yes { Command::Yes } else { Command::No })
    }

    /// The name of the level and a tip, while the picture is covered.
    fn loading_text(&self, ui: &mut Ui, look: Look) {
        let Transition { time, close, hold, open, .. } = self.transition;
        // Only a level is covered for so long.
        if time < 0. || hold < 0.5 {
            return;
        }
        let seen = if time < close {
            smooth((time / close - 0.7) / 0.3)
        } else {
            1. - smooth((time - close - hold) / (open * 0.3))
        };
        let key = if let Some(Goes::Level(key)) = &self.goes { key } else { &self.playing };
        let Some((at, level)) = self.all().iter().enumerate().find(|(_, level)| level.key() == key) else { return };
        if seen <= 0. {
            return;
        }
        let ground = self.transition.color;
        let [ink, soft, accent] = saves::inks(ui.theme(), ground).map(|color| faint(color, seen));
        // Nobody sees the same colour once more, and whoever measures how well a text can be read knows what is behind it.
        let behind = if (close..=close + hold).contains(&time) { ground } else { ground.with_alpha(0.) };
        ui.background(behind);
        let large = (ui.size().x / (level.name.chars().count().max(8) as f32 * 0.6)).min(58.);
        ui.anchor(Anchor::Center).id("loading").gap(6).align(Align::Center).column(|ui| {
            if self.all().len() > 1 && TABLE.counted {
                ui.color(accent).text_size(18).label(format!("{} / {}", at + 1, self.all().len()));
            }
            ui.color(ink).text_size(large).heading(look.write(&level.name));
            ui.space(8);
            ui.id("dots").canvas(60., 10., |canvas, size| {
                for i in 0..3 {
                    let beat = real::sin(time * 9. - f64::from(i) * 0.9) * 0.5 + 0.5;
                    let center = Vec2::new(size.x * (0.2 + 0.3 * i as f32), size.y * 0.5);
                    canvas.draw_circle(center, 2.2 + beat as f32 * 1.8, accent, true, -1., true);
                }
            });
        });
        let tips = &TABLE.tips;
        let tip = if level.tip.is_empty() {
            tips.get(self.saves.played as usize % tips.len().max(1))
        } else {
            Some(&level.tip)
        };
        if let Some(tip) = tip {
            let text = with_keys(ui, tip);
            let wide = (ui.size().x - 80.).min(720.);
            ui.anchor(Anchor::Bottom).id("tip").width(wide).background(behind).column(|ui| {
                ui.grow(1).text_align(Align::Center).color(soft).text_size(19).paragraph(text);
            });
        }
    }
}

impl Row {
    /// The value while it counts, `part` from 0 to 1.
    fn written(&self, part: f64) -> String {
        let value = self.value * part;
        match (self.kind, self.of) {
            (Kind::Time, _) => clock(value),
            (_, Some(of)) => format!("{} / {}", thousands(value.round()), thousands(of)),
            _ => thousands(value.round()),
        }
    }
}

/// `{jump}` becomes the key that the player has for it.
fn with_keys(ui: &Ui, text: &str) -> String {
    let grip = ui.grip();
    let parts = text.split(['{', '}']).enumerate().map(|(n, part)| match (n % 2, grip.first(part)) {
        (1, Some(source)) => grip.written(source),
        _ => part.to_owned(),
    });
    parts.collect()
}

/// `1:23.4`.
fn clock(seconds: f64) -> String {
    let tenths = (seconds.max(0.) * 10.).round() as u64;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

/// `12 450`.
fn thousands(value: f64) -> String {
    let digits = format!("{:.0}", value.abs());
    let mut out = String::from(if value < 0. { "-" } else { "" });
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('\u{202f}');
        }
        out.push(digit);
    }
    out
}

/// Who made the pieces, once each, with what they are: the lines of `CREDITS.md`.
fn works(text: &str) -> Vec<(String, String)> {
    let mut all: Vec<(String, Vec<&str>)> = Vec::new();
    for line in text.lines().filter(|line| line.starts_with("- ")) {
        let mut quoted = line.splitn(3, '"');
        let (_, Some(title), Some(rest)) = (quoted.next(), quoted.next(), quoted.next()) else { continue };
        let who = rest.trim_start().trim_start_matches("by ").split(", CC").next().unwrap_or(rest);
        match all.iter_mut().find(|(known, _)| known == who) {
            Some((_, titles)) if titles.contains(&title) => {}
            Some((_, titles)) => titles.push(title),
            None => all.push((who.to_owned(), vec![title])),
        }
    }
    all.into_iter().map(|(who, titles)| (who, titles.join(" · "))).collect()
}

/// From 0 to 1, slow at both ends.
fn smooth(part: f64) -> f64 {
    let part = part.clamp(0., 1.);
    part * part * (3. - 2. * part)
}
/// From 0 past 1 and back.
fn jump(part: f64) -> f64 {
    let left = part.clamp(0., 1.) - 1.;
    1. + left * left * (2.9 * left + 1.9)
}

/// Words to lines of about so many letters, with the dots of [`works`] between them.
fn lines(text: &str, letters: usize) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for part in text.split(" · ") {
        match all.last_mut() {
            Some(last) if last.chars().count() + part.chars().count() < letters.clamp(24, 96) => {
                last.push_str(" · ");
                last.push_str(part);
            }
            _ => all.push(part.to_owned()),
        }
    }
    all
}

/// How wide the ground of a page on the left is. It ends between two pixels of most windows, or a line would be seen
/// where its shade begins.
fn side(size: Vec2) -> f32 {
    (size.x * 0.42).max(size.x.min(420.)).div_euclid(4.) * 4.
}

/// The name of a page, on the ribbon of a theme that has one.
fn heading(ui: &mut Ui, look: Look, text: &str) {
    if ui.theme().pictures.title.at[2] > 0. {
        let up = f64::from(ui.theme().space.padding) + 20.;
        ui.anchor(Anchor::Top).offset(0., -up).banner(text);
        ui.space(10);
    } else {
        ui.heading(look.write(text));
    }
}

/// The name of the game in light letters with a thick dark edge. It falls into its place.
fn logo(canvas: &mut Canvas, size: Vec2, text: &str, letters: f32, theme: &Theme, time: f64) {
    let (text_color, ground) = (theme.colors.text, theme.colors.surface.with_alpha(1.));
    let (face, edge) =
        if light(text_color) > light(ground) { (text_color, ground) } else { (Color::WHITE, text_color) };
    let grown = jump((time / 0.5).min(1.));
    let sway = real::sin(time * 1.3) * 0.012;
    canvas.draw_set_transform(size * 0.5, sway, Vec2::splat(grown.max(0.01) as f32));
    let base = Vec2::new(size.x * -0.5, letters * 0.34);
    let line = (letters * 0.2) as i32;
    let mut write = |down: f32, outline: i32, color: Color| {
        let at = base + Vec2::new(0., down);
        let size_px = letters as u16;
        if outline > 0 {
            canvas.draw_string_outline(fonts::TITLE, at, text, Side::Center, size.x, size_px, outline as _, color);
        } else {
            canvas.draw_string(fonts::TITLE, at, text, Side::Center, size.x, size_px, color);
        }
    };
    write(letters * 0.09, line, edge);
    write(0., line, edge);
    write(0., (letters * 0.045) as i32, face);
    write(0., 0, face);
}

/// The colour of the scrim over everything.
fn dim(ui: &mut Ui, strength: f64) {
    let (size, scrim) = (ui.size(), ui.theme().colors.scrim);
    let color = dimmed(scrim, strength);
    ui.anchor(Anchor::Center).id("dim").canvas(size.x, size.y, |canvas, size| {
        canvas.draw_rect(Rect2::new(Vec2::ZERO, size), color, true, -1., false);
    });
}

fn dimmed(scrim: Color, strength: f64) -> Color {
    scrim.with_alpha((f64::from(scrim.a) * strength * 1.25).min(1.))
}

fn faint(color: Color, seen: f64) -> Color {
    color.with_alpha(f64::from(color.a) * seen)
}

/// A star that is not won, in the colour of the letters around it.
fn empty(ink: Color) -> Color {
    ink.with_alpha(0.2)
}
fn gold(ground: Color) -> Color {
    // On a light ground a pale yellow would vanish.
    Color::hex(if light(ground) > 0.5 { 0xe59a1bff } else { 0xffc94dff })
}

fn star(canvas: &mut Canvas, center: Vec2, radius: f32, color: Color, turn: f64) {
    let points: Vec<Vec2> = (0..10)
        .map(|i| {
            let far = if i % 2 == 0 { radius } else { radius * 0.5 };
            center + Vec2::from_angle((f64::from(i) * 0.1 - 0.25 + turn) * std::f64::consts::TAU) * f64::from(far)
        })
        .collect();
    canvas.draw_colored_polygon(&points, color, &[], None);
    // Round corners, and smooth edges.
    let mut rim = points.clone();
    rim.push(points[0]);
    rim.push(points[1]);
    canvas.draw_polyline(&rim, color, (radius * 0.14).max(1.5), true);
}

fn stars_row(ui: &mut Ui, stars: u32, side: f32, ground: Color, ink: Color) {
    ui.id("stars").canvas(side * 3.3, side, |canvas, size| {
        for i in 0..3 {
            let center = Vec2::new(size.x * (0.18 + 0.32 * i as f32), side * 0.54);
            let color = if i < stars { gold(ground) } else { empty(ink) };
            star(canvas, center, side * 0.4, color, 0.);
        }
    });
}
