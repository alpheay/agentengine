//! The step `bot` of a script: for some time a bot plays the game that runs, up to a real fight or through it.
//!
//! It thinks in a copy of the game, on threads of its own, and its moves come back here. The game plays them as if somebody
//! had pressed the keys, so films, recordings and `back` know them like all others. The bot stays when its time is over:
//! the next `bot` goes on with what it has learned, from the state that is there then.
use super::diary::Diary;
use super::explore::{Explorer, Shared};
use super::heads::{Closing, Heads};
use super::moves::{Move, Name};
use super::rules::Rules;
use super::runner::{Moment, Pulse, Runner, begin};
use super::sense::Paths;
use super::skill::{Play, SKILLS, Worth, skill};
use super::{FOREVER, marks};
use crate::base::Common;
use crate::crash::guard;
use crate::game::{Game, Mouse};
use crate::host::{Host, known, whole};
use crate::last::seconds;
use crate::player::Profile;
use agentengine_core::{Fault, Result, Tick, Vec2};
use agentengine_reflect::{Value, json};
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

/// So many copies of the bot help it to think.
const HELPERS: usize = 5;
/// So many lines tell what happened.
const LINES: usize = 12;
/// No part of an answer takes longer, so that a window shows the game meanwhile.
const PART: Duration = Duration::from_millis(50);
/// An hour. Nobody waits for more.
const LONGEST: u64 = 216_000;
const STACK: usize = 32 << 20;

/// From where on it shall play, and for how long.
struct Round<G: Game> {
    start: Arc<Moment<G>>,
    ticks: u32,
    news: Sender<News>,
}

enum News {
    Moves(Batch),
    /// The bot does nothing more in this round.
    Over(Result<()>),
}
/// What the hands do next, and the hash of the state to which that leads.
struct Batch {
    moves: Vec<Move>,
    hash: u64,
    /// [`Game::playtest`] has said what a player would do.
    planned: bool,
}

/// The bot, as the game sees it.
pub struct Guest<G: Game> {
    rounds: Sender<Round<G>>,
    pulses: Vec<Arc<Pulse>>,
    rules: Rules,
    paths: Arc<RwLock<Paths>>,
    skill: usize,
    seed: u64,
    /// The tick at which it has stopped, and how often the state had been changed from outside then.
    left: (Tick, u32),
    turn: Option<Turn>,
}

/// The time for which it plays now.
struct Turn {
    news: Receiver<News>,
    /// With the last move of each batch comes the hash of the state after it.
    moves: VecDeque<(Move, Option<u64>)>,
    hands: Move,
    pointer: Vec2,
    /// Where the pointer was before, on the canvas.
    rest: Vec2,
    /// The settings of the player, who gets them back too.
    settings: Profile,
    /// What it has moved. The keys get these back.
    axes: Vec<Name>,
    count: u32,
    done: u32,
    /// Won and lost at the last tick. Whoever goes on after the end does not end again at once.
    was: (bool, bool),
    planned: bool,
    /// The bot does nothing more.
    over: bool,
    /// So often it had to think anew, because the game was not where it should be.
    astray: u32,
    diary: Diary,
}

impl<G: Game> Guest<G> {
    fn new(host: &Host<G>, skill: usize, seed: u64) -> Result<Self> {
        let (rules, paths) = marks::<G>(&host.session.state.game, Rules::default());
        let all = std::thread::available_parallelism().map_or(4, usize::from);
        let helpers = (all / 2).saturating_sub(1).min(HELPERS);
        let pulses: Vec<Arc<Pulse>> = (0..=helpers).map(|_| Arc::default()).collect();
        let (sender, rounds) = channel();
        let mind = Mind {
            common: host.session.base().common(),
            rules: rules.clone(),
            paths: paths.clone(),
            size: host.size,
            skill,
            seed,
            pulses: pulses.clone(),
        };
        let tables = crate::tuning::apart();
        std::thread::Builder::new().name("bot".into()).stack_size(STACK).spawn(move || {
            crate::tuning::go_on_with(tables);
            mind.think(&rounds);
        })?;
        Ok(Self { rounds: sender, pulses, rules, paths, skill, seed, left: Default::default(), turn: None })
    }

