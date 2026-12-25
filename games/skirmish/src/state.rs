//! The state of the program around a battle, its commands, and one step.
use crate::board;
use crate::data::{DATA, Target};
use crate::mind;
use crate::rules::{Act, Battle, Cell, Event, Side};
use crate::show::{Cue, Show};
use agentengine_game::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Reflect)]
pub enum Page {
    /// The computer plays against itself behind it.
    Title,
    Battle,
}

/// A window above the page.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Reflect)]
pub enum Over {
    Settings,
    Menu,
    Piles,
}

/// What the player has said in a battle, before it counts.
#[derive(Clone, Copy, Default, PartialEq, Debug, Reflect)]
pub struct Aim {
    pub piece: Option<usize>,
    /// Its place in the hand.
    pub card: Option<usize>,
    /// Under the pointer, or in the focus.
    pub at: Option<Cell>,
    /// The same for a card.
    pub near: Option<usize>,
}

#[derive(Clone, Reflect)]
pub struct Taste {
    #[reflect(min = 0, max = 1)]
    pub sound: f32,
    #[reflect(min = 0.5, max = 4)]
    pub speed: f32,
    #[reflect(min = 0.8, max = 1.25)]
    pub size: f32,
    /// Explain the first turn of the next battle on the first board.
    pub lesson: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Debug, Reflect)]
pub struct Best {
    pub stars: u32,
    pub points: u32,
}

#[derive(Clone, Copy, Default, PartialEq, Debug, Reflect)]
pub struct Tally {
    pub cards: u32,
    pub damage: i32,
}

/// A battle that waits while the title is shown.
#[derive(Clone, Reflect)]
pub struct Kept {
    pub battle: Battle,
    pub tally: Tally,
    pub lesson: Option<u32>,
}

#[derive(Clone, Reflect)]
pub struct State {
    pub world: World,
    pub page: Page,
    pub over: Option<Over>,
    pub battle: Battle,
    pub show: Show,
    pub aim: Aim,
    /// To go back to, within the turn.
    pub past: Vec<Battle>,
    /// What the computer is going to do.
    pub plan: Vec<Act>,
    pub tally: Tally,
    /// Which step of the first turn is explained.
    pub lesson: Option<u32>,
    pub kept: Option<Kept>,
    /// For each board.
    pub best: Vec<Best>,
    pub taste: Taste,
    /// Why the last wish was refused, and for how many ticks it is shown.
    pub note: Option<(String, u32)>,
    pub random: Random,
    /// Whether the saved game was looked for.
    pub woken: bool,
    /// Save after this tick.
    pub keep: bool,
}

#[derive(Clone, PartialEq, Debug, Reflect)]
pub enum Command {
    /// Begin a battle on this board: 0 is the first.
    Begin(usize),
    /// Go on with the battle that waits.
    Continue,
    Title,
    Open(Over),
    Close,
    Sound(f32),
    Speed(f32),
    Size(f32),
    Lesson(bool),
    /// The lesson is over.
    Skip,
    /// The pointer or the focus is on this cell. It only shows what would happen.
    Look(Option<Cell>),
    /// The same for a card.
    Near(Option<usize>),
    /// Choose the next piece.
    Next,
    /// Take a card into the hand, or put it back.
    Card(usize),
    /// Take the card that is so many places further.
    Turn(i32),
    /// Do on a cell what is shown for it: choose who stands there, walk, or play the card.
    Use(Cell),
    /// Put the card back, or let go of the piece.
    Cancel,
    Undo,
    End,
    Quit,
}

/// What a click on a cell would do.
#[derive(Clone, PartialEq, Debug)]
pub enum Intent {
    Act(Act),
    Choose(usize),
    Nothing(&'static str),
}

const SCENES: [&str; 5] = ["title", "lesson", "meadow", "ford", "forge"];

impl Game for State {
    const NAME: &str = "skirmish";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Skirmish".into();
        settings.background = Color::hex(0x10191fff);
        settings.tables.push(&DATA);
        settings.theme = Some(&crate::pages::THEME);
        let keys = &mut settings.bindings;
        for card in 1..=7 {
            keys.action(&format!("card {card}"), [&card.to_string()]);
        }
        keys.action("next card", ["r", "pad right shoulder"])
            .action("last card", ["w", "pad left shoulder"])
            .action("next piece", ["q", "pad left trigger"])
            .action("undo", ["z", "backspace", "pad west"])
            .action("end turn", ["e", "pad north"])
            .action("piles", ["d", "pad select"])
            .action("cancel", ["mouse right"]);
    }

