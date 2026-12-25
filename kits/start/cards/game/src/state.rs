//! The game: what it knows, what changes it, and one step of it. The rules are in `rules.rs`, what one sees and hears of
//! them in `show.rs`, and the files of the duels in `duels.rs`.
use super::duels::{self, Foe, TUNE};
use super::rules::{self, CARDS, Duel, FOE, Mind, Told, YOU};
use crate::kit::board::{self, Cell};
use crate::kit::cards;
use crate::kit::menus::{self, Menus, Outcome};
use crate::kit::queue::Queue;
use agentengine_game::prelude::*;
use std::collections::BTreeMap;

#[derive(Clone, Reflect)]
pub struct State {
    pub world: World,
    pub menus: Menus,
    pub random: Random,
    pub duel: Duel,
    /// The file of the foe, without its ending.
    pub foe: String,
    /// What is still to be seen, while the rules are done with it.
    pub queue: Queue<Told>,
    /// The card of the hand, or of the gifts, that the player looks at.
    pub focus: Option<usize>,
    /// It is being played, and this is the cell for it.
    pub held: bool,
    pub aim: Option<Cell>,
    /// The cell under the pointer, to tell who or what is there.
    pub look: Option<Cell>,
    pub pointer: Vec2,
    /// Where the button went down.
    pub taken: Vec2,
    /// Keys were used last, and not the pointer.
    pub keys: bool,
    /// The direction that is held, and for how many ticks.
    pub way: (Vec2, u32),
    /// The player has played a card in this turn. Then the next one need not wait until it lies.
    pub moved: bool,
    /// The cards of the foes that the player has read, and what is counted at the end.
    pub known: Vec<String>,
    pub counted: [i32; 2],
    /// Three cards after a victory, and the one that was chosen.
    pub gifts: Vec<String>,
    pub gift: Option<String>,
    /// What the foe says, and for how many seconds more.
    pub speech: (String, f64),
    /// The place of `Tune::ease`.
    pub ease: usize,
    pub evening: Evening,
}

/// The long evening: one foe after the other, until somebody beats the player.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub struct Evening {
    pub wins: usize,
    pub points: u32,
    pub cards: Vec<String>,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// The pointer is there, on the table.
    Point(Vec2),
    Press,
    Release,
    /// Keys and sticks: through the hand, and from cell to cell.
    Way(Vec2),
    /// Take the card, or play it on the cell that is aimed at.
    Choose,
    Drop,
    /// End the turn.
    End,
    /// For a script: `send {play: {card: mouse, at: [3, 2]}}`.
    Play {
        card: String,
        at: Cell,
    },
    Ease(usize),
    Menu(menus::Command),
}