    fn begin(&mut self, host: &mut Host<G>, count: u32) -> Result<()> {
        // Nothing is open or half typed in the interface of its copy.
        host.menu = crate::menu::Menu::default();
        let mut diary = Diary::new(host, self.paths.clone(), None);
        diary.begins = host.session.tick.0;
        let said = diary.look(host, &self.rules);
        let was = (said.won == Some(true), said.lost == Some(true));
        let (hands, pointer) = (Move::default(), host.pixels_of_pointer());
        self.turn = Some(Turn {
            news: self.ask(host, &hands, pointer, count)?,
            moves: VecDeque::new(),
            hands,
            pointer,
            rest: host.session.controls.pointer(),
            settings: host.session.player.profile.clone(),
            axes: Vec::new(),
            count,
            done: 0,
            was,
            planned: false,
            over: false,
            astray: 0,
            diary,
        });
        Ok(())
    }
    /// The bot shall think from the present state on.
    fn ask(&self, host: &Host<G>, hands: &Move, pointer: Vec2, ticks: u32) -> Result<Receiver<News>> {
        let (news, receiver) = channel();
        let start = Arc::new(Moment::of(host, hands.clone(), pointer));
        self.rounds.send(Round { start, ticks, news }).map_err(|_| gone())?;
        Ok(receiver)
    }

    /// Go on until the time is over, and then tell it. `None` if `until` comes first.
    fn play(&mut self, host: &mut Host<G>, until: Option<Instant>) -> Result<Option<Value>> {
        let Some(mut turn) = self.turn.take() else {
            return Err(Fault::new("no bot plays at the moment").fix("`bot 10s` lets one play"));
        };
        let end = match self.go_on(host, &mut turn, until) {
            Ok(End::NotYet) => {
                self.turn = Some(turn);
                return Ok(None);
            }
            end => end,
        };
        turn.let_go(host);
        self.left = (host.session.tick, host.session.edits);
        let why = match end? {
            End::Because(why) => Some(why),
            _ => None,
        };
        Ok(Some(self.tell(host, turn, why)))
    }

    fn go_on(&self, host: &mut Host<G>, turn: &mut Turn, until: Option<Instant>) -> Result<End> {
        while turn.done < turn.count {
            if until.is_some_and(|until| Instant::now() >= until) {
                return Ok(End::NotYet);
            }
            let Some((one, hash)) = turn.moves.pop_front() else {
                if turn.over {
                    return Ok(End::Time);
                }
                self.listen(turn)?;
                continue;
            };
            let now = Move { ticks: 1, ..one.clone() };
            for (name, _) in &one.axes {
                if !turn.axes.contains(name) {
                    turn.axes.push(name.clone());
                }
            }
            // What a widget refuses has no effect here, and had none in the copy.
            let _refused = guard(|| begin(host, &mut turn.hands, &mut turn.pointer, &now, &mut 0))?;
            turn.diary.hands(&now);
            host.step();
            if let Some(fault) = &host.session.broken {
                return Err(fault.clone());
            }
            turn.done += 1;
            let said = turn.diary.look(host, &self.rules);
            let is = (said.won == Some(true), said.lost == Some(true));
            let was = std::mem::replace(&mut turn.was, is);
            if is.0 && !was.0 {
                return Ok(End::Because("won"));
            }
            if is.1 && !was.1 {
                return Ok(End::Because("lost"));
            }
            if host.session.quit {
                return Ok(End::Because("the game ends itself"));
            }
            if one.ticks > 1 {
                turn.moves.push_front((Move { ticks: one.ticks - 1, ..one.after() }, hash));
            } else if turn.done < turn.count && hash.is_some_and(|hash| hash != host.session.hash()) {
                turn.astray += 1;
                turn.over = false;
                turn.moves.clear();
                turn.news = self.ask(host, &turn.hands, turn.pointer, turn.count - turn.done)?;
            }
        }
        Ok(End::Time)
    }