    fn types(types: &mut Types) {
        types.add::<board::Prop>();
    }

    fn scenes() -> Vec<String> {
        SCENES.map(str::to_owned).into()
    }

    fn new(start: &mut Start) -> Result<Self> {
        let mut state = Self {
            world: start.world(),
            page: Page::Title,
            over: None,
            battle: Battle::new(&DATA, 0, start.seed),
            show: Show::default(),
            aim: Aim::default(),
            past: Vec::new(),
            plan: Vec::new(),
            tally: Tally::default(),
            lesson: None,
            kept: None,
            best: vec![Best::default(); DATA.boards.len()],
            taste: Taste { sound: 0.8, speed: 1., size: 1., lesson: true },
            note: None,
            random: start.random.clone(),
            // Who asks for a scene wants to see that one, and not a saved game.
            woken: start.scene.is_some(),
            keep: false,
        };
        let scene = SCENES.iter().position(|scene| Some(*scene) == start.scene.as_deref()).unwrap_or(0);
        state.taste.lesson = scene < 2;
        match scene {
            0 => state.demo(start)?,
            1 => state.begin(start, 0)?,
            board => state.begin(start, board - 2)?,
        }
        Ok(state)
    }

    fn step(&mut self, step: &mut Step<Command>) {
        if !std::mem::replace(&mut self.woken, true) {
            step.load("auto");
        }
        for command in step.commands {
            if let Err(fault) = self.command(step, command) {
                step.log(fault.to_string());
            }
        }
        self.advance(step);
        board::dress(self, step);
        if std::mem::take(&mut self.keep) {
            step.save("auto");
        }
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn preferences(&self) -> Preferences {
        Preferences { volume: self.taste.sound, interface: self.taste.size, ..Preferences::default() }
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if self.page != Page::Battle || self.over.is_some() || self.ended() {
            return;
        }
        for card in 0..7 {
            if input.pressed(&format!("card {}", card + 1)) {
                send.push(Command::Card(card));
            }
        }
        for (action, command) in [
            ("next card", Command::Turn(1)),
            ("last card", Command::Turn(-1)),
            ("next piece", Command::Next),
            ("undo", Command::Undo),
            ("end turn", Command::End),
            ("piles", Command::Open(Over::Piles)),
            ("cancel", Command::Cancel),
        ] {
            if input.pressed(action) {
                send.push(command);
            }
        }
    }

    /// For the bots of `agentengine playtest`. On the title the computer plays against itself.
    fn playtest(&self, bot: &mut Bot) {
        let over = self.battle.over.filter(|_| self.page == Page::Battle);
        bot.won(over == Some(Side::You));
        bot.lost(over == Some(Side::They));
        let health = |side| self.battle.side(side).map(|(_, piece)| f64::from(piece.health)).sum::<f64>();
        bot.score(health(Side::You) - health(Side::They));
        bot.value("round", self.battle.round);
        bot.plan(|bot| self.advise(bot));
    }

    fn draw(&self, frame: &mut Frame) {
        board::draw(self, frame);
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        crate::pages::describe(self, ui, send);
    }
}

impl State {
    /// The battle is over and everything of it was shown.
    pub fn ended(&self) -> bool {
        self.battle.over.is_some() && self.show.idle()
    }
    /// The player can do something in the battle.
    pub fn ready(&self) -> bool {
        self.page == Page::Battle && self.battle.turn == Side::You && self.battle.over.is_none()
    }

