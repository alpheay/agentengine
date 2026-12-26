//! Judges a game as somebody would who plays it for the first time: what looks unfinished, cannot be read, makes no
//! sound, does not move, or hides the player.
//!
//! While the game is played, only what the player does is written down. Afterwards the same ticks are computed once
//! more, and each judge looks at them in peace. So a judge can take its time, draw a picture twice, or try what another
//! key would have done, and nothing of it changes the game.
pub(crate) mod alone;
mod art;
mod ask;
mod events;
pub(crate) mod eye;
mod ground;
mod hands;
mod look;
#[cfg(not(feature = "packaged"))]
pub(crate) mod lookdev;
mod sheet;
mod solid;
mod sources;
#[cfg(test)]
mod tests;
mod text;
mod time;
mod words;

use crate::game::Game;
use crate::host::{Host, known, whole};
use crate::tape::{self, Tape};
use agentengine_core::{Fault, Result};
use agentengine_reflect::{Value, json};
pub(crate) use events::says;
#[cfg(not(feature = "packaged"))]
pub use lookdev::{Change, Check, Lookdev};
use sources::Sources;
use std::collections::BTreeSet;

/// What is wrong with a game, found by [`Play::critic`](crate::Play::critic) and `agentengine critic`. It prints as a
/// short report.
///
/// ```no_run
/// # use agentengine_game::prelude::*;
/// # fn test<G: Game>() -> Result<()> {
/// let mut play = Play::<G>::new(1)?;
/// let critique = play.critic(|play| {
///     play.hold("right").step(120);
///     play.press("jump").step(60);
/// })?;
/// println!("{critique}");
/// critique.check()?; // A fault with all that is bad.
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug, Default)]
pub struct Critique {
    /// What hurts the game most comes first.
    pub flaws: Vec<Flaw>,
    /// What no program can judge: look at the pictures and answer them.
    pub questions: Vec<String>,
    /// The first and the last tick.
    pub ticks: [u64; 2],
    /// Of the picture. All places are in one of this size.
    pub size: [u32; 2],
    /// What was seen, for the questions: names of figures, sounds, states and texts.
    pub(crate) facts: Facts,
}

/// What a flaw is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Topic {
    /// What the game itself tells: missing files, wrong names, warnings of the log.
    Errors,
    /// Figures, things and ground that only stand in for real ones, the title and the icon.
    Art,
    /// What has to be read.
    Text,
    Sound,
    Animation,
    /// What `agentengine motion` measures.
    Motion,
    Camera,
    /// Pictures and ticks that take too long.
    Speed,
    /// Whether the picture is too dark, too bright or always the same.
    Picture,
    /// Things that float, sink or can be walked through.
    World,
    /// Menus and settings.
    Menu,
    /// Keys that do nothing.
    Keys,
}
impl Topic {
    pub const ALL: [Self; 12] = [
        Self::Errors,
        Self::Art,
        Self::Text,
        Self::Sound,
        Self::Animation,
        Self::Motion,
        Self::Camera,
        Self::Speed,
        Self::Picture,
        Self::World,
        Self::Menu,
        Self::Keys,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Errors => "errors",
            Self::Art => "art",
            Self::Text => "text",
            Self::Sound => "sound",
            Self::Animation => "animation",
            Self::Motion => "motion",
            Self::Camera => "camera",
            Self::Speed => "speed",
            Self::Picture => "picture",
            Self::World => "world",
            Self::Menu => "menu",
            Self::Keys => "keys",
        }
    }
}

/// Something that somebody would criticise.
#[derive(Clone, Debug, PartialEq)]
pub struct Flaw {
    pub about: Topic,
    /// In a word or two: `placeholder`, `faint`, `silent`, `floats` and so on.
    pub fault: String,
    /// How much it takes from the game if it is so, from 0 to 1.
    pub weight: f64,
    /// How sure it is that it is so, from 0 to 1.
    pub sure: f64,
    /// Whose fault it is: an entity, a widget or a key. Empty for the whole game.
    pub entity: String,
    /// Others with the same fault.
    pub others: Vec<String>,
    /// When it could be seen first.
    pub tick: u64,
    /// Left, top, width and height in the picture of that tick.
    pub at: Option<[i32; 4]>,
    /// The size of the window in which it is so, if it is not the one of the game. `at` is a place in its picture.
    pub window: Option<[u32; 2]>,
    /// It is only so in a language with longer words.
    pub longer: bool,
    /// The file and the line that it comes from, if that is known.
    pub place: String,
    pub what: String,
    pub fix: String,
    /// Words that find a ready piece: `agentengine kits WORDS`. Empty when none would help.
    pub seek: String,
}

/// From here on it is bad and not a note.
const BAD: f64 = 0.4;
/// What is less sure than this is never called bad.
const SURE: f64 = 0.6;

