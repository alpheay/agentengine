//! The state of the game, what changes it, and what follows on what: the title, a battle, and its result.
// ROAD {
// The lines that are marked with ROAD bring in the way from battle to battle of `road.rs`. Every one ends with that word,
// or stands between two such lines with a brace, so that `without-road.sh` can take them out.
// ROAD }
use super::files::{self, Field, Kind, LEVELS, LOOKS, Level, Until};
use super::rules::{Aim, Battle, Event, Goal, LANTERN, Piece, Side, add};
use super::show::{self, Leaves, Room, Sails, Show};
use super::{mind, why};
use crate::kit::ambience;
use crate::kit::grid::Cell;
use crate::kit::menus::{self, Menus, Outcome};
use agentengine_game::prelude::*;
use agentengine_game::reflect::closest;
use agentengine_game::{Bot, Cursors};

static THEME: Tuning<Theme> =
    Tuning::new("assets/ui/wood.toml", include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/ui/wood.toml")));
static CURSORS: Tuning<Cursors> =
    Tuning::new("assets/ui/cursors.toml", include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/ui/cursors.toml")));

/// Everything that a later tick depends on. Agents see it and set it by path.
#[derive(Clone, Reflect)]
pub struct State {
    pub world: World,
    pub random: Random,
    pub menus: Menus,
    pub page: Page,
    /// How hard it is: the number of a level in `assets/levels.toml`.
    pub hard: usize,
    /// Who stands on the side of the player, by the names of their kinds.
    pub team: Vec<String>,
    pub run: super::road::Run, // ROAD
    /// What the battle is made from, and how it stands by the rules.
    pub field: Field,
    pub battle: Battle,
    /// How far the player has seen it.
    pub show: Show,
    pub choice: Choice,
    /// Seconds since the battle began, for what is said then.
    pub talk: f64,
    /// What a click would do now.
    #[reflect(live)]
    pub sight: Sight,
    /// To take back: the round from its beginning, each walk since the last strike, and how many whole rounds can be.
    pub begun: Battle,
    pub walks: Vec<Battle>,
    pub rewinds: u32,
    /// How many of the hints are done.
    pub hint: usize,
    /// The player has turned the board once, so the page does not have to say how.
    pub turned: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Page {
    /// The board behind the title.
    #[default]
    Title,
    Battle,
    Road,  // ROAD
    Gifts, // ROAD
}

/// What is counted for the result.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Tally {
    /// Lanterns that were kept, and all that there were.
    pub kept: u32,
    pub lanterns: u32,
    /// Heroes who fell.
    pub fallen: u32,
    pub rounds: u32,
}
impl Tally {
    // ROAD {
    pub fn add(&mut self, more: &Self) {
        self.kept += more.kept;
        self.lanterns += more.lanterns;
        self.fallen += more.fallen;
        self.rounds += more.rounds;
    }
    // ROAD }
    pub fn outcome(&self, seconds: f64) -> Outcome {
        let share = f64::from(self.kept) / f64::from(self.lanterns.max(1));
        Outcome::new()
            .count_of("Lanterns kept", self.kept, self.lanterns)
            .count("Rounds", self.rounds)
            .time(seconds)
            .count("Heroes who fell", self.fallen)
            .stars(1 + u32::from(self.fallen == 0) + u32::from(share > 0.7))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Choice {
    pub cursor: Cell,
    /// Where the pointer was last. As long as it rests there, keys move the cursor.
    pub pointed: Option<Cell>,
    pub who: Option<usize>,
    /// Only strikes, no walks: to hit a friend or an empty cell.
    pub aims: bool,
    /// The question has been asked whether the round shall really end.
    pub sure: bool,
    /// Ticks for which the stick is held.
    pub held: u32,
    pub fast: bool,
    /// Until all of it is shown.
    pub hurry: bool,
    /// The player moves the cursor with keys, so the mouse does not, wherever it lies.
    pub keys: bool,
    /// What the pages leave of the picture.
    pub room: Room,
}
impl Choice {
    /// For another board. What the player holds and how large the window is stays.
    fn again(&self) -> Self {
        Self { keys: self.keys, room: self.room.clone(), pointed: self.pointed, fast: self.fast, ..Self::default() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub enum Act {
    #[default]
    Nothing,
    Choose(usize),
    Walk(Cell),
    Strike(Cell),
}

/// What the player has to know before a click.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Sight {
    pub act: Act,
    pub reach: Vec<Cell>,
    pub aims: Vec<Cell>,
    pub path: Vec<Cell>,
    pub hits: Vec<Cell>,
    /// What everybody has left right after it, and when the round is over.
    pub now: Vec<i32>,
    pub after: Vec<i32>,
    /// Who would stand somewhere else.
    pub moved: Vec<(usize, Cell)>,
    /// Who would fall into which cell, and who would bump into something there.
    pub falls: Vec<(usize, Cell)>,
    pub bumps: Vec<(usize, Cell)>,
    /// The cells that the chosen one can strike from where it stands or would stand then, whoever is there.
    pub range: Vec<Cell>,
    /// Under the cursor is one of the dead whom the chosen one cannot strike from here, but from these cells.
    pub from: Vec<Cell>,
    /// What a strike does and why, or why there is none.
    pub says: String,
    /// Where the dead would strike then, and who.
    pub danger: Vec<(usize, Cell)>,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Menu(menus::Command),
    /// The pointer is over this cell.
    Point(Cell),
    /// The cursor goes there: to the right and up in the picture.
    Stick {
        x: f32,
        y: f32,
    },
    Hero(usize),
    /// The next one who can still do something.
    Next,
    /// Do what `sight.act` says.
    Click,
    Aim,
    Back,
    Undo,
    End,
    /// Turn the camera by quarters.
    Turn(i32),
    Fast(bool),
    /// The cursor is moved with keys from now on, or with the mouse again.
    Keys(bool),
    /// So much of the picture is taken by the pages.
    Room(Room),
    /// How hard it is.
    Level(usize),
    // ROAD {
    /// To a stop.
    Go(String),
    /// A gift.
    Take(String),
    Today(u64),
    // ROAD }
}

impl Game for State {
    const NAME: &str = "tactics";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Small Lights".into();
        settings.quick_effects = true;
        settings.cursors = Some(&CURSORS);
        settings.tables.push(&LEVELS);
        settings.tables.push(&LOOKS);
        settings.tables.push(&super::road::ROAD); // ROAD
        let keys = &mut settings.bindings;
        keys.axis("right", ["a/d", "left/right", "pad left x", "pad left/pad right"]).label("right", "Left/Right");
        keys.axis("up", ["s/w", "down/up", "pad left y", "pad down/pad up"]).label("up", "Down/Up");
        keys.action("choose", ["mouse left", "space", "pad south"]).label("choose", "Choose, walk, strike");
        keys.action("cancel", ["mouse right", "backspace", "pad east"]).label("cancel", "Back");
        keys.action("aim", ["f", "pad west"]).label("aim", "Only aim");
        keys.action("next", ["tab", "pad right shoulder"]).label("next", "Next hero");
        keys.action("end", ["enter", "pad north"]).label("end", "End the round");
        keys.action("undo", ["z", "pad left shoulder"]).label("undo", "Take back");
        keys.action("fast", ["shift", "pad right trigger"]).label("fast", "Show it faster");
        keys.action("left", ["q", "pad left trigger"]).label("left", "Turn the board to the left");
        keys.action("turn", ["e", "pad select"]).label("turn", "Turn the board to the right");
        menus::settings(settings);
        settings.theme = Some(&THEME);
    }

    fn types(types: &mut Types) {
        types.add::<Leaves>().add::<Sails>();
        // `--scene ford` is that battle, for tests and agents.
        types
            .files::<Kind>("kinds")
            .files::<Field>("battles")
            .check_files("battles", files::check)
            .scenes_in("battles");
        types.files::<super::road::Gift>("gifts").check_files("gifts", super::road::check); // ROAD
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let mut own = Self {
            world: start.world(),
            random: start.random.clone(),
            menus: Menus::new(start),
            page: Page::Title,
            hard: start.kept::<usize>("level").unwrap_or(1).min(LEVELS.levels.len().saturating_sub(1)),
            team: Vec::new(),
            run: Default::default(), // ROAD
            field: Field::default(),
            battle: Battle::default(),
            show: Show::default(),
            choice: Choice::default(),
            talk: 0.,
            sight: Sight::default(),
            begun: Battle::default(),
            walks: Vec::new(),
            rewinds: 0,
            hint: 0,
            turned: start.kept::<bool>("turned").unwrap_or(false),
        };
        let field = start.scene.as_ref().and_then(|name| own.world.files::<Field>().get(name).cloned());
        match field {
            Some(field) => {
                own.menus.playing.clone_from(&field.name);
                own.take_field(field);
                own.is_on_road(start.scene.as_deref().unwrap_or_default()); // ROAD
                let (level, all) = (own.menus.playing.clone(), own.menus.all());
                if !all.iter().any(|one| one.key() == level) {
                    // A battle that no menu has can be started over too.
                    own.menus.levels = vec![menus::Level { name: level, ..Default::default() }];
                }
                own.open_battle(start)?;
            }
            None => own.begin(start)?,
        }
        Ok(own)
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            self.obey(command, step);
        }
        if self.menus.step(&mut self.world, step) {
            let start = step.start(self.random.bits(), None);
            self.begin(&start).unwrap_or_else(|fault| step.fault(fault));
        }
        ambience::step(&mut self.world, step);
        if self.page == Page::Title {
            show::pose(&mut self.world, self.menus.time);
        }
        if self.menus.is_paused() {
            return;
        }
        self.step_road(step); // ROAD
        self.talk += step.seconds;
        self.think_on();
        let Self { show, world, choice, .. } = self;
        show.step(world, step, choice.fast || choice.hurry, &choice.room);
        step.music(&self.field.music);
        let settled = !self.show.is_busy() && !self.menus.is_over();
        let settled = settled && !self.run.veil.is_running(); // ROAD
        if settled {
            self.choice.hurry = false;
            match self.battle.won {
                _ if self.page != Page::Battle => {}
                Some(won) => self.finish(won, step),
                None => self.keep_chosen(),
            }
            self.settle_road(step); // ROAD
        }
        let start = step.start(0, None);
        self.sight = self.look();
        let marks = self.marks();
        self.show.mark(&start, &mut self.world, marks);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        // ROAD {
        if self.run.today == 0 {
            // The clock of the computer is no part of a step, so it comes in as a command.
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
            send.push(Command::Today(now.map_or(1, |now| now.as_secs() / 86400)));
        }
        // ROAD }
        if !self.menus.controls(input, send, Command::Menu) {
            return;
        }
        let stick = input.vector("right", "up");
        if stick.length() > 0.4 || self.choice.held > 0 {
            send.push(Command::Stick { x: stick.x, y: stick.y });
        }
        // Whoever plays with keys leaves the mouse where it lies, and the board moves below it.
        let mouse = input.motion() != Vec2::ZERO || input.pressed("mouse left") || input.pressed("mouse right");
        let keys = stick.length() > 0.4 || input.pressed("next") || input.pressed("choose");
        let keys = !mouse && (keys || self.choice.keys);
        if keys != self.choice.keys {
            send.push(Command::Keys(keys));
        }
        let under = input.ray().filter(|_| !keys).and_then(|ray| show::pick(&self.world, &self.show.seen, ray));
        if let Some(cell) = under.filter(|cell| self.choice.pointed != Some(*cell) || self.choice.keys) {
            send.push(Command::Point(cell));
        }
        // The first click of a mouse that had been left alone only takes the cursor back, because what is shown is what
        // the keys would do, somewhere else.
        let wakes = self.choice.keys && input.pressed("mouse left") && under != Some(self.choice.cursor);
        let keys = [
            ("choose", Command::Click),
            ("cancel", Command::Back),
            ("aim", Command::Aim),
            ("next", Command::Next),
            ("end", Command::End),
            ("undo", Command::Undo),
            ("left", Command::Turn(-1)),
            ("turn", Command::Turn(1)),
        ];
        let pressed = |key: &str| input.pressed(key) && !(wakes && key == "choose");
        send.extend(keys.into_iter().filter(|(key, _)| pressed(key)).map(|(_, command)| command));
        if input.held("fast") != self.choice.fast {
            send.push(Command::Fast(input.held("fast")));
        }
    }

    fn mouse(&self) -> Mouse {
        Mouse::Visible
    }

    fn preferences(&self) -> Preferences {
        self.menus.preferences()
    }

    fn draw(&self, frame: &mut Frame) {
        match self.page {
            _ if self.menus.is_open() => {}
            Page::Title => {}
            Page::Battle => self.signs(frame),
            Page::Road => self.road_signs(frame), // ROAD
            Page::Gifts => {}                     // ROAD
        }
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        if !self.menus.is_open() {
            match self.page {
                Page::Title => {}
                Page::Battle => self.battle_page(ui, send),
                Page::Road => self.road_page(ui, send),   // ROAD
                Page::Gifts => self.gifts_page(ui, send), // ROAD
            }
            self.run.veil.cover(ui); // ROAD
        }
        self.menus.ui_rows(ui, send, Command::Menu, &|ui, send| self.hard_rows(ui, send));
    }

    fn playtest(&self, bot: &mut Bot) {
        self.play(bot);
    }
}

impl State {
    pub fn level(&self) -> &'static Level {
        &LEVELS.levels[self.hard.min(LEVELS.levels.len() - 1)]
    }
    /// Whose pieces the player moves. With two players at one board it is another side after each turn.
    pub fn mine(&self) -> Side {
        Side::Us
    }
    /// Who fights for the player, and how good each of them is by now.
    pub fn company(&self) -> Vec<(String, Kind)> {
        // ROAD {
        if !self.run.gifts.is_empty() {
            return super::road::company(&self.world, &self.team, &self.run.gifts);
        }
        // ROAD }
        files::company(&self.world, &self.team)
    }

    /// The menus have begun something from its beginning, or show the title.
    fn begin(&mut self, start: &Start) -> Result<()> {
        self.random = start.random.clone();
        self.run.veil = Default::default(); // ROAD
        self.run.goes = None; // ROAD
        if self.menus.playing.is_empty() {
            let field = LOOKS.title.clone();
            self.team = files::company(&self.world, &[]).into_iter().map(|(name, _)| name).collect();
            let mut battle = Battle::new(&field, &self.company(), &files::kinds(&self.world), self.level())?;
            for piece in &mut battle.pieces {
                piece.looks = if piece.side == Side::Us { [1, 0] } else { [-1, 0] };
            }
            return self.show_board(start, Page::Title, field, battle);
        }
        // "Start over" is this battle once more, and not all that came before it.
        if self.page == Page::Battle && self.battle.won != Some(true) {
            return self.open_battle(start);
        }
        // An entry of `assets/menus.toml` is the battle that has the same `name`.
        let all = self.world.files::<Field>();
        if let Some(field) = all.values().find(|field| field.name == self.menus.playing) {
            self.take_field(field.clone());
            return self.open_battle(start);
        }
        // ROAD {
        if !self.menus.playing.is_empty() {
            return self.begin_road(start);
        }
        // ROAD }
        let fix = closest(&self.menus.playing, all.values().map(|field| field.name.as_str()));
        let cause = format!("no file of `assets/battles` has the name `{}`", self.menus.playing);
        Err(Fault::new(cause).at("assets/menus.toml", 0).fix(fix))
    }
    fn take_field(&mut self, field: Field) {
        self.team.clone_from(&field.team);
        self.field = field;
        self.run.gifts.clear(); // ROAD
        self.run.at.clear(); // ROAD
    }
    /// The battle of `field` from its beginning, with `team`.
    pub fn open_battle(&mut self, start: &Start) -> Result<()> {
        let battle = Battle::new(&self.field, &self.company(), &files::kinds(&self.world), self.level())?;
        self.show_board(start, Page::Battle, self.field.clone(), battle)?;
        (self.hint, self.talk) = (0, 0.);
        self.rewinds = self.level().rewinds;
        self.choice.cursor = self.battle.pieces.first().map_or([0, 0], |piece| piece.cell);
        if self.choice.room == Room::default() {
            // Until the first page is drawn.
            self.choice.room = self.room(Vec2::new(1280., 720.), 330., LOOKS.bottom);
        }
        self.think();
        Ok(())
    }
    /// A new world with this board.
    pub fn show_board(&mut self, start: &Start, page: Page, field: Field, battle: Battle) -> Result<()> {
        (self.world, self.show) = Show::open(start, &field, &battle)?;
        (self.page, self.sight, self.choice) = (page, Sight::default(), self.choice.again());
        (self.field, self.battle) = (field, battle);
        Ok(())
    }
    /// The dead begin to think, while what has happened is still shown.
    fn think(&mut self) {
        self.show.thinks = Some(0);
        (self.choice.who, self.choice.aims, self.choice.sure) = (None, false, false);
    }
    /// One of them in each tick. When all have walked and planned, a new round begins.
    fn think_on(&mut self) {
        let Some(from) = self.show.thinks else { return };
        let clever = self.level().clever;
        if let Some(who) = (from..self.battle.pieces.len()).find(|who| self.battle.pieces[*who].side == Side::Them) {
            mind::think(&mut self.battle, who, clever, &mut self.random);
            self.show.thinks = Some(who + 1);
            return;
        }
        self.show.thinks = None;
        self.show.tell(&self.world, &mut self.battle);
        (self.begun, self.walks) = (self.battle.clone(), Vec::new());
    }

    /// Somebody is always chosen as long as there is something to do.
    fn keep_chosen(&mut self) {
        let can = |who: usize| self.battle.pieces.get(who).is_some_and(|piece| self.is_ready(piece));
        if !self.choice.who.is_some_and(can) {
            self.choice.who = (0..self.battle.pieces.len()).find(|who| can(*who));
            self.choice.aims = false;
        }
    }
    pub fn is_ready(&self, piece: &Piece) -> bool {
        let strikes = !piece.struck && piece.strike != Default::default();
        piece.side == self.mine() && piece.is_here() && (!piece.walked || strikes)
    }

    /// The battle is over.
    fn finish(&mut self, won: bool, step: &mut Step<Command>) {
        let pieces = &self.battle.pieces;
        let tally = Tally {
            kept: self.battle.lanterns() as u32,
            lanterns: pieces.iter().filter(|piece| piece.kind == LANTERN).count() as u32,
            fallen: pieces.iter().filter(|piece| piece.side == Side::Us && !piece.is_here()).count() as u32,
            rounds: self.battle.round.min(self.battle.rounds) as u32,
        };
        step.log(json!({"battle": self.field.name, "won": won, "rounds": tally.rounds, "lanterns": tally.kept, "fallen": tally.fallen}));
        if !won {
            let why = match &self.battle.goal {
                _ if self.battle.side(Side::Us).next().is_none() => "Nobody of the company stands any more.",
                Goal::Protect(kind) | Goal::Escort(kind) if self.battle.is_gone(kind) => {
                    "What you had to keep is lost."
                }
                _ => "The night was faster than you.",
            };
            return self.menus.lose(step, Outcome::new().title("The lights go out").text(why));
        }
        // ROAD {
        if self.is_stop_won(&tally) {
            self.menus.saves.checkpoint(step);
            return;
        }
        // ROAD }
        let end = tally.outcome(self.menus.played).title("The battle is won");
        self.menus.win(step, end.text("The lights burn for one more night."));
    }

    fn obey(&mut self, command: &Command, step: &mut Step<Command>) {
        match command {
            Command::Menu(menus::Command::Again) if self.menus.page == menus::Page::Pause && self.battle.round > 1 => {
                return self.menus.obey(&menus::Command::Ask(menus::Question::Again), step);
            }
            Command::Menu(command) => return self.menus.obey(command, step),
            Command::Level(level) => {
                self.hard = *level;
                step.keep("level", *level);
                step.sound("select", ());
            }
            Command::Today(day) => self.run.today = *day, // ROAD
            Command::Fast(fast) => self.choice.fast = *fast,
            Command::Keys(keys) => self.choice.keys = *keys,
            Command::Room(room) => self.choice.room.clone_from(room),
            Command::Turn(quarters) => {
                step.sound("whoosh", ()).volume = 0.4;
                self.show.turned += quarters;
                if !std::mem::replace(&mut self.turned, true) {
                    step.keep("turned", true);
                }
            }
            Command::Point(cell) => (self.choice.pointed, self.choice.cursor) = (Some(*cell), *cell),
            Command::Stick { x, y } => self.push_cursor(Vec2::new(*x, *y)),
            _ => {}
        }
        if self.menus.is_paused() {
            return;
        }
        // ROAD {
        if self.obey_road(command, step) {
            return;
        }
        // ROAD }
        match (self.page, command) {
            // Whoever does not want to wait clicks.
            (Page::Battle, Command::Click) if self.show.is_busy() => self.choice.hurry = true,
            (Page::Battle, _) if !self.show.is_busy() && self.battle.won.is_none() => self.fight(command, step),
            _ => {}
        }
    }

    /// One command of the player in a battle.
    fn fight(&mut self, command: &Command, step: &mut Step<Command>) {
        let sure = std::mem::take(&mut self.choice.sure);
        match command {
            Command::Hero(who) => self.choose(*who, step),
            Command::Next => {
                let all = self.battle.pieces.len();
                let from = self.choice.who.map_or(0, |who| who + 1);
                let next = (from..from + all).map(|who| who % all).find(|who| self.is_ready(&self.battle.pieces[*who]));
                next.into_iter().for_each(|who| self.choose(who, step));
            }
            Command::Click => match (self.look().act, self.choice.who) {
                (Act::Choose(who), _) => self.choose(who, step),
                (Act::Walk(to), Some(who)) => {
                    self.walks.push(self.battle.clone());
                    self.battle.walk(who, to);
                    self.show.tell(&self.world, &mut self.battle);
                    step.sound("tab", ()).volume = 0.5;
                    self.learn(Until::Walk);
                }
                (Act::Strike(to), Some(who)) => {
                    self.battle.strike(who, to);
                    self.walks.clear();
                    self.choice.aims = false;
                    self.show.tell(&self.world, &mut self.battle);
                    self.learn(Until::Strike);
                }
                _ => step.sound("refuse", ()).volume = 0.5,
            },
            Command::Aim => {
                self.choice.aims = !self.choice.aims;
                step.sound("toggle-on", ()).volume = 0.5;
            }
            Command::Back if self.choice.aims => self.choice.aims = false,
            Command::Back | Command::Undo => self.undo(step),
            Command::End => {
                let idle = self
                    .battle
                    .side(self.mine())
                    .any(|(_, piece)| !piece.walked && !piece.struck && self.is_ready(piece));
                if idle && !sure {
                    self.choice.sure = true;
                    step.sound("notice", ());
                    return;
                }
                step.sound("confirm", ());
                self.learn(Until::End);
                self.battle.end_round();
                self.show.tell(&self.world, &mut self.battle);
                self.think();
            }
            _ => self.choice.sure = sure,
        }
    }
    fn choose(&mut self, who: usize, step: &mut Step<Command>) {
        if self.battle.pieces.get(who).is_some_and(|piece| piece.side == self.mine() && piece.is_here()) {
            (self.choice.who, self.choice.aims) = (Some(who), false);
            self.choice.cursor = self.battle.pieces[who].cell;
            step.sound("select", ()).volume = 0.7;
            self.learn(Until::Choose);
        }
    }
    /// The hint that waits for this is done.
    fn learn(&mut self, what: Until) {
        if self.field.hints.get(self.hint).is_some_and(|hint| hint.until == what) {
            self.hint += 1;
        }
    }
    pub fn can_undo(&self) -> bool {
        !self.walks.is_empty() || self.can_rewind()
    }
    pub fn can_rewind(&self) -> bool {
        self.rewinds > 0 && self.battle != self.begun
    }
    fn undo(&mut self, step: &mut Step<Command>) {
        let old = match self.walks.pop() {
            Some(old) => old,
            None if self.can_rewind() => {
                self.rewinds -= 1;
                step.sound("power", ()).volume = 0.7;
                self.begun.clone()
            }
            None => {
                step.sound("refuse", ());
                return;
            }
        };
        step.sound("back", ());
        self.battle = old;
        let start = step.start(0, None);
        let done = self.show.lay(&start, &mut self.world, &self.battle);
        done.unwrap_or_else(|fault| step.fault(fault));
    }

    /// With keys: one cell at once, and again while they are held. Up is away from the viewer, however the board stands.
    fn push_cursor(&mut self, stick: Vec2) {
        let held = self.choice.held;
        self.choice.held = if stick.length() > 0.4 { held + 1 } else { 0 };
        if self.choice.held == 0 || held != 0 && (held < 16 || !held.is_multiple_of(7)) {
            return;
        }
        let mut way = super::rules::straight([(stick.x * 10.) as i32, (stick.y * 10.) as i32]);
        for _ in 0..self.show.turned.rem_euclid(4) {
            way = [-way[1], way[0]];
        }
        let [x, y] = add(self.choice.cursor, way);
        self.choice.cursor = [x.clamp(0, self.battle.wide - 1), y.clamp(0, self.battle.deep() - 1)];
    }

    /// What a click would do, and what would come of it.
    fn look(&self) -> Sight {
        let mut sight = Sight::default();
        let battle = &self.battle;
        if self.page != Page::Battle || self.show.is_busy() || battle.won.is_some() {
            sight.danger = dangers(&self.show.seen);
            return sight;
        }
        let cursor = self.choice.cursor;
        let under = battle.at(cursor);
        let ours = under.filter(|who| battle.pieces[*who].side == self.mine());
        let mut then = battle.clone();
        if let Some(who) = self.choice.who.filter(|who| battle.pieces[*who].is_here()) {
            let piece = &battle.pieces[who];
            if !piece.struck {
                sight.aims = battle.targets(who);
            }
            // Whoever strikes around himself is meant by a click on himself, and on those beside him.
            let around = piece.strike.aim == Aim::Around;
            let beside = around && battle.hits(who, piece.cell).iter().any(|(cell, _)| *cell == cursor);
            let to = if beside { piece.cell } else { cursor };
            let is_foe = |other: usize| battle.pieces[other].side != self.mine() && !battle.pieces[other].is_solid();
            let foe = match under {
                Some(other) if around && other == who => {
                    battle.hits(who, to).iter().any(|(cell, _)| battle.at(*cell).is_some_and(is_foe))
                }
                _ => under.is_some_and(is_foe),
            };
            let meant = self.choice.aims || foe || (piece.walked && under.is_none());
            if sight.aims.contains(&to) && meant {
                sight.act = Act::Strike(to);
                sight.hits = battle.hits(who, to).into_iter().map(|(cell, _)| cell).collect();
                then.strike(who, to);
                sight.says = self.strike_words(who, to, &then);
            } else if !piece.walked && !self.choice.aims {
                sight.reach = battle.walks(who);
                if let Some(path) = battle.path(who, cursor) {
                    (sight.act, sight.path) = (Act::Walk(cursor), path);
                    then.walk(who, cursor);
                    // What it could strike from there.
                    sight.aims = then.targets(who);
                }
            }
            if !piece.struck && !matches!(sight.act, Act::Strike(_)) {
                sight.range = match around {
                    true => then.hits(who, then.pieces[who].cell).into_iter().map(|(cell, _)| cell).collect(),
                    false => sight.aims.clone(),
                };
                sight.range.retain(|cell| !battle.spot(*cell).ground.is_deadly());
            }
            if !piece.walked && !self.choice.aims {
                sight.aims.retain(|cell| then.at(*cell).is_some_and(|other| then.pieces[other].side == Side::Them));
            }
            if sight.act == Act::Nothing {
                (sight.from, sight.says) = self.why_not(who, cursor, under.is_some_and(is_foe));
            }
        }
        if sight.act == Act::Nothing
            && let Some(who) = ours.filter(|who| Some(*who) != self.choice.who)
        {
            sight.act = Act::Choose(who);
        }
        sight.now = then.pieces.iter().map(|piece| piece.health).collect();
        let moved = then.pieces.iter().zip(&battle.pieces).enumerate();
        sight.moved = moved
            .filter(|(who, (new, old))| new.cell != old.cell && Some(*who) != self.choice.who && new.is_here())
            .map(|(who, (new, _))| (who, new.cell))
            .collect();
        for event in &then.told {
            match event {
                Event::Fell { who, to } => sight.falls.push((*who, *to)),
                Event::Bumped { who, at } => sight.bumps.push((*who, *at)),
                _ => {}
            }
        }
        sight.danger = dangers(&then);
        if then.won.is_none() {
            then.end_round();
        }
        sight.after = then.pieces.iter().map(|piece| piece.health).collect();
        sight
    }

    /// Why a click on this cell does nothing, and the cells from which the chosen one could strike it.
    fn why_not(&self, who: usize, cell: Cell, foe: bool) -> (Vec<Cell>, String) {
        let (battle, one) = (&self.battle, &self.battle.pieces[who]);
        let (hero, name) = (self.name(who), |other: usize| self.name(other));
        if !foe && !self.choice.aims && !(one.walked && !one.struck) {
            let says = why::not_walk(battle, who, cell).map(|no| no.walk(&hero, one.body.steps, name));
            return (Vec::new(), says.unwrap_or_default());
        }
        let Some(no) = why::not_strike(battle, who, cell).filter(|_| cell != one.cell) else {
            return Default::default();
        };
        let says = no.strike(&hero, &battle.at(cell).map_or("This cell".into(), name), name);
        if no == why::No::Done || one.walked || !foe {
            return (Vec::new(), says);
        }
        let mut there = battle.clone();
        let mut from = battle.walks(who);
        from.retain(|to| {
            there.pieces[who].cell = *to;
            why::not_strike(&there, who, cell).is_none()
        });
        let more =
            if from.is_empty() { "does not get there in this round" } else { "can strike from the striped cells" };
        (from, format!("{says}. {hero} {more}"))
    }

    /// What lies on the cells.
    fn marks(&self) -> Vec<(String, Cell)> {
        let mut marks = Vec::new();
        let mut lay = |name: &str, cells: &mut dyn Iterator<Item = Cell>| {
            marks.extend(cells.map(|cell| (name.to_string(), cell)))
        };
        let seen = &self.show.seen;
        lay("exit", &mut seen.cells().filter(|cell| seen.spot(*cell).exit));
        match self.page {
            Page::Road => lay("exit", &mut self.ways().iter().filter_map(|stop| self.field.find(&stop.at))), // ROAD
            Page::Battle if self.battle.won.is_none() => {
                let sight = &self.sight;
                lay("rise", &mut seen.next().map(|piece| piece.cell));
                lay("danger", &mut sight.danger.iter().map(|(_, cell)| *cell));
                if !self.show.is_busy() {
                    let strikes = matches!(sight.act, Act::Strike(_));
                    let from = |cell: &Cell| sight.from.contains(cell);
                    lay("walk", &mut sight.reach.iter().copied().filter(|cell| !strikes && !from(cell)));
                    lay("from", &mut sight.from.iter().copied());
                    // Whom it can hit, or all that is in reach for whoever only aims.
                    let there = |cell: &Cell| {
                        self.choice.aims || self.battle.at(*cell).is_some_and(|who| !self.battle.pieces[who].is_solid())
                    };
                    lay(
                        "aim",
                        &mut sight.aims.iter().copied().filter(|cell| !sight.hits.contains(cell) && there(cell)),
                    );
                    let marked = |cell: &Cell| sight.aims.contains(cell) && there(cell);
                    let range = if sight.from.is_empty() { &sight.range[..] } else { &[] };
                    lay("range", &mut range.iter().copied().filter(|cell| !marked(cell)));
                    lay("hit", &mut sight.hits.iter().copied());
                    lay("path", &mut sight.path.iter().copied());
                    // Where somebody lands who is pushed.
                    lay("path", &mut sight.moved.iter().map(|(_, cell)| *cell));
                    lay("cursor", &mut std::iter::once(self.choice.cursor));
                }
            }
            _ => {}
        }
        marks
    }

    /// What a good player would press now, for the bots of `agentengine playtest`.
    fn play(&self, bot: &mut Bot) {
        bot.won(self.menus.is_over() && self.battle.won != Some(false));
        bot.lost(self.menus.is_over() && self.battle.won == Some(false));
        let far = f64::from(self.battle.round);
        let far = far + self.run.won.len() as f64 * 10.; // ROAD
        bot.progress(far);
        bot.value("lanterns", self.battle.lanterns() as f64);
        match self.menus.page {
            menus::Page::Game if self.run.veil.is_running() => return bot.wait(), // ROAD
            menus::Page::Game if !self.show.is_busy() => {}
            menus::Page::Title => return bot.click("title/entries/play"),
            menus::Page::Game | menus::Page::End => return bot.wait(),
            _ => return bot.press("pause"),
        }
        match self.page {
            Page::Title => {}
            Page::Road | Page::Gifts => self.play_road(bot), // ROAD
            // To think costs time, so only when the bot is about to act.
            Page::Battle => bot.plan(|bot| {
                let advice = mind::advise(&self.battle, 1, &mut Random::new(1));
                let Some(advice) = advice else { return bot.press("end") };
                if self.choice.who != Some(advice.who) {
                    return bot.click(&format!("company/{}", self.battle.pieces[advice.who].kind));
                }
                let Some(to) = advice.walk.or(advice.strike) else { return };
                bot.aim(show::place(&self.battle, to));
                let ready = matches!(self.sight.act, Act::Walk(cell) if Some(cell) == advice.walk)
                    || matches!(self.sight.act, Act::Strike(cell) if advice.walk.is_none() && Some(cell) == advice.strike);
                if self.choice.cursor == to && ready {
                    bot.press("choose");
                } else if self.choice.cursor == to && !self.choice.aims && advice.walk.is_none() {
                    bot.press("aim");
                }
            }),
        }
    }
}

/// Who of the dead strikes where.
fn dangers(battle: &Battle) -> Vec<(usize, Cell)> {
    let plans = battle.side(Side::Them).filter_map(|(who, piece)| Some((who, add(piece.cell, piece.plan?))));
    plans.flat_map(|(who, to)| battle.hits(who, to).into_iter().map(move |(cell, _)| (who, cell))).collect()
}
