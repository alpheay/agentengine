//! Plays by itself, for a game that nobody has written a script for: it tries on copies what the keys, buttons and
//! things on the screen do, goes where most is new, and leaves the script behind.
use super::events::says;
use super::eye::{belongs, player};
use super::tape::Tape;
use crate::game::Game;
use crate::host::Host;
use crate::motion::record::figures;
use crate::picture::Shot;
use agentengine_animation::Animator;
use agentengine_core::{Result, Vec2};
use agentengine_sprite::SpriteAnimation;
use agentengine_ui::{Act, Role, State, Widget};
use agentengine_world::Transform2;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Display, Formatter};
use std::time::{Duration, Instant};

/// So long it may think, all in all.
const PATIENCE: Duration = Duration::from_millis(5000);
/// Ticks of one try.
const LONG: u64 = 45;
/// Metres that nobody goes in one tick.
const LEAP: f64 = 3.;
/// Tries for each piece of the way.
const TRIES: usize = 14;

/// Buttons that begin a game, the best first.
const BEGIN: [&str; 11] = ["play", "start", "begin", "new", "go", "continue", "resume", "next", "ok", "yes", "skip"];
const NEVER: [&str; 12] =
    ["quit", "exit", "leave", "delete", "reset", "erase", "settings", "options", "credits", "load", "help", "back"];
/// Axes and actions that do not lead anywhere.
const LOOK: [&str; 12] =
    ["look", "turn", "camera", "zoom", "pitch", "yaw", "orbit", "pause", "menu", "quit", "restart", "reset"];
/// For a game that asks for keys and not for actions.
const KEYS: [&str; 14] =
    ["right", "left", "up", "down", "d", "a", "w", "s", "space", "enter", "e", "f", "x", "mouse left"];

/// How a script calls it.
pub(crate) fn quoted(name: &str) -> String {
    let plain = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || "_-/.".contains(c));
    if plain { name.to_owned() } else { format!("{name:?}") }
}

/// One line of the script.
#[derive(Clone, Debug, PartialEq)]
enum Move {
    Act(String),
    Press(String, u64),
    Axis(String, f64),
    Click(Vec2),
    Step(u64),
}
impl Display for Move {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Act(path) => write!(f, "act {} click", quoted(path)),
            Self::Press(name, 1) => write!(f, "press {name:?}"),
            Self::Press(name, ticks) => write!(f, "press {name:?} --for {ticks}"),
            Self::Axis(name, value) => write!(f, "axis {} {value}", quoted(name)),
            Self::Click(at) => write!(f, "click {} {}", at.x, at.y),
            Self::Step(ticks) => write!(f, "step {ticks}"),
        }
    }
}

/// What was met so far.
#[derive(Clone, Default)]
struct Known {
    sounds: BTreeSet<String>,
    states: BTreeSet<String>,
    pages: BTreeSet<String>,
    /// Everything that was written on a page, for games in which nobody walks.
    texts: BTreeSet<String>,
    /// How often the player was where.
    cells: BTreeMap<[i64; 3], u32>,
    kinds: BTreeSet<String>,
    /// How often something was done.
    moves: BTreeMap<String, u32>,
}