impl Flaw {
    fn new(about: Topic, fault: &str, weight: f64, sure: f64) -> Self {
        Self {
            about,
            fault: fault.to_owned(),
            weight,
            sure,
            entity: String::new(),
            others: Vec::new(),
            tick: 0,
            at: None,
            window: None,
            longer: false,
            place: String::new(),
            what: String::new(),
            fix: String::new(),
            seek: String::new(),
        }
    }
    fn of(mut self, entity: impl Into<String>) -> Self {
        self.entity = entity.into();
        self
    }
    fn at(mut self, tick: u64, rect: Option<[i32; 4]>) -> Self {
        (self.tick, self.at) = (tick, rect);
        self
    }
    fn what(mut self, what: impl Into<String>) -> Self {
        self.what = what.into();
        self
    }
    fn fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = fix.into();
        self
    }
    fn seek(mut self, words: impl Into<String>) -> Self {
        self.seek = words.into();
        self
    }

    /// `false` for a note: it is small, or it can be meant like that.
    pub fn is_bad(&self) -> bool {
        self.weight >= BAD && self.sure >= SURE
    }
    fn counts(&self) -> f64 {
        self.weight * self.sure
    }
    /// Of the entity without its number: `coin-12` is a `coin`.
    fn kind(&self) -> &str {
        kind(&self.entity)
    }
}

/// A name without the number that makes it the only one.
fn kind(name: &str) -> &str {
    let end = name.trim_end_matches(|c: char| c.is_ascii_digit());
    if end.len() < name.len() { end.trim_end_matches(['-', '_', ' ']) } else { name }
}

/// What was seen beside the flaws.
#[derive(Clone, Debug, Default)]
pub(crate) struct Facts {
    /// The title of the game.
    pub title: String,
    pub flat: bool,
    pub player: String,
    /// Kinds of figures beside the player.
    pub figures: Vec<String>,
    /// Kinds of other things that can be seen.
    pub things: Vec<String>,
    pub states: Vec<String>,
    pub sounds: Vec<String>,
    pub music: Vec<String>,
    /// What was pressed or sent.
    pub inputs: Vec<String>,
    /// Pages of the interface, by what they are called.
    pub pages: Vec<String>,
    /// The page of the menus that lay over the whole run, if the game never got further.
    pub only: String,
    /// Kinds of figures that can die, and none of them has.
    pub alive: BTreeSet<String>,
    /// Ticks of moments worth a look, with what they show.
    pub moments: Vec<(u64, String)>,
}

/// The flaws that were found, each once.
#[derive(Clone, Debug, Default)]
pub(crate) struct Flaws(Vec<Flaw>);
impl Flaws {
    /// The same fault of another coin only adds a name. Settings are forgotten together, whatever they are called.
    fn add(&mut self, flaw: Flaw) {
        let same = |old: &&mut Flaw| {
            old.about == flaw.about
                && old.fault == flaw.fault
                && (old.kind() == flaw.kind() || flaw.fault == "forgets")
                && old.seek == flaw.seek
        };
        match self.0.iter_mut().find(same) {
            Some(old) => {
                if flaw.entity != old.entity && !old.others.contains(&flaw.entity) {
                    old.others.push(flaw.entity);
                }
            }
            None => self.0.push(flaw),
        }
    }
}

/// Who looks at what, so that several copies of the game can share the work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// The pictures and the state.
    Look,
    /// What other keys, menus and settings would do.
    Hands,
    /// How long everything takes. For an idle computer, so it comes last.
    Time,
}
impl Part {
    pub const ALL: [Self; 3] = [Self::Look, Self::Hands, Self::Time];
    pub fn name(self) -> &'static str {
        match self {
            Self::Look => "look",
            Self::Hands => "hands",
            Self::Time => "time",
        }
    }
}

impl Critique {
    /// Whether nothing is bad. Notes are allowed.
    pub fn is_good(&self) -> bool {
        !self.flaws.iter().any(Flaw::is_bad)
    }
    /// A fault that tells all that is bad, for a test.
    pub fn check(&self) -> Result<()> {
        if self.is_good() { Ok(()) } else { Err(Fault::new(format!("the critic is not content\n{self}"))) }
    }
    /// The heaviest flaw of a topic.
    pub fn find(&self, about: Topic) -> Option<&Flaw> {
        self.flaws.iter().find(|one| one.about == about)
    }
    /// Leave out what is told twice, and put the heaviest first. What cannot be told apart keeps the order of the topics.
    fn tidy(&mut self) {
        // The key for a jump is silent because the jump is.
        let silent: Vec<String> =
            self.flaws.iter().filter(|one| one.fault == "silent").map(|one| one.what.clone()).collect();
        self.flaws
            .retain(|one| one.fault != "silent key" || !silent.iter().any(|what| events::is_told(&one.entity, what)));
        // What reaches out of the picture has its mark where it can be seen.
        for flaw in &mut self.flaws {
            let sides = flaw.window.unwrap_or(self.size);
            let Some(at) = &mut flaw.at else { continue };
            for i in 0..2 {
                let side = (sides[i] as i32).max(8);
                let from = at[i].clamp(0, side - 8);
                let to = at[i].saturating_add(at[i + 2]).clamp(from + 8, side);
                (at[i], at[i + 2]) = (from, to - from);
            }
        }
        self.flaws.sort_by(|a, b| {
            let bad = b.is_bad().cmp(&a.is_bad());
            bad.then(b.counts().total_cmp(&a.counts())).then((a.about, a.tick).cmp(&(b.about, b.tick)))
        });
    }
}