    fn clear(&mut self) {
        (self.aim, self.tally) = (Aim::default(), Tally::default());
        self.past.clear();
        self.plan.clear();
        (self.over, self.note, self.lesson) = (None, None, None);
        self.show = Show::default();
    }
    /// The computer plays against itself behind the title.
    fn demo(&mut self, start: &Start) -> Result<()> {
        self.clear();
        self.page = Page::Title;
        let board = self.random.whole(0, DATA.boards.len() as i64 - 1) as usize;
        self.battle = Battle::new(&DATA, board, self.random.bits());
        self.open(start)
    }
    fn begin(&mut self, start: &Start, board: usize) -> Result<()> {
        self.clear();
        self.page = Page::Battle;
        self.kept = None;
        self.battle = Battle::new(&DATA, board, self.random.bits());
        self.lesson = (board == 0 && std::mem::take(&mut self.taste.lesson)).then_some(0);
        self.open(start)
    }
    fn open(&mut self, start: &Start) -> Result<()> {
        self.show.reset(&self.battle);
        self.show.queue = self.battle.begin(&DATA);
        self.world = board::build(self, start)?;
        Ok(())
    }

    /// The computer knows how to play, and here it says so as somebody with a mouse: who, with which card, where.
    fn advise(&self, bot: &mut Bot) {
        if self.page != Page::Battle || self.over.is_some() || self.ended() {
            return;
        }
        if !self.ready() || !self.show.idle() {
            return bot.wait();
        }
        let act = mind::plan(&DATA, &self.battle).into_iter().next().unwrap_or(Act::End);
        let (piece, card, at) = match act {
            Act::End => return bot.click("turn/end"),
            Act::Walk { piece, to } => (piece, None, to),
            Act::Play { card, piece, at } => (piece, Some(card), at),
        };
        if self.aim.piece != Some(piece) {
            bot.click(&format!("board/{}", self.battle.pieces[piece].at.name()));
        } else if let Some(card) = card.or(self.aim.card).filter(|_| self.aim.card != card) {
            bot.click(&format!("hand/{}", card + 1));
        } else {
            bot.click(&format!("board/{}", at.name()));
        }
    }

    /// What a click on this cell does now. The pictures ask too, so what is shown is what happens.
    pub fn intent(&self, at: Cell) -> Intent {
        let battle = &self.battle;
        let here = battle.who(at);
        let own = here.filter(|piece| battle.pieces[*piece].side == Side::You);
        let chosen = self.aim.piece.filter(|piece| battle.pieces.get(*piece).is_some_and(|piece| piece.alive()));
        if let Some(card) = self.aim.card.filter(|card| *card < battle.you.hand.len()) {
            let what = DATA.card(&battle.you.hand[card]);
            if battle.energy < what.cost {
                return Intent::Nothing("Not enough energy for this card");
            }
            // The chosen piece plays it if it can, otherwise whoever does most with it.
            let mut can: Vec<usize> = battle
                .side(Side::You)
                .map(|(piece, _)| piece)
                .filter(|piece| what.target == Target::None || battle.targets(&DATA, what, *piece).contains(&at))
                .collect();
            can.sort_by_key(|piece| (Some(*piece) != chosen, -DATA.kind(&battle.pieces[*piece].kind).strength));
            // Whoever walks has to be chosen first, or nobody knows who is meant.
            if what.target == Target::Walk {
                can.retain(|piece| Some(*piece) == chosen);
            }
            return match (can.first(), own) {
                (Some(piece), _) if what.target == Target::None => {
                    Intent::Act(Act::Play { card, piece: *piece, at: battle.pieces[*piece].at })
                }
                (Some(piece), _) => Intent::Act(Act::Play { card, piece: *piece, at }),
                (None, Some(own)) => Intent::Choose(own),
                (None, None) => Intent::Nothing(match what.target {
                    Target::Enemy if here.is_some() => "Out of reach, or behind a wall",
                    Target::Enemy => "Choose an enemy",
                    Target::Friend => "Choose one of yours",
                    Target::Walk if chosen.is_none() => "Choose who walks first",
                    Target::Walk => "It cannot walk there",
                    _ => "Out of reach",
                }),
            };
        }
        if let Some(own) = own {
            return Intent::Choose(own);
        }
        let Some(piece) = chosen else {
            return Intent::Nothing(if here.is_some() { "An enemy" } else { "Choose one of your pieces" });
        };
        if here.is_some() {
            return Intent::Nothing("Choose a card to attack");
        }
        let act = Act::Walk { piece, to: at };
        match battle.clone().act(&DATA, &act) {
            Ok(_) => Intent::Act(act),
            Err(why) => Intent::Nothing(why),
        }
    }