impl Game for State {
    const NAME: &str = "cards";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Holm".into();
        settings.tables.push(&CARDS);
        settings.tables.push(&TUNE);
        let keys = &mut settings.bindings;
        keys.action("take", ["mouse left"]).label("take", "Take and play a card");
        keys.action("choose", ["enter", "space", "pad south"]).label("choose", "Choose");
        keys.action("drop", ["mouse right", "backspace", "x", "pad east"]).label("drop", "Put the card back");
        keys.action("end", ["e", "tab", "pad north"]).label("end", "End the turn");
        keys.axis("right", ["a/d", "left/right", "pad left x", "pad left/pad right"]).label("right", "Left/Right");
        keys.axis("up", ["s/w", "down/up", "pad left y", "pad down/pad up"]).label("up", "Down/Up");
        settings.theme = Some(&super::show::THEME);
        menus::settings(settings);
    }
    fn types(types: &mut Types) {
        crate::kit::types(types);
        duels::types(types);
        super::show::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let file = start.scene.take();
        let mut menus = Menus::default();
        if let Some(file) = &file {
            start.scene = Some(start.world().files::<Foe>().find(file)?.title.clone());
            menus = Menus::new(start);
            start.scene = None;
        } else {
            menus.transition.reveal();
        }
        menus.levels = duels::list(&start.world());
        let mut state = Self {
            world: start.world(),
            menus,
            random: start.random.clone(),
            duel: Duel::default(),
            foe: String::new(),
            queue: Queue::default(),
            focus: None,
            held: false,
            aim: None,
            look: None,
            pointer: Vec2::ZERO,
            taken: Vec2::ZERO,
            keys: false,
            way: (Vec2::ZERO, 0),
            moved: false,
            known: Vec::new(),
            counted: [0; 2],
            gifts: Vec::new(),
            gift: None,
            speech: (String::new(), 0.),
            ease: start.kept("ease").unwrap_or(1),
            evening: Evening::default(),
        };
        let won = start.kept("cards").unwrap_or_default();
        state.enter(start, file.as_deref(), won)?;
        Ok(state)
    }

    fn step(&mut self, step: &mut Step<Command>) {
        let mut way = Vec2::ZERO;
        for command in step.commands {
            self.keys = match command {
                Command::Way(_) | Command::Choose => true,
                Command::Point(_) | Command::Press => false,
                _ => self.keys,
            };
            self.look = self.look.filter(|_| !self.keys);
            match command {
                Command::Menu(command) => {
                    if matches!(
                        command,
                        menus::Command::Again | menus::Command::Retry | menus::Command::Yes | menus::Command::Entry(_)
                    ) {
                        self.evening = Evening::default();
                    }
                    self.menus.obey(command, step);
                }
                Command::Ease(ease) => {
                    self.ease = (*ease).min(TUNE.ease.len() - 1);
                    step.keep("ease", self.ease);
                }
                _ if self.menus.is_paused() || self.menus.is_over() => {}
                Command::Point(at) => self.point(*at),
                Command::Press => self.press(step),
                Command::Release => {
                    if self.held && self.pointer.distance_to(self.taken) > 0.5 {
                        self.use_card(step);
                    }
                }
                Command::Way(to) => way = *to,
                Command::Choose => self.choose(step),
                Command::Drop => self.put_back(step),
                Command::End if self.is_turn() => {
                    self.put_back(step);
                    step.sound("confirm", ());
                    self.queue.skip_all();
                    self.end_turn();
                }
                Command::End => self.queue.skip(),
                Command::Play { card, at } => {
                    if let Some(index) = self.duel.sides[YOU].hand.iter().position(|one| one == card) {
                        self.play(index, *at);
                    }
                }
            }
        }
        if self.menus.step(&mut self.world, step) {
            let playing = &self.menus.playing;
            let all = duels::all(&step.start(0, None).world());
            let file = all.iter().find(|(_, foe)| foe.title == *playing).map(|(name, _)| name.clone());
            // The evening goes on with the next one at the table.
            let next = self.is_evening().then(|| all[self.evening.wins % all.len()].0.clone());
            let won = step.kept("cards").unwrap_or_default();
            if let Err(fault) = self.enter(&step.start(0, None), next.or(file).as_deref(), won) {
                step.fault(fault);
            }
            self.world.all::<Transform2>().for_each(|(entity, _)| step.cut(entity));
        }
        // The brown of the table.
        self.menus.transition.color = Color::hex(0x24140dff);
        if self.menus.is_paused() && !self.menus.playing.is_empty() && self.menus.page != menus::Page::End {
            return;
        }
        self.walk(step, way);
        self.speech.1 -= step.seconds;
        let mut queue = std::mem::take(&mut self.queue);
        queue.play(step.seconds, |told, at| self.show(step, told, at));
        self.queue = queue;
        if !self.queue.is_busy() {
            self.go_on(step);
        }
        self.move_all(step);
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
    fn mouse(&self) -> Mouse {
        Mouse::Visible
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if !self.menus.controls(input, send, Command::Menu) {
            return;
        }
        let pointer = input.pointer2();
        if pointer.distance_to(self.pointer) > 0.001 {
            send.push(Command::Point(pointer));
        }
        let way = Vec2::new(input.axis("right"), input.axis("up"));
        send.extend((way.length() > 0.4).then_some(Command::Way(way)));
        send.extend(input.pressed("take").then_some(Command::Press));
        send.extend(input.released("take").then_some(Command::Release));
        send.extend(input.pressed("choose").then_some(Command::Choose));
        send.extend(input.pressed("drop").then_some(Command::Drop));
        send.extend(input.pressed("end").then_some(Command::End));
    }
    fn draw(&self, frame: &mut Frame) {
        if !self.menus.playing.is_empty() {
            self.draw_table(frame);
        }
    }
    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        self.pages(ui, send);
    }

    /// The bots know the rules: they think like a foe, and their skill says how well.
    fn playtest(&self, bot: &mut Bot) {
        bot.won(self.menus.is_over() && self.duel.winner() == YOU);
        bot.lost(self.menus.is_over() && self.duel.winner() == FOE);
        bot.progress(self.duel.round);
        bot.value("cells", self.duel.isle.held(YOU));
        bot.value("cells of the foe", self.duel.isle.held(FOE));
        if self.menus.page == menus::Page::Title {
            return bot.click("title/entries/play");
        }
        if self.menus.is_open() || self.queue.is_busy() || self.menus.is_over() {
            return bot.wait();
        }
        bot.plan(|bot| {
            let place = |pile: &str, index: usize| {
                let card = cards::cards(&self.world, self.pile(pile)).get(index).copied();
                card.and_then(|card| self.world.get::<cards::Card>(card)).map(|card| card.way.at)
            };
            if !self.gifts.is_empty() {
                place("gifts", 0).into_iter().for_each(|at| bot.aim(at));
                return bot.press("take");
            }
            match (Mind { errs: 0., care: 0.5 }).think(&self.duel, &mut bot.random().clone()) {
                Some((index, at)) if self.held && self.focus == Some(index) => {
                    bot.aim(board::middle(&self.world, at));
                    if self.aim == Some(at) {
                        bot.press("take");
                    }
                }
                Some(_) if self.held => bot.press("drop"),
                Some((index, _)) => {
                    place("hand", index).into_iter().for_each(|at| bot.aim(at));
                    if self.focus == Some(index) {
                        bot.press("take");
                    }
                }
                None => bot.press("end"),
            }
        });
    }
}