impl<G: Game> Host<G> {
    /// Play for about so many ticks, and return the script. The tape has it too.
    pub(super) fn play_alone(&mut self, ticks: u64) -> Result<Vec<String>> {
        self.tape = Some(Box::new(Tape::new()));
        let mut script: Vec<String> = Vec::new();
        let mut known = Known::default();
        let begun = Instant::now();
        self.carry_out(&[Move::Step(20)], &mut script)?;
        // Through the title to the game.
        for _ in 0..4 {
            let Some(path) = self.button()? else { break };
            self.carry_out(&[Move::Act(path), Move::Step(25)], &mut script)?;
        }
        let ends = self.session.tick.0 + ticks;
        self.meet(&mut known, &mut 0.)?;
        let keys = self.working_keys()?;
        let (mut turn, mut way, mut dear) = (0, Vec::new(), Duration::ZERO);
        while self.session.tick.0 < ends && self.session.broken.is_none() && !self.session.quit {
            let tries = self.tries(&keys, turn, &way)?;
            turn += 1;
            // What is left of the time is for all that is still to come.
            let turns = (ends.saturating_sub(self.session.tick.0) / LONG).max(1) as u32;
            let (since, share) = (Instant::now(), PATIENCE.saturating_sub(begun.elapsed()) / turns);
            // A large world takes long to copy. One try alone decides nothing, so its time is kept for the next turn.
            // Then somebody only walks on, or does what was good before.
            let is_known = |moves: &&Vec<Move>| {
                let name = name_of(moves);
                name.is_empty() || known.moves.contains_key(&name)
            };
            let blind = tries.iter().filter(is_known).nth(turn % 2).filter(|_| dear * 2 > share).cloned();
            let tries = blind.map_or(tries, |moves| vec![moves]);
            let choice = tries.len() > 1;
            let mut best: Option<(f64, Vec<Move>)> = None;
            for moves in tries.into_iter().take(TRIES) {
                if !choice {
                    best = Some((0., moves));
                    break;
                }
                if best.is_some() && since.elapsed() > share {
                    break;
                }
                let asked = Instant::now();
                let mut copy = self.session.copy()?;
                let score = self.on_copy(&mut copy, |host| {
                    let who = host.session.world().and_then(player);
                    let name = name_of(&moves);
                    let times = f64::from(known.moves.get(&name).copied().unwrap_or(0));
                    let mut score = if name.is_empty() { 0. } else { 1.5 / (1. + times) - 0.3 * times.min(8.) };
                    let mut known = known.clone();
                    // Half of the way counts too: a jump can end where it began.
                    let count = moves.len();
                    if host.perform(&moves[..count - 1], false)? {
                        score -= 8.;
                    }
                    host.meet(&mut known, &mut score)?;
                    host.perform(&moves[count - 1..], false)?;
                    host.meet(&mut known, &mut score)?;
                    let world = host.session.world();
                    if who.is_some_and(|who| world.is_none_or(|world| !world.contains(who))) {
                        // Dead, or everything begins anew.
                        score -= 4.;
                    }
                    Ok(score)
                });
                dear = asked.elapsed();
                if let Ok(score) = score
                    && best.as_ref().is_none_or(|(old, _)| score > *old)
                {
                    best = Some((score, moves));
                }
            }
            let moves = best.map_or_else(|| vec![Move::Step(LONG)], |(_, moves)| moves);
            *known.moves.entry(name_of(&moves)).or_default() += 1;
            let axes = moves.iter().filter(|one| matches!(one, Move::Axis(_, value) if *value != 0.));
            way = axes.cloned().collect();
            if self.carry_out(&moves, &mut script).is_err() {
                self.carry_out(&[Move::Step(LONG)], &mut script)?;
            }
            self.meet(&mut known, &mut 0.)?;
        }
        // What the player does at the end has time to come to an end.
        self.carry_out(&[Move::Step(30)], &mut script)?;
        Ok(script)
    }

    fn carry_out(&mut self, moves: &[Move], script: &mut Vec<String>) -> Result<()> {
        self.perform(moves, true)?;
        script.extend(moves.iter().map(ToString::to_string));
        Ok(())
    }
    /// `real` moves are watched and written down. `true` if a key has put the player somewhere else at once: it began
    /// the level anew or went to another one, and that is no way to play.
    fn perform(&mut self, moves: &[Move], real: bool) -> Result<bool> {
        let mut leaps = false;
        let place = |host: &Self| {
            let world = host.session.world()?;
            player(world).filter(|who| !world.has::<Transform2>(*who)).map(|who| world.global(who).origin)
        };
        let step = |host: &mut Self| if real { host.step() } else { host.session.step() };
        for one in moves {
            match one {
                Move::Act(path) => drop(self.act(path, Act::Click)?),
                // As the step of the script does it.
                Move::Press(name, ticks) => {
                    let before = place(self);
                    self.key(name, true, None)?;
                    step(self);
                    leaps |= before.zip(place(self)).is_some_and(|(a, b)| (a - b).length() > LEAP);
                    (1..*ticks).for_each(|_| step(self));
                    self.key(name, false, None)?;
                }
                Move::Axis(name, value) => self.session.controls.push(name, Some(*value))?,
                Move::Click(at) => {
                    self.pointer(*at)?;
                    self.key("mouse left", true, None)?;
                    step(self);
                    self.key("mouse left", false, None)?;
                }
                Move::Step(ticks) => (0..*ticks).for_each(|_| step(self)),
            }
        }
        Ok(leaps)
    }