    /// Do it, remember how it was, and show it.
    fn act(&mut self, act: &Act) -> std::result::Result<(), &'static str> {
        let before = self.battle.clone();
        let events = self.battle.act(&DATA, act)?;
        for event in &events {
            match event {
                Event::Played { side: Side::You, .. } => self.tally.cards += 1,
                Event::Hurt { piece, health, .. } if self.battle.pieces[*piece].side == Side::They => {
                    self.tally.damage += (before.pieces[*piece].health.max(0) - health).max(0);
                }
                _ => {}
            }
        }
        // Who has seen new cards cannot unsee them.
        if events.iter().any(|event| matches!(event, Event::Drew { .. })) || *act == Act::End {
            self.past.clear();
        } else if before.turn == Side::You {
            self.past.push(before);
        }
        self.show.queue.extend(events);
        self.keep |= self.page == Page::Battle;
        Ok(())
    }

    fn refuse(&mut self, step: &mut Step<Command>, why: &str) {
        self.note = Some((why.into(), 150));
        step.sound("blip", ()).pitch = 0.5;
    }

    fn command(&mut self, step: &mut Step<Command>, command: &Command) -> Result<()> {
        // A new wish does not wait until the last one was shown.
        if self.ready()
            && matches!(command, Command::Use(_) | Command::Undo | Command::End | Command::Card(_) | Command::Turn(_))
        {
            self.show.finish(&self.battle);
        }
        let hand = self.battle.you.hand.len();
        match command {
            Command::Begin(board) => {
                let start = step.start(self.random.bits(), None);
                self.begin(&start, (*board).min(DATA.boards.len() - 1))?;
                self.keep = true;
            }
            Command::Continue => {
                if let Some(kept) = self.kept.take() {
                    self.clear();
                    (self.battle, self.tally, self.lesson) = (kept.battle, kept.tally, kept.lesson);
                    self.page = Page::Battle;
                    self.show.reset(&self.battle);
                    self.world = board::build(self, &step.start(0, None))?;
                }
            }
            Command::Title => {
                if self.page == Page::Battle && self.battle.over.is_none() {
                    let (battle, tally, lesson) = (self.battle.clone(), self.tally, self.lesson);
                    self.kept = Some(Kept { battle, tally, lesson });
                }
                self.demo(&step.start(0, None))?;
                self.keep = true;
            }
            Command::Open(over) => self.over = Some(*over),
            Command::Close => {
                self.over = None;
                self.keep = true;
            }
            Command::Sound(sound) => self.taste.sound = sound.clamp(0., 1.),
            Command::Speed(speed) => self.taste.speed = speed.clamp(0.5, 4.),
            Command::Size(size) => self.taste.size = size.clamp(0.8, 1.25),
            Command::Lesson(lesson) => self.taste.lesson = *lesson,
            Command::Skip => self.lesson = None,
            Command::Look(at) => self.aim.at = at.filter(|at| self.battle.inside(*at)),
            Command::Near(card) => self.aim.near = *card,
            Command::Next if self.ready() => {
                let own: Vec<usize> = self.battle.side(Side::You).map(|(piece, _)| piece).collect();
                let next = own.iter().find(|piece| self.aim.piece.is_none_or(|now| **piece > now)).or(own.first());
                self.aim.piece = next.copied();
            }
            Command::Card(card) if self.ready() && *card < hand => {
                let same = self.aim.card == Some(*card);
                let alone = DATA.card(&self.battle.you.hand[*card]).target == Target::None;
                if same && alone {
                    // There is nothing to aim at, so the second click plays it.
                    let at = self.battle.side(Side::You).next().map(|(_, piece)| piece.at).unwrap_or_default();
                    self.command(step, &Command::Use(at))?;
                } else {
                    self.aim.card = (!same).then_some(*card);
                }
            }
            Command::Turn(by) if self.ready() && hand > 0 => {
                let next = match self.aim.card {
                    Some(now) => (now as i32 + by).rem_euclid(hand as i32) as usize,
                    None if *by > 0 => 0,
                    None => hand - 1,
                };
                self.aim.card = Some(next);
            }
            Command::Use(at) if self.ready() => match self.intent(*at) {
                Intent::Act(act) => match self.act(&act) {
                    Ok(()) => {
                        if let Act::Play { piece, .. } | Act::Walk { piece, .. } = act {
                            self.aim.piece = Some(piece);
                        }
                        self.aim.card = None;
                        self.note = None;
                    }
                    Err(why) => self.refuse(step, why),
                },
                Intent::Choose(piece) => {
                    let again = self.aim.piece == Some(piece) && self.aim.card.is_none();
                    self.aim.piece = (!again).then_some(piece);
                }
                Intent::Nothing(why) => self.refuse(step, why),
            },
            Command::Cancel => {
                if self.aim.card.take().is_none() {
                    self.aim.piece = None;
                }
            }
            Command::Undo if self.ready() => match self.past.pop() {
                Some(before) => {
                    self.battle = before;
                    self.show.reset(&self.battle);
                    self.aim.card = None;
                    step.sound("whoosh", ()).pitch = 0.7;
                    self.keep = true;
                }
                None => self.refuse(step, "There is nothing to take back"),
            },
            Command::End if self.ready() => {
                (self.aim.card, self.note) = (None, None);
                self.act(&Act::End).ok();
            }
            Command::Quit => {
                step.save("auto");
                step.quit();
            }
            _ => {}
        }
        Ok(())
    }