impl State {
    /// A duel from its beginning, or without a file one that plays by itself behind the title.
    fn enter(&mut self, start: &Start, file: Option<&str>, won: BTreeMap<String, String>) -> Result<()> {
        self.world = start.load("table")?;
        self.menus.levels = duels::list(&self.world);
        let all = duels::all(&self.world);
        self.foe = file.unwrap_or(&all[1 % all.len()].0).into();
        let foe = self.world.files::<Foe>().find(&self.foe)?.clone();
        if !self.is_evening() {
            self.evening = Evening::default();
        }
        let mut deck: Vec<String> = duels::cards(&TUNE.deck);
        deck.extend(if self.is_evening() { self.evening.cards.clone() } else { won.into_values().collect() });
        self.random = Random::new(self.random.bits() ^ start.random.clone().bits());
        let decks = [deck, duels::cards(&foe.deck)];
        self.duel = Duel::new(&foe.rows, foe.rounds, foe.tide, decks, &mut self.random);
        if file.is_some() {
            let climbs = (self.evening.wins as f64 * TUNE.climb) as i32;
            self.duel.sides[FOE].more = foe.more + self.ease().more + climbs;
        }
        (self.queue, self.speech, self.gift) = (Queue::default(), (String::new(), 0.), None);
        (self.focus, self.held, self.aim, self.look) = (None, false, None, None);
        (self.moved, self.counted) = (false, [0; 2]);
        self.gifts.clear();
        self.lay(&foe);
        if file.is_some() {
            self.speech = (foe.says.hello.clone(), 4.);
        }
        let mut told = Vec::new();
        self.duel.begin(&mut told);
        self.tell(told);
        Ok(())
    }
    pub fn is_evening(&self) -> bool {
        self.menus.mode == "evening"
    }
    pub fn foe(&self) -> Foe {
        self.world.files::<Foe>().get(&self.foe).cloned().unwrap_or_default()
    }
    pub fn ease(&self) -> &'static duels::Ease {
        &TUNE.get().ease[self.ease.min(TUNE.get().ease.len() - 1)]
    }
    pub fn pile(&self, name: &str) -> Entity {
        // A saved game from before a change of `assets/scenes/table.toml` may lack one.
        self.world.find(name).unwrap_or(Entity::from_bits(u64::MAX))
    }
    /// The player can play now.
    pub fn is_turn(&self) -> bool {
        let shown = self.moved || !self.queue.is_busy();
        self.duel.turn == YOU && !self.duel.over && shown && !self.menus.playing.is_empty()
    }

    /// The card under the pointer, or the cell for the one that is held.
    fn point(&mut self, at: Vec2) {
        self.pointer = at;
        if self.held {
            self.aim = self.cell_under(at);
        } else {
            self.focus = self.card_under(at);
        }
        self.look = board::cell_at(&self.world, at).filter(|_| !self.held && self.focus.is_none());
    }
    fn card_under(&self, at: Vec2) -> Option<usize> {
        let pile = self.pile(if self.gifts.is_empty() { "hand" } else { "gifts" });
        let card = cards::at(&self.world, at)?;
        cards::cards(&self.world, pile).iter().position(|one| *one == card)
    }
    fn cell_under(&self, at: Vec2) -> Option<Cell> {
        let index = self.focus?;
        // Of a spell without a cell the whole table is right.
        let anywhere = self.duel.isle.all().next().map(|(cell, _)| cell).filter(|_| at.y > -2.2);
        let all = self.duel.can(index, anywhere) && self.is_for_all(index);
        let cell = if all { anywhere } else { board::cell_at(&self.world, at) };
        cell.filter(|cell| self.duel.can(index, Some(*cell)))
    }
    /// A spell that needs no cell.
    pub fn is_for_all(&self, index: usize) -> bool {
        let card = self.duel.sides[YOU].hand.get(index).map(|name| rules::card(name));
        card.is_some_and(|card| card.strength.is_none() && card.on == rules::On::Table)
    }

    fn press(&mut self, step: &mut Step<Command>) {
        self.taken = self.pointer;
        if !self.held {
            // A finger on a screen was not over anything before.
            self.focus = self.card_under(self.pointer);
            if self.focus.is_none() {
                return self.queue.skip();
            }
            return self.choose(step);
        }
        let other = self.card_under(self.pointer).filter(|_| self.aim.is_none());
        if other.is_some() && other != self.focus {
            (self.held, self.focus) = (false, other);
            return self.choose(step);
        }
        self.use_card(step);
    }
    /// The held card goes where it is aimed at, or back.
    fn use_card(&mut self, step: &mut Step<Command>) {
        match self.focus.zip(self.aim) {
            Some((index, at)) => self.play(index, at),
            None => {
                if self.pointer.y > -2.2 {
                    step.sound("refuse", ());
                }
                self.put_back(step);
            }
        }
    }
    fn choose(&mut self, step: &mut Step<Command>) {
        if self.queue.is_busy() && !self.is_turn() {
            return self.queue.skip();
        }
        if !self.gifts.is_empty() {
            return self.take_gift(step);
        }
        if self.held && self.aim.is_some() {
            return self.use_card(step);
        }
        let Some(index) = self.focus.filter(|_| self.is_turn()) else {
            self.focus = Some(0);
            return;
        };
        if !self.duel.can(index, None) {
            step.sound("refuse", ());
            if let Some(card) = cards::cards(&self.world, self.pile("hand")).get(index) {
                cards::nudge(&mut self.world, *card, Vec2::new(0.4, 0.));
            }
            return;
        }
        step.sound("select", ());
        self.held = true;
        self.aim = self.cell_under(self.pointer).filter(|_| !self.keys);
        if self.keys {
            // For keys: where it does most.
            let gain = |at: &Cell| {
                let (mut isle, mut told) = (self.duel.isle.clone(), Vec::new());
                isle.play(&self.duel.sides[YOU].hand[index], YOU, *at, &mut told);
                isle.held(YOU) - isle.held(FOE)
            };
            let cells = self.duel.isle.cells(rules::card(&self.duel.sides[YOU].hand[index]), YOU);
            self.aim = self.aim.or(cells.into_iter().max_by_key(gain));
        }
    }
    fn put_back(&mut self, step: &mut Step<Command>) {
        if self.held {
            step.sound("back", ()).volume = 0.6;
        }
        (self.held, self.aim) = (false, None);
    }
    fn walk(&mut self, step: &mut Step<Command>, way: Vec2) {
        let way = if way.x.abs() > way.y.abs() { Vec2::new(way.x.signum(), 0.) } else { Vec2::new(0., way.y.signum()) };
        let way = if step.commands.iter().any(|one| matches!(one, Command::Way(_))) { way } else { Vec2::ZERO };
        let ticks = if self.way.0 == way { self.way.1 + 1 } else { 0 };
        self.way = (way, if way == Vec2::ZERO { 0 } else { ticks });
        if way == Vec2::ZERO || !(ticks == 0 || ticks > 20 && ticks.is_multiple_of(8)) {
            return;
        }
        if self.held {
            let index = self.focus.unwrap_or(0);
            let cells = self.duel.isle.cells(rules::card(&self.duel.sides[YOU].hand[index]), YOU);
            let from = self.aim.map_or(Vec2::ZERO, |at| board::middle(&self.world, at));
            let far = |at: &Cell| {
                let to = board::middle(&self.world, *at) - from;
                let ahead = to.dot(way);
                (ahead > 0.2).then(|| ahead + (to - way * ahead).length() * 2.2)
            };
            let next = cells.iter().filter_map(|at| Some((far(at)?, *at))).min_by(|a, b| a.0.total_cmp(&b.0));
            match next {
                Some((_, at)) => {
                    self.aim = Some(at);
                    step.sound("blip", ()).volume = 0.6;
                }
                None if way.y < 0. => self.put_back(step),
                None => {}
            }
        } else if way.y > 0. {
            self.choose(step);
        } else if way.x != 0. {
            let pile = self.pile(if self.gifts.is_empty() { "hand" } else { "gifts" });
            let count = cards::cards(&self.world, pile).len();
            let next = self.focus.map_or(0, |at| (at + count).saturating_add_signed(way.x as isize) % count.max(1));
            self.focus = (count > 0).then_some(next);
            step.sound("blip", ()).volume = 0.6;
        }
    }

    fn play(&mut self, index: usize, at: Cell) {
        // What was played before lies at once: the hand that is seen has to be that of the rules.
        self.queue.skip_all();
        let mut told = Vec::new();
        self.duel.play(index, at, &mut told);
        self.tell(told);
        self.moved = self.duel.turn == YOU;
        (self.focus, self.held, self.aim) = (None, false, None);
    }
    fn end_turn(&mut self) {
        let mut told = Vec::new();
        self.duel.end_turn(&mut told);
        self.tell(told);
        self.moved = false;
    }

    /// Everything was shown. What comes next?
    fn go_on(&mut self, step: &mut Step<Command>) {
        let alone = self.menus.playing.is_empty();
        if !self.duel.over {
            if self.duel.turn == FOE || alone {
                let ease = if alone { 0. } else { self.ease().errs };
                let mind = self.foe().mind;
                let mind = Mind { errs: (mind.errs + ease).max(0.), ..mind };
                match mind.think(&self.duel, &mut self.random) {
                    Some((index, at)) => self.play(index, at),
                    None => self.end_turn(),
                }
                self.queue.pause(if alone { 0.6 } else { 0.15 });
            }
        } else if alone {
            if let Err(fault) = self.enter(&step.start(0, None), None, BTreeMap::new()) {
                step.fault(fault);
            }
        } else if !self.menus.is_over() {
            self.finish(step);
        }
    }
    fn finish(&mut self, step: &mut Step<Command>) {
        let [you, foe] = [YOU, FOE].map(|side| self.duel.isle.held(side));
        let other = self.foe();
        // With as many cells the stronger ones count.
        let score = match () {
            () if you == foe && self.duel.winner() == YOU => format!("Both hold {you}, and yours are stronger."),
            () if you == foe => format!("Both hold {you}, and those of {} are stronger.", other.name),
            () => format!("You hold {you}, and {} holds {foe}.", other.name),
        };
        if self.duel.winner() == FOE {
            if self.is_evening() {
                let Evening { wins, points, .. } = std::mem::take(&mut self.evening);
                let best = step.kept::<u32>("evening").unwrap_or(0);
                step.keep("evening", best.max(points));
                let text = match () {
                    () if points > best => "Your best evening so far.".into(),
                    () if best > 0 => format!("Your best is {best}."),
                    () => score,
                };
                let outcome = Outcome::new().title("The candle is out").text(text);
                return self.menus.lose(step, outcome.count("Foes beaten", wins as f64).score(points));
            }
            self.menus.lose(step, Outcome::new().text(score));
        } else if let Some(gift) = self.gift.clone() {
            if self.is_evening() {
                self.evening.wins += 1;
                self.evening.points += 10 + (you - foe).max(0) as u32;
                self.evening.cards.push(gift);
                return self.menus.obey(&menus::Command::Again, step);
            }
            let stars = 1 + u32::from(you >= foe + 3) + u32::from(you >= foe + 7);
            let card = &rules::card(&gift).name;
            let more = if stars < 3 { " Seven more than the foe are three stars." } else { "" };
            let mut outcome = Outcome::new().text(format!("{score} {card} is in your deck now.{more}")).stars(stars);
            if self.menus.levels.last().is_some_and(|last| last.name == self.menus.playing) {
                outcome = outcome
                    .title("Nobody is left")
                    .text("You have beaten them all. The long evening waits on the title.");
            }
            self.menus.win(step, outcome);
        } else if self.gifts.is_empty() {
            let mut gifts = other.gifts;
            self.random.shuffle(&mut gifts);
            gifts.truncate(3);
            self.offer(step, gifts);
        }
    }
    fn take_gift(&mut self, step: &mut Step<Command>) {
        let Some(gift) = self.focus.and_then(|index| self.gifts.get(index)).cloned() else {
            self.focus = Some(0);
            return;
        };
        if !self.is_evening() {
            // One for each foe: whoever wins again changes the card.
            let mut won: Won = step.kept("cards").unwrap_or_default();
            won.insert(self.foe.clone(), gift.clone());
            step.keep("cards", won);
        }
        self.gift = Some(gift);
        self.put_gifts_away(step);
        self.queue.pause(0.8);
    }
}
/// The card that was won from each foe.
type Won = BTreeMap<String, String>;