    /// Remember what there is now, and add to the score what was not there before.
    fn meet(&mut self, known: &mut Known, score: &mut f64) -> Result<()> {
        for cue in self.session.sounds.drain(..) {
            if known.sounds.insert(cue.sound.name) {
                *score += 3.;
            }
        }
        self.session.forget_told();
        let page = self.page()?;
        if known.pages.insert(page.shape.clone()) {
            // A page is new, but nobody plays behind it.
            *score += if page.usable().count() > 0 { -1. } else { 1. };
        }
        let new = page.texts().filter(|text| known.texts.insert(text.clone())).count();
        *score += (new as f64 * 0.4).min(2.);
        if self.session.broken.is_some() {
            *score += 50.;
        }
        if self.session.quit {
            *score -= 100.;
        }
        let Some(world) = self.session.world() else { return Ok(()) };
        for (_, animator) in world.all::<Animator>() {
            let layers = animator.layers.values().map(|layer| &layer.state);
            for state in layers.chain([&animator.state]) {
                if known.states.insert(format!("{} {state}", animator.graph)) {
                    *score += 2.5;
                }
            }
        }
        for (_, sprite) in world.all::<SpriteAnimation>() {
            if known.states.insert(sprite.clip.clone()) {
                *score += 2.5;
            }
        }
        for entity in world.entities() {
            if known.kinds.insert(super::kind(&world.label(entity)).to_owned()) {
                *score += 1.;
            }
        }
        if let Some(who) = player(world) {
            let flat = world.has::<Transform2>(who);
            let at = world.global(who).origin;
            let (x, y, z, cell) = if flat {
                let at = agentengine_sprite::global2(world, who).origin;
                (at.x, at.y, 0., crate::motion::record::flat_height(world, who) as f32 * 2.)
            } else {
                (at.x, at.y, at.z, 2.5)
            };
            let cell = [x, y, z].map(|v| (v / cell.max(0.01)).floor() as i64);
            let times = known.cells.entry(cell).or_default();
            *score += 2. / f64::from(1 + *times);
            *times += 1;
            if !flat && y < -30. {
                *score -= 20.;
            }
            // Others are more interesting from near.
            let near = figures(world).into_iter().filter(|(_, own)| *own != who && !belongs(world, *own, who));
            let near = near.map(|(_, own)| (world.global(own).origin - at).length()).fold(f64::MAX, f64::min);
            *score += (1. - near / 20.).clamp(0., 1.);
        }
        Ok(())
    }

    /// The button that goes on, if the player waits before one and cannot do anything else.
    fn button(&mut self) -> Result<Option<String>> {
        let page = self.page()?;
        let all: Vec<_> = page
            .usable()
            .filter(|one| matches!(one.role, Role::Button | Role::MenuItem))
            .filter(|one| !says(&format!("{} {}", one.path.rsplit('/').next().unwrap_or_default(), one.text), &NEVER))
            .collect();
        let named =
            BEGIN.iter().find_map(|word| all.iter().find(|one| says(&format!("{} {}", one.path, one.text), &[word])));
        let focused = all.iter().find(|one| one.is(State::Focused));
        Ok(named.or(focused).map(|one| one.path.clone()))
    }

    /// The actions and axes of the game, or else those keys that change anything.
    fn working_keys(&mut self) -> Result<Vec<String>> {
        let bindings = self.session.controls.bindings();
        let own = bindings.axes().keys().chain(bindings.actions().keys()).cloned();
        let mut all: Vec<String> = own.filter(|name| !says(name, &LOOK)).collect();
        let named = !all.is_empty();
        if !named {
            all = KEYS.map(str::to_owned).into();
        }
        // One of the game can wait for its moment, so it is not asked.
        if named {
            return Ok(all);
        }
        let mut plain = self.session.copy()?;
        (0..12).for_each(|_| plain.step());
        let without = plain.hash();
        let mut working = Vec::new();
        for name in all {
            let mut copy = self.session.copy()?;
            let differs = self.on_copy(&mut copy, |host| {
                host.perform(&[Move::Press(name.clone(), 6), Move::Step(12)], false)?;
                Ok(host.session.hash() != without)
            })?;
            if differs {
                working.push(name);
            }
        }
        Ok(working)
    }