    /// Let time pass: the events are shown, and then the computer goes on.
    fn advance(&mut self, step: &mut Step<Command>) {
        if let Some((_, left)) = &mut self.note {
            *left -= 1;
            if *left == 0 {
                self.note = None;
            }
        }
        if self.over.is_some() && self.page == Page::Battle {
            return;
        }
        let mut cues = Vec::new();
        self.show.advance(&self.battle, step.seconds as f32 * self.taste.speed, &mut cues);
        for cue in cues {
            match cue {
                Cue::Sound(name, volume, pitch) => {
                    let sound = step.sound(name, ());
                    // The battle behind the title is far away.
                    let far = if self.page == Page::Title { 0.25 } else { 1. };
                    (sound.volume, sound.pitch) = (volume * far, pitch);
                }
                Cue::Effect(name, at) => {
                    step.effect(&mut self.world, name, at);
                }
                Cue::Shake(by) => self.world.each::<&mut Camera2>(|_, camera| camera.shake(by)),
            }
        }
        if !self.show.idle() {
            return;
        }
        if let Some(winner) = self.battle.over {
            if self.page == Page::Title {
                let start = step.start(0, None);
                self.demo(&start).ok();
            } else if winner == Side::You {
                let board = self.battle.board;
                let (stars, points) = self.score();
                if let Some(best) = self.best.get_mut(board).filter(|best| points > best.points) {
                    *best = Best { stars, points };
                    self.keep = true;
                }
            }
            return;
        }
        if self.page == Page::Title || self.battle.turn == Side::They {
            if self.plan.is_empty() {
                self.plan = mind::plan(&DATA, &self.battle);
            }
            let act = self.plan.remove(0);
            if let Err(why) = self.act(&act) {
                // The numbers have changed since it was planned.
                step.log(why);
                self.plan.clear();
                self.act(&Act::End).ok();
            }
            return;
        }
        self.teach();
    }

    /// Stars and points of a battle that was won.
    pub fn score(&self) -> (u32, u32) {
        let left: Vec<i32> = self.battle.side(Side::You).map(|(_, piece)| piece.health).collect();
        let fast = 12u32.saturating_sub(self.battle.round);
        (left.len() as u32, left.len() as u32 * 100 + left.iter().sum::<i32>() as u32 * 10 + fast * 15)
    }