    /// Wait a little for what the bot does next.
    fn listen(&self, turn: &mut Turn) -> Result<()> {
        match turn.news.recv_timeout(Duration::from_millis(10)) {
            Ok(News::Moves(Batch { mut moves, hash, planned })) => {
                turn.planned |= planned;
                let last = moves.pop();
                turn.moves.extend(moves.into_iter().map(|one| (one, None)));
                turn.moves.extend(last.map(|one| (one, Some(hash))));
            }
            Ok(News::Over(done)) => {
                turn.over = true;
                return done;
            }
            Err(RecvTimeoutError::Timeout) if self.pulses.iter().any(|pulse| pulse.lasts(FOREVER)) => {
                let cause = "the bot has met a tick that never ends, in the copy of the game in which it thinks";
                return Err(Fault::new(cause).fix("`agentengine playtest` finds the shortest way to it"));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err(gone()),
        }
        Ok(())
    }

    fn tell(&self, host: &Host<G>, turn: Turn, end: Option<&str>) -> Value {
        let (name, time) = (SKILLS[self.skill].name, seconds(turn.done as usize));
        let how = match end {
            None => format!("has played {time}"),
            Some(how @ ("won" | "lost")) => format!("has {how} after {time}"),
            Some(why) => format!("has played {time}: {why}"),
        };
        let mut text = vec![format!("a bot that is `{name}` {how}")];
        let told = turn.diary.finish(end.unwrap_or("goes on").to_owned(), LINES);
        if end.is_some() || !told.is_quiet() {
            text.extend(told.text());
        }
        if !turn.planned {
            text.push(
                "`Game::playtest` does not say here what a player would do, so the bot only tries keys: \
                 `agentengine describe playtest`"
                    .into(),
            );
        }
        // In a window the copy cannot know which pictures were drawn, and from where.
        if turn.astray > 0 && !host.session.smooth {
            text.push(format!(
                "warning: {} times the same keys have not led to the same state as in the copy in which the bot thinks. \
                 Something counts that is not in the state: `agentengine playtest` looks for it",
                turn.astray
            ));
        }
        json!({
            "steps": turn.done, "end": end, "skill": name, "seed": self.seed, "quiet": text.len() == 1,
            "lines": told.data(), "text": text,
        })
    }
}

/// How a part of the time ends.
enum End {
    NotYet,
    Time,
    Because(&'static str),
}

impl Turn {
    /// The hands are free again, and the keys move what the bot has moved.
    fn let_go<G: Game>(&mut self, host: &mut Host<G>) {
        // It knew these names when they went down.
        for name in std::mem::take(&mut self.hands).held {
            let _ = host.key(&name, false, None);
        }
        for name in std::mem::take(&mut self.axes) {
            let _ = host.session.controls.push(&name, None);
        }
        host.session.settle(&self.settings);
        // A mouse that turns the view is nowhere, and has gone far.
        if host.session.state.game.mouse() == Mouse::Captured {
            host.session.controls.put_pointer(self.rest);
        }
    }
}

fn gone() -> Fault {
    Fault::new("the bot has ended before its time")
}

/// The other side: the bot that thinks.
struct Mind {
    common: Common,
    rules: Rules,
    paths: Arc<RwLock<Paths>>,
    size: [u32; 2],
    skill: usize,
    seed: u64,
    pulses: Vec<Arc<Pulse>>,
}

impl Mind {
    /// Play one round after the other, until nobody asks any more.
    fn think<G: Game>(self, rounds: &Receiver<Round<G>>) {
        let Ok(mut now) = rounds.recv() else { return };
        let shared = Shared::<G>::new(self.common, Vec::new(), self.rules, self.paths, 1, self.pulses.len());
        if let Ok(mut keys) = shared.keys.lock() {
            keys.timeless = true;
        }
        let (worth, heads) = (Worth::default(), Arc::new(Heads::default()));
        let (shared, size, seed) = (&shared, self.size, self.seed.wrapping_mul(31).wrapping_add(self.skill as u64));
        // Each has a game of its own. It begins as a copy, because a new one can take long.
        let sit = |me: usize, start: &Moment<G>| {
            let mut runner = Runner::at(start, shared.base())?;
            runner.host.size = size;
            Ok(Explorer::with(shared, me, runner, seed, Some(self.pulses[me].clone())))
        };
        std::thread::scope(|scope| {
            let _closing = Closing(&heads);
            for me in 1..self.pulses.len() {
                let (tables, heads, start, sit) = (crate::tuning::apart(), heads.clone(), now.start.clone(), &sit);
                let help = move || {
                    crate::tuning::go_on_with(tables);
                    guard(|| sit(me, &start).map(|mut bot| heads.help(&mut bot)))
                };
                // Without its helpers the bot does the same, and needs longer.
                let _ =
                    std::thread::Builder::new().name(format!("bot {me}")).stack_size(STACK).spawn_scoped(scope, help);
            }
            let mut bot = match guard(|| sit(0, &now.start)).and_then(|bot| bot) {
                Ok(bot) => bot,
                Err(fault) => return drop(now.news.send(News::Over(Err(fault)))),
            };
            bot.heads = heads.clone();
            let mut play = None;
            loop {
                let done = guard(|| round(&mut bot, &mut play, &worth, self.skill, &now)).and_then(|done| done);
                bot.follower = None;
                let _ = now.news.send(News::Over(done));
                match rounds.recv() {
                    Ok(next) => now = next,
                    Err(_) => return,
                }
            }
        });
    }
}

fn round<'a, G: Game>(
    bot: &mut Explorer<G>,
    play: &mut Option<Play<'a, G>>,
    worth: &'a Worth,
    skill: usize,
    now: &Round<G>,
) -> Result<()> {
    bot.runner.back_to(&now.start);
    let seen = bot.look_well()?;
    let play = play.get_or_insert_with(|| Play::sit(bot, worth, SKILLS[skill], &seen)).again(seen);
    let news = now.news.clone();
    bot.follower = Some(Box::new(move |moves, runner, planned| {
        let hash = runner.host.session.hash();
        news.send(News::Moves(Batch { moves: moves.to_vec(), hash, planned })).is_ok()
    }));
    play.go(bot, skill, now.ticks, None).map(drop)
}

impl<G: Game> Host<G> {
    /// `bot`: with `ticks` it begins, and without them it goes on. After `ms` it says how far it is. `stop` lets go.
    pub(crate) fn bot_verb(&mut self, args: &Value) -> Result<Value> {
        known(args, "bot", &["ticks", "ms", "skill", "seed", "stop"])?;
        let mut guest = self.guest.take();
        let begins = !args["ticks"].is_null();
        if begins || args["stop"] == true {
            // Somebody went away in the middle.
            if let Some(mut turn) = guest.as_mut().and_then(|guest| guest.turn.take()) {
                turn.let_go(self);
                guest = None;
            }
            if !begins {
                return Ok(Value::Null);
            }
            guest = Some(self.invite(guest, args)?);
        }
        let mut guest = guest.ok_or_else(|| Fault::new("no bot plays at the moment").fix("`bot 10s` lets one play"))?;
        let until = args["ms"].as_u64().map(|ms| Instant::now() + Duration::from_millis(ms).min(PART));
        let told = guest.play(self, until)?;
        let steps = guest.turn.as_ref().map_or(0, |turn| turn.done);
        self.guest = Some(guest);
        Ok(told.unwrap_or_else(|| json!({"steps": steps, "unfinished": true})))
    }

    /// The bot that was here goes on if nobody has touched the game since. Any other has nothing to remember.
    fn invite(&mut self, known: Option<Box<Guest<G>>>, args: &Value) -> Result<Box<Guest<G>>> {
        let (ticks, seed) = (whole(args, "ticks", 0)?, whole(args, "seed", 1)?);
        if ticks == 0 || ticks > LONGEST {
            return Err(Fault::new("`bot` needs a time, an hour at most").fix("such as `bot 10s`, or `bot 600`"));
        }
        let number = args["skill"].as_str().map_or(Ok(SKILLS.len() - 1), skill)?;
        if let Some(fault) = &self.session.broken {
            return Err(fault.clone());
        }
        let (tick, edits) = (self.session.tick, self.session.edits);
        let is_same = |guest: &Guest<G>| (guest.skill, guest.seed, guest.left) == (number, seed, (tick, edits));
        let mut guest = match known.filter(|guest| is_same(guest)) {
            Some(guest) => guest,
            None => Box::new(Guest::new(self, number, seed)?),
        };
        guest.begin(self, ticks as u32)?;
        Ok(guest)
    }
}