    /// What could be done next. `way` is where the last one has gone.
    fn tries(&mut self, keys: &[String], turn: usize, way: &[Move]) -> Result<Vec<Vec<Move>>> {
        let bindings = self.session.controls.bindings().clone();
        let (axes, actions): (Vec<&String>, Vec<&String>) =
            keys.iter().partition(|name| bindings.axes().contains_key(*name));
        let mut all: Vec<Vec<Move>> = Vec::new();
        let set = |x: f64, y: f64| -> Vec<Move> {
            axes.iter().take(2).zip([x, y]).map(|(name, value)| Move::Axis((*name).clone(), value)).collect()
        };
        let ways: Vec<(f64, f64)> = match axes.len() {
            0 => Vec::new(),
            1 => vec![(1., 0.), (-1., 0.)],
            _ => vec![(0., 1.), (1., 0.), (-1., 0.), (0., -1.), (0.7, 0.7), (-0.7, 0.7), (0.7, -0.7), (-0.7, -0.7)],
        };
        // Something else to do on the way, now early and now late: a gap can be anywhere.
        let with = |mut moves: Vec<Move>, i: usize| {
            if let Some(action) = actions.get(i % actions.len().max(1)) {
                let first = [2, 14, 28][(turn + i / 2) % 3];
                // Many jumps go as high as the key is held.
                let held = if (turn + i).is_multiple_of(2) { 18 } else { 5 };
                moves.extend([Move::Step(first), Move::Press((*action).clone(), held), Move::Step(LONG - first)]);
            } else {
                moves.push(Move::Step(LONG));
            }
            moves
        };
        for (i, (x, y)) in ways.iter().enumerate() {
            all.push([set(*x, *y), vec![Move::Step(LONG)]].concat());
            if i % 2 == turn % 2 || ways.len() <= 2 {
                all.push(with(set(*x, *y), turn + i));
            }
        }
        for i in 0..actions.len().min(4) {
            let action = actions[(turn + i) % actions.len()];
            // A short one, and one that is held.
            let ticks = if (turn + i) % 3 == 2 { 30 } else { 4 };
            let mut moves = set(0., 0.);
            moves.extend([Move::Press(action.clone(), ticks), Move::Step(LONG)]);
            all.push(moves);
        }
        let page = self.page()?;
        let called = |one: &Widget| format!("{} {}", one.path.rsplit('/').next().unwrap_or_default(), one.text);
        let mut buttons: Vec<&Widget> = page.usable().filter(|one| !says(&called(one), &NEVER)).collect();
        if buttons.is_empty() {
            // Nothing leads out of here but the way back.
            buttons = page.usable().filter(|one| !says(&called(one), &NEVER[..6])).collect();
        }
        let count = buttons.len();
        for one in buttons.into_iter().cycle().skip(turn % count.max(1)).take(count.min(3)) {
            all.push(vec![Move::Act(one.path.clone()), Move::Step(LONG)]);
        }
        if axes.is_empty() {
            // Then somebody points at things.
            let size = self.size;
            let seen = self.inspect(&Shot::new(size), 24)?;
            let middle = |one: &agentengine_reflect::Value| {
                let n = |i: usize| one["rect"][i].as_f64();
                Some(Vec2::new((n(0)? + n(2)? * 0.5).round() as f32, (n(1)? + n(3)? * 0.5).round() as f32))
            };
            let places: Vec<Vec2> = seen["entities"].as_array().into_iter().flatten().filter_map(middle).collect();
            let count = places.len();
            for at in places.into_iter().cycle().skip(turn * 5 % count.max(1)).take(count.min(5)) {
                all.push(vec![Move::Click(at), Move::Step(LONG)]);
            }
        }
        if all.is_empty() {
            all.push(vec![Move::Step(LONG)]);
        }
        // Not always the same one first, for when all are equally new or the time is short.
        let shift = turn * 5 % all.len();
        all.rotate_left(shift);
        if !way.is_empty() {
            // Whoever goes somewhere goes on, and does something there.
            let on = |i: usize| with(way.to_vec(), turn + i);
            all.splice(0..0, [[way, &[Move::Step(LONG)]].concat(), on(0), on(1)]);
        }
        Ok(all)
    }
}

/// What is done, whichever way it goes.
fn name_of(moves: &[Move]) -> String {
    let named = moves.iter().filter(|one| !matches!(one, Move::Step(_) | Move::Axis(..)));
    named.map(ToString::to_string).collect::<Vec<_>>().join(" ")
}

#[test]
fn a_name_with_a_space_is_one_word_of_the_script() {
    assert_eq!(Move::Axis("aim ahead".into(), 1.).to_string(), "axis \"aim ahead\" 1");
    assert_eq!(Move::Axis("ahead".into(), -1.).to_string(), "axis ahead -1");
    assert_eq!(Move::Act("places/The old park".into()).to_string(), "act \"places/The old park\" click");
}