    /// Go on with the lesson when the player has done what it asks for.
    fn teach(&mut self) {
        let Some(now) = self.lesson else { return };
        let walked = self.battle.side(Side::You).any(|(_, piece)| piece.moved);
        let played = self.tally.cards > 0;
        let done = match now {
            0 => self.aim.piece.is_some(),
            1 => walked || played,
            2 => self.aim.card.is_some() || played,
            3 => played,
            _ => self.battle.round > 1,
        };
        if done {
            self.lesson = if now < 4 && self.battle.round == 1 { Some(now + 1) } else { None };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Until the player can do something.
    fn wait(play: &mut Play<State>) -> Result<u64> {
        play.until(4000, |game| game.ready() && game.show.idle())
    }
    fn chosen(play: &Play<State>) -> Option<usize> {
        play.game().aim.piece
    }

    #[test]
    fn a_turn_with_the_mouse_follows_the_lesson() -> Result<()> {
        let mut play = Play::<State>::scene(3, "title")?;
        play.step(5).click("title/board-1")?.step(1);
        wait(&mut play)?;
        assert_eq!(play.game().lesson, Some(0));
        play.click("board/b4")?.step(2);
        assert_eq!((chosen(&play), play.game().lesson), (Some(0), Some(1)));
        // Looking shows the way, and changes nothing.
        play.act("board/d3", "hover", ())?.step(1);
        assert_eq!(play.game().aim.at, Some(Cell::new(3, 2)));
        assert!(play.shows("The Archer walks here for 1 energy.")? && play.game().past.is_empty());
        play.click("board/d3")?.step(1);
        // The rules are done, while the picture still walks.
        assert_eq!(play.game().battle.pieces[0].at, Cell::new(3, 2));
        assert!(play.game().show.figures[0].at.x < 2.);
        wait(&mut play)?;
        play.click("hand/1")?.step(1).act("board/g3", "hover", ())?.step(1);
        let before = play.game().battle.pieces[3].health;
        assert!(play.shows(&format!("Raider loses 2, {} left.", before - 2))?);
        play.click("board/g3")?.step(1);
        assert_eq!(play.game().battle.pieces[3].health, before - 2);
        assert_eq!((play.game().battle.energy, play.game().show.hand.len()), (2, 4));
        // Take back both, and do it again.
        play.click("tools/undo")?.step(1).click("tools/undo")?.step(1);
        assert_eq!((play.game().battle.pieces[0].at, play.game().battle.energy), (Cell::new(1, 3), 4));
        assert_eq!(play.game().battle.you.hand.len(), 5);
        assert!(play.click("tools/undo").is_err(), "there is nothing left to undo");
        play.step(30).click("board/d3")?.step(1);
        wait(&mut play)?;
        play.click("turn/end")?.step(1);
        assert_eq!(play.game().battle.turn, Side::They);
        wait(&mut play)?;
        assert_eq!((play.game().battle.round, play.game().lesson), (2, None));
        play.step(30);
        assert!(!play.ui()?.contains("problem:"), "{}", play.ui()?);
        play.check()
    }

    /// Choose a piece, walk, play a card on an enemy and end the turn, with these buttons only.
    fn turn_with(keys: [&str; 6]) -> Result<()> {
        let [right, up, enter, back, card, end] = keys;
        let mut play = Play::<State>::scene(3, "title")?;
        play.step(5).press(enter).step(2);
        wait(&mut play)?;
        play.press("escape").step(1).press("escape").step(1);
        // The focus begins on the first piece.
        play.press(enter).step(1);
        assert_eq!(chosen(&play), Some(0));
        for key in [right, right, right, enter] {
            play.press(key).step(1);
        }
        assert_eq!(play.game().battle.pieces[0].at, Cell::new(4, 3));
        wait(&mut play)?;
        play.press(card).step(1);
        assert_eq!(play.game().aim.card, Some(0));
        play.press(back).step(1);
        assert_eq!(play.game().aim.card, None);
        play.press(card).step(1).press(right).step(1).press(right).step(1);
        assert!(play.shows("Slinger loses 2")?);
        play.press(enter).step(1);
        assert_eq!(play.game().battle.pieces[1].health, DATA.kind("slinger").health - 2);
        play.press(up).step(1);
        play.press(end).step(1);
        assert_eq!(play.game().battle.turn, Side::They);
        wait(&mut play)?;
        play.check()
    }
    #[test]
    fn a_turn_with_the_keyboard_alone() -> Result<()> {
        turn_with(["right", "up", "enter", "escape", "r", "e"])
    }
    #[test]
    fn a_turn_with_the_gamepad_alone() -> Result<()> {
        turn_with(["pad right", "pad up", "pad south", "pad east", "pad right shoulder", "pad north"])
    }

    /// Whole battles with clicks, up to the last page. The computer thinks for the player.
    #[test]
    fn battles_are_won_and_lost_with_clicks() -> Result<()> {
        // Who only ends their turns loses.
        for (scene, idle) in [("meadow", false), ("ford", false), ("forge", false), ("forge", true)] {
            let mut play = Play::<State>::scene(1, scene)?;
            play.send(Command::Speed(4.)).send(Command::Skip);
            let mut acts = 0;
            while play.game().battle.over.is_none() {
                wait(&mut play)?;
                // Until the new cards lie in the hand.
                play.step(20);
                let act = if idle { Act::End } else { mind::plan(&DATA, &play.game().battle).remove(0) };
                let choose = |play: &mut Play<State>, piece: usize| -> Result<()> {
                    if chosen(play) != Some(piece) {
                        let at = play.game().battle.pieces[piece].at.name();
                        play.click(&format!("board/{at}"))?.step(1);
                    }
                    Ok(())
                };
                let foretold;
                match &act {
                    Act::Walk { piece, to } => {
                        choose(&mut play, *piece)?;
                        foretold = play.game().intent(*to);
                        play.click(&format!("board/{}", to.name()))?;
                    }
                    Act::Play { card, piece, at } => {
                        choose(&mut play, *piece)?;
                        play.click(&format!("hand/{}", card + 1))?.step(1);
                        foretold = play.game().intent(*at);
                        play.click(&format!("board/{}", at.name()))?;
                    }
                    Act::End => {
                        foretold = Intent::Act(Act::End);
                        play.click("turn/end")?;
                    }
                }
                assert!(matches!(foretold, Intent::Act(_)), "{act:?}");
                play.step(1);
                assert_eq!(play.game().note, None);
                acts += 1;
                assert!(acts < 400);
                let turn = |game: &State| game.battle.over.is_some() || game.battle.turn == Side::You;
                play.until(4000, turn)?;
            }
            play.until(4000, State::ended)?;
            play.step(2);
            let won = play.game().battle.over == Some(Side::You);
            assert_eq!(won, !idle, "{scene}");
            assert!(play.shows(if won { "Victory" } else { "Defeat" })?);
            assert_eq!(play.game().best[play.game().battle.board].points > 0, won);
            play.check()?;
        }
        Ok(())
    }

    #[test]
    fn a_battle_waits_while_the_title_is_shown() -> Result<()> {
        let mut play = Play::<State>::scene(3, "ford")?;
        wait(&mut play)?;
        play.click("board/b4")?.step(1).click("board/c4")?.step(1);
        let battle = play.value("battle")?;
        play.press("escape").step(1).press("escape").step(1);
        play.click("pause/save-and-leave")?.step(200);
        assert!(play.game().page == Page::Title && play.value("battle")? != battle);
        // The computer goes on behind the title, and the own battle stands still.
        play.click("title/continue")?.step(1);
        assert_eq!(play.value("battle")?, battle);
        // Another start of the program finds it too.
        play.send(Command::Title).step(2);
        play.game_mut().woken = false;
        play.game_mut().kept = None;
        play.step(2);
        assert!(play.game().kept.is_some());
        Ok(())
    }

    #[test]
    fn the_pages_fit_in_every_size() -> Result<()> {
        for size in [0.8, 1., 1.25] {
            let mut play = Play::<State>::scene(3, "forge")?;
            play.send(Command::Size(size));
            wait(&mut play)?;
            // The cards still fly in.
            play.step(30).click("board/b4")?.step(1).act("board/c4", "hover", ())?.step(1);
            assert!(!play.ui()?.contains("problem:"), "{size}: {}", play.ui()?);
            for over in [Over::Piles, Over::Menu, Over::Settings] {
                play.send(Command::Open(over)).step(1);
                assert!(!play.ui()?.contains("problem:"), "{size}: {}", play.ui()?);
                play.send(Command::Close).step(1);
            }
            play.game_mut().battle.over = Some(Side::You);
            play.step(1);
            assert!(!play.ui()?.contains("problem:"), "{size}: {}", play.ui()?);
            play.send(Command::Title).step(1);
            assert!(!play.ui()?.contains("problem:"), "{size}: {}", play.ui()?);
        }
        Ok(())
    }
}