impl<G: Game> Host<G> {
    /// `critic`: write down what the player does, play by itself, or judge what was played.
    pub(crate) fn critic_verb(&mut self, args: &Value) -> Result<Value> {
        #[cfg(not(feature = "packaged"))]
        if ["limits", "look", "from"].iter().any(|key| !args[key].is_null()) {
            return self.lookdev_verb(args);
        }
        known(args, "critic", &["start", "stop", "alone", "play", "parts", "sheet", "critique", "look"])?;
        if args["stop"] == true {
            return Ok(json!({"playing": self.tape.take().is_none()}));
        }
        // The critic plays without the card, but judges pictures.
        if args["alone"].is_null() && args["play"].is_null() {
            self.can_draw()?;
        }
        if args["start"] == true {
            self.tape = Some(Box::new(Tape::new()));
            return Ok(json!({"playing": true}));
        }
        if !args["alone"].is_null() {
            let ticks = whole(args, "alone", 900)?;
            return Ok(json!({"script": self.play_alone(ticks)?}));
        }
        if let Some(file) = args["play"].as_str() {
            return self.play_recording(std::path::Path::new(file));
        }
        if !args["critique"].is_null() {
            // Several copies of the game have shared the work, and somebody has put it together.
            let critique = Critique::from_value(&args["critique"])?;
            if let Some(file) = args["sheet"].as_str() {
                self.critic_sheet(&critique, std::path::Path::new(file))?;
            }
            return Ok(told(&critique));
        }
        let parts: Vec<Part> = match args["parts"].as_array() {
            Some(list) => list.iter().map(part_of).collect::<Result<_>>()?,
            None => Part::ALL.into(),
        };
        Ok(told(&self.judge(&parts)?))
    }

    /// Play a recording to its end, as if somebody did it now.
    fn play_recording(&mut self, file: &std::path::Path) -> Result<Value> {
        let named = |fault: Fault| fault.at(file.display().to_string(), 0);
        let bytes = std::fs::read(file).map_err(|e| named(e.into()))?;
        let replay = agentengine_sim::Replay::from_bytes(&bytes).map_err(named)?;
        let until = replay.until;
        self.session.play(replay)?;
        while self.session.tick < until && self.session.broken.is_none() {
            self.step();
        }
        Ok(json!({"tick": self.session.tick.0}))
    }

    /// Judge what was played since the tape began.
    pub(crate) fn judge(&mut self, parts: &[Part]) -> Result<Critique> {
        let tape = self.tape.take().ok_or_else(|| {
            Fault::new("nobody has written down what was played").fix("begin with {\"start\": true} and `step`")
        })?;
        let Some(ticks) = tape.ticks() else {
            self.tape = Some(tape);
            return Err(Fault::new("no time has passed, so there is nothing to judge").fix("let the script `step`"));
        };
        let mut critique = Critique { ticks, size: self.size, ..Critique::default() };
        let mut flaws = Flaws::default();
        let mut sources = Sources::read(self);
        for session in tape.starts().chain([&self.session]) {
            session.world().into_iter().for_each(|world| sources.learn(world));
        }
        for part in parts {
            let done = match part {
                Part::Look => self.judge_looks(&tape, &sources, &mut flaws, &mut critique.facts),
                Part::Hands => self.judge_hands(&tape, &sources, &mut flaws, &mut critique.facts),
                Part::Time => self.judge_times(&tape, &mut flaws),
            };
            if let Err(fault) = done {
                self.tape = Some(tape);
                return Err(fault);
            }
        }
        self.tape = Some(tape);
        for flaw in &mut flaws.0 {
            if flaw.place.is_empty() {
                flaw.place = sources.entity(&flaw.entity);
            }
        }
        critique.flaws = flaws.0;
        critique.tidy();
        if parts.contains(&Part::Look) {
            critique.questions = ask::questions(&critique);
        }
        Ok(critique)
    }
}

fn told(critique: &Critique) -> Value {
    let mut value = critique.to_value();
    value["text"] = critique.to_string().into();
    value
}

fn part_of(name: &Value) -> Result<Part> {
    let name = name.as_str().unwrap_or_default();
    Part::ALL.into_iter().find(|part| part.name() == name).ok_or_else(|| {
        Fault::new(format!("the critic has no part `{name}`"))
            .fix(agentengine_reflect::closest(name, Part::ALL.into_iter().map(Part::name)))
    })
}
