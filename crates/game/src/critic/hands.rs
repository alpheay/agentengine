//! What other hands would do: every key once, the pause, all pages of the menus, and the settings. All of it happens to
//! copies of the game.
use super::events::says;
use super::eye::player;
use super::sources::Sources;
use super::tape::{Moment, Tape};
use super::text::Texts;
use super::{Facts, Flaw, Flaws, Topic};
use crate::game::Game;
use crate::host::Host;
use crate::motion::record::{figures, walk};
use crate::picture::{BLIND, Shot};
use crate::session::Session;
use agentengine_animation::Animator;
use agentengine_core::{Result, Vec3};
use agentengine_reflect::Value;
use agentengine_scene::Origin;
use agentengine_ui::{Act, Role, State, Widget};
use agentengine_world::{Entity, Transform2};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::{Duration, Instant};

/// Pages of the menus that are opened, and how many clicks lead to one.
const PAGES: usize = 14;
const DEPTH: usize = 4;
/// Copies of a game that take longer than this are made in fewer moments.
const DEAR: Duration = Duration::from_millis(60);
/// Nobody goes so many metres further in the ticks of an answer, unless everything begins anew.
const FAR: f64 = 6.;
/// Ticks in which a key has to do something, and those after them in which it can be heard: a heavy blow swings out first.
const ANSWER: u64 = 24;
const LATER: u64 = 40;

/// What nobody presses to look around.
const NEVER: [&str; 12] =
    ["quit", "exit", "leave", "delete", "reset", "erase", "restart", "load", "save", "new", "clear", "wipe"];
/// Actions that are quiet in most games.
const QUIET: [&str; 29] = [
    "crouch",
    "sprint",
    "run",
    "aim",
    "block",
    "look",
    "walk",
    "zoom",
    "camera",
    "pause",
    "menu",
    "lock",
    "target",
    "sneak",
    "map",
    "inventory",
    "guard",
    "focus",
    "help",
    "back",
    "turn",
    "rotate",
    // It only makes the show go faster.
    "fast",
    "faster",
    "hurry",
    "skip",
    "speed",
    "slow",
    "slowly",
];
/// Actions that need something near.
const NEAR: [&str; 14] = [
    "use", "interact", "open", "talk", "take", "pick", "grab", "reload", "enter", "climb", "throw", "drop", "heal",
    "drink",
];

/// What a picture of the interface consists of.
pub(super) struct Page {
    /// Its widgets without their numbers and values.
    pub shape: String,
    widgets: Vec<Widget>,
}
impl Page {
    pub fn usable(&self) -> impl Iterator<Item = &Widget> {
        self.widgets.iter().filter(|one| {
            matches!(one.role, Role::Button | Role::MenuItem | Role::Tab)
                && !one.is(State::Disabled)
                && !one.is(State::Covered)
                && !one.is(State::Hidden)
        })
    }
    /// Whether it is a page and no display beside the play: keys go to one of its widgets.
    pub fn is_menu(&self) -> bool {
        self.widgets.iter().any(|one| one.is(State::Focused))
    }
    pub fn texts(&self) -> impl Iterator<Item = String> {
        self.widgets.iter().map(|one| format!("{} {}", one.text, one.value))
    }
    /// What it is called: its first heading, or else its first button.
    pub fn name(&self) -> String {
        let label = self.widgets.iter().find(|one| one.role == Role::Label && !one.text.is_empty());
        label.or_else(|| self.usable().next()).map(|one| one.text.clone()).unwrap_or_default()
    }
}

/// How the game stands, to tell whether something has answered.
#[derive(Clone, Default, PartialEq)]
struct Stand {
    states: Vec<String>,
    rises: bool,
    entities: usize,
    /// The files that it was made from, and whether the player is still the same. Another level, or the same one from
    /// its beginning, is no answer that needs a sound.
    scenes: BTreeSet<String>,
    there: bool,
    at: Vec3,
}
impl Stand {
    /// Whether another place was loaded, or this one from its beginning.
    fn is_elsewhere(&self, other: &Self) -> bool {
        self.scenes != other.scenes || self.there != other.there || (self.at - other.at).length() > FAR
    }
}
type Answer = (u64, String, Stand, BTreeSet<String>);

impl<G: Game> Host<G> {
    /// Let `act` play with a copy as if it were the game itself. Its interface begins anew.
    pub(super) fn on_copy<T>(
        &mut self,
        session: &mut Session<G>,
        act: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        let menu = std::mem::take(&mut self.menu);
        std::mem::swap(session, &mut self.session);
        let done = act(self);
        std::mem::swap(session, &mut self.session);
        self.menu = menu;
        done
    }
    pub(super) fn page(&mut self) -> Result<Page> {
        self.describe_ui(self.size, true)?;
        let widgets = self.menu.ui().map(|ui| ui.tree().0).unwrap_or_default();
        let mut paths: Vec<&str> = widgets.iter().map(|one| super::kind(&one.path)).collect();
        paths.dedup();
        Ok(Page { shape: paths.join("|"), widgets })
    }
    fn stands(&self, player: Option<Entity>) -> Stand {
        let Some(world) = self.session.world() else { return Stand::default() };
        let own = figures(world).into_iter().find(|(one, walks)| Some(*one) == player || Some(*walks) == player);
        let states = own.and_then(|(figure, _)| world.get::<Animator>(figure)).map(|animator| {
            let layers = animator.layers.values().map(|layer| layer.state.clone());
            layers.chain([animator.state.clone()]).collect()
        });
        let rises = own.and_then(|(_, walks)| walk(world, walks)).is_some_and(|one| one.velocity.dot(one.up) > 1.);
        let files = world.all::<Origin>().map(|(_, origin)| &origin.file).filter(|file| file.starts_with("scenes/"));
        let scenes = files.collect::<BTreeSet<_>>().into_iter().cloned().collect();
        let own = player.filter(|one| world.contains(*one));
        // The units of a flat world can be pixels, and there only its files tell.
        let at = own.filter(|one| !world.has::<Transform2>(*one)).map_or(Vec3::ZERO, |one| world.global(one).origin);
        let there = player.is_none() || own.is_some();
        Stand { states: states.unwrap_or_default(), rises, entities: world.len(), scenes, there, at }
    }

    pub(super) fn judge_hands(
        &mut self,
        tape: &Tape<G>,
        sources: &Sources,
        flaws: &mut Flaws,
        facts: &mut Facts,
    ) -> Result<()> {
        // Several moments: a key can be waiting for something that is not always there.
        let count = tape.len();
        let part = |part: f64| (count as f64 * part) as usize;
        let mut wanted: VecDeque<usize> = [0.12, 0.35, 0.6, 0.85].map(part).into();
        let mut moments: Vec<Session<G>> = Vec::new();
        self.replay(tape, &mut |host: &mut Self, moment: Moment| {
            let now = count - moment.left - 1;
            let Some(due) = wanted.front().copied().filter(|due| *due <= now) else { return Ok(!wanted.is_empty()) };
            // In the air most keys do nothing, and that is right.
            let own = host.session.world().and_then(|world| walk(world, player(world)?));
            if own.is_some_and(|one| !one.on_ground && !one.flies) && now < due + count / 6 && moment.left > 0 {
                return Ok(true);
            }
            wanted.pop_front();
            let began = Instant::now();
            let copy = host.session.copy()?;
            if began.elapsed() > DEAR && wanted.len() > 1 {
                // Every key needs a copy for every moment, and a large world takes long.
                wanted = [part(0.6)].into();
            }
            let hands = crate::controls::Controls::new(copy.controls.bindings().clone())?;
            let mut one = copy.copy_with(hands)?;
            one.set_free();
            moments.push(one);
            Ok(true)
        })?;
        // Where somebody can be moved, and no menu lies over it.
        let mut playing: Vec<Session<G>> = Vec::new();
        for mut one in moments {
            let plays = self.on_copy(&mut one, |host| {
                let page = host.page()?;
                let has_player = host.session.world().and_then(player).is_some();
                Ok(page.usable().count() == 0 || has_player && !page.is_menu())
            })?;
            if plays {
                playing.push(one);
            }
        }
        let live = if playing.is_empty() { Vec::new() } else { self.judge_keys(&playing, sources, flaws)? };
        let mut texts = Texts::default();
        let mut begins = self.session.copy()?;
        let begun = begins.restart(None).is_ok();
        let mut starts: Vec<(Session<G>, Option<String>)> = Vec::new();
        if begun {
            let title = self.on_copy(&mut begins, |host| {
                (0..3).for_each(|_| host.session.step());
                host.page()
            })?;
            if title.usable().count() == 0 {
                flaws.add(
                    Flaw::new(Topic::Menu, "no title", 0.25, 0.85)
                        .what("the game begins in the middle of play, without a title page")
                        .fix("begin with a page of `Game::ui` that has the name, a button to play, settings and quit")
                        .seek("menu pause settings"),
                );
            }
            starts.push((begins, None));
        }
        // One in which the keys do something: nobody pauses on the title page.
        let middle = live.get(live.len() / 2).copied().unwrap_or(playing.len() / 2);
        if let Some(mut middle) = playing.into_iter().nth(middle) {
            if self.judge_pause(&mut middle, flaws)? {
                starts.push((middle, Some("escape".into())));
            }
        }
        self.judge_menus(starts, &mut texts, sources, flaws, facts)
    }

    /// Press every key of the bindings in several moments, and compare with the same moment without it. Tells in which
    /// of them any key has done something.
    fn judge_keys(&mut self, moments: &[Session<G>], sources: &Sources, flaws: &mut Flaws) -> Result<Vec<usize>> {
        let Some(first) = moments.first() else { return Ok(Vec::new()) };
        let bindings = first.controls.bindings().clone();
        // One without any key was taken out by the game, which has no use for what a piece can do.
        let actions = bindings.actions().iter().filter(|(_, keys)| !keys.is_empty());
        let actions = actions.map(|(name, keys)| (name.clone(), keys.first().cloned(), false));
        let axes = bindings.axes().keys().map(|name| (name.clone(), None, true));
        let all: Vec<(String, Option<String>, bool)> = actions.chain(axes).take(24).collect();
        // Without a key, once for every moment.
        let mut without: Vec<(Vec<Answer>, BTreeSet<String>)> = Vec::new();
        let mut live: BTreeSet<usize> = BTreeSet::new();
        let mut dead: Vec<(String, String)> = Vec::new();
        for one in moments {
            let mut copy = one.copy()?;
            without.push(self.on_copy(&mut copy, |host| Ok((host.watch_answer(None, false)?, host.listen())))?);
        }
        let is_quiet =
            |name: &str| says(name, &QUIET) || bindings.label_of(name).is_some_and(|label| says(label, &QUIET));
        for (name, key, is_axis) in all {
            // Those who sit at the game press the key, and the interface sees it first.
            let key = key.unwrap_or_else(|| name.clone());
            let (mut answers, mut silent) = (false, None);
            for (i, (one, (plain, always))) in moments.iter().zip(&without).enumerate() {
                let mut copy = one.copy()?;
                let with = self.on_copy(&mut copy, |host| host.watch_answer(Some(&key), is_axis))?;
                let differs = |(a, b): (&Answer, &Answer)| a.0 != b.0 || a.1 != b.1;
                if !with.iter().zip(plain).any(differs) && with.len() == plain.len() {
                    continue;
                }
                answers = true;
                live.insert(i);
                if with.iter().zip(plain).any(|(a, b)| a.2.is_elsewhere(&b.2)) {
                    silent = None;
                    break;
                }
                // Something that others can see: another state, a jump, or a new thing. Then it can be heard too.
                let shows = with.iter().zip(plain).any(|(a, b)| {
                    let strikes = a.2.states.iter().any(|state| !b.2.states.contains(state));
                    strikes || a.2.rises && !b.2.rises || a.2.entities > b.2.entities
                });
                let hears = with.iter().zip(plain).any(|(a, b)| !a.3.is_subset(&b.3));
                if hears {
                    silent = None;
                    break;
                }
                if shows && silent.is_none() {
                    let later = self.on_copy(&mut copy, |host| Ok(host.listen()))?;
                    if !later.is_subset(always) {
                        break;
                    }
                    silent = Some(one.tick.0);
                }
            }
            if !answers {
                dead.push((name, key));
            } else if let Some(tick) = silent.filter(|_| !is_axis && !is_quiet(&name)) {
                flaws.add(
                    Flaw::new(Topic::Sound, "silent key", 0.42, 0.75)
                        .of(name.clone())
                        .at(tick, None)
                        .what(format!("`{name}` (`{key}`) can be seen, but not heard"))
                        .fix("call `step.sound(NAME, place)` where the command is carried out, or name it in `sounds.events`")
                        .seek(format!("sound {}", name.replace(['_', '-'], " "))),
                );
            }
        }
        // They turn a camera, and without one they are not to blame.
        let turns = |name: &str| ["turn", "tilt"].contains(&name);
        if dead.iter().any(|(name, _)| turns(name)) {
            let mut copy = first.copy()?;
            let faults = self.on_copy(&mut copy, |host| Ok(host.compose(&Shot::new(host.size))?.faults))?;
            if faults.iter().any(|fault| fault.cause.ends_with(BLIND)) {
                dead.retain(|(name, _)| !turns(name));
            }
        }
        for (name, key) in dead {
            let unused = sources.has_code() && sources.uses(&name) == 0;
            if !unused && live.is_empty() {
                continue;
            }
            let near = says(&name, &NEAR);
            let (weight, sure) = match (unused, near || live.len() < 2) {
                (true, _) => (0.45, 0.95),
                (_, true) => (0.3, 0.35),
                _ => (0.4, 0.55),
            };
            let what = if unused {
                format!("`{name}` has a key (`{key}`), but no line of the game asks for it")
            } else {
                let moments = if live.len() == 1 { "the one moment" } else { &format!("{} moments", live.len()) };
                format!("`{name}` (`{key}`) has changed nothing in {moments} in which other keys did something")
            };
            flaws.add(
                Flaw::new(Topic::Keys, "no answer", weight, sure)
                    .of(name.clone())
                    .at(first.tick.0, None)
                    .what(what)
                    .fix(
                        "let it do something, or say why not with a sound or a text; else take it out of the bindings",
                    ),
            );
        }
        Ok(live.into_iter().collect())
    }

    /// Hold a key for some ticks: the hash of the state, the page, how the player stands and what was heard so far.
    fn watch_answer(&mut self, key: Option<&str>, is_axis: bool) -> Result<Vec<Answer>> {
        let who = self.session.world().and_then(player);
        let mut all = Vec::new();
        let mut heard = BTreeSet::new();
        self.describe_ui(self.size, false)?;
        self.session.forget_told();
        match key {
            Some(axis) if is_axis => self.session.controls.push(axis, Some(1.))?,
            Some(key) => drop(self.key(key, true, None)?),
            None => {}
        }
        for tick in 0..ANSWER {
            if tick == 12 {
                match key {
                    Some(axis) if is_axis => self.session.controls.push(axis, Some(0.))?,
                    Some(key) => drop(self.key(key, false, None)?),
                    None => {}
                }
            }
            self.session.step();
            heard.extend(self.session.sounds.drain(..).map(|cue| cue.sound.name));
            heard.extend(self.session.stingers.drain(..));
            if tick % 3 == 0 || tick + 1 == ANSWER {
                let page = self.page()?.shape;
                all.push((self.session.hash(), page, self.stands(who), heard.clone()));
            }
            if self.session.broken.is_some() {
                break;
            }
        }
        Ok(all)
    }

    /// What is heard after the ticks of an answer, but for feet: whoever jumps comes down again, whatever it was.
    fn listen(&mut self) -> BTreeSet<String> {
        let mut heard = BTreeSet::new();
        for _ in 0..LATER {
            self.session.step();
            heard.extend(self.session.sounds.drain(..).map(|cue| cue.sound.name));
            heard.extend(self.session.stingers.drain(..));
        }
        heard.retain(|name| !["step", "land"].iter().any(|word| name.contains(word)));
        heard
    }

    /// Whether escape opens something, and whether the world waits for it. `true` if there is a page to look at.
    fn judge_pause(&mut self, middle: &mut Session<G>, flaws: &mut Flaws) -> Result<bool> {
        let bindings = middle.controls.bindings();
        // `back` can also be a step that is taken back.
        let called = |word: &str| bindings.actions().iter().find(|(name, _)| says(name, &[word]));
        let pause = ["pause", "menu", "back"].into_iter().find_map(called);
        let key = pause.and_then(|(_, keys)| keys.first().cloned()).unwrap_or_else(|| "escape".into());
        let mut plain = middle.copy()?;
        let (tick, mut copy) = (middle.tick.0, middle.copy()?);
        let without = self.on_copy(&mut plain, |host| {
            (0..6).for_each(|_| host.session.step());
            Ok((host.page()?.shape, host.session.hash()))
        })?;
        let place = |host: &Self| -> BTreeMap<Entity, Vec3> {
            let Some(world) = host.session.world() else { return BTreeMap::new() };
            figures(world).into_iter().map(|(_, walks)| (walks, world.global(walks).origin)).collect()
        };
        let (page, hash, goes) = self.on_copy(&mut copy, |host| {
            host.describe_ui(host.size, false)?;
            host.key(&key, true, Some(1))?;
            (0..6).for_each(|_| host.session.step());
            let (page, hash) = (host.page()?, host.session.hash());
            let before = place(host);
            (0..45).for_each(|_| host.session.step());
            let after = place(host);
            let far = |(who, at): (&Entity, &Vec3)| after.get(who).is_some_and(|now| (*now - *at).length() > 0.3);
            let world = host.session.world();
            let goes = before.iter().find(|one| far(*one)).and_then(|(who, _)| Some(world?.label(*who)));
            Ok((page, hash, goes))
        })?;
        let opens = page.shape != without.0 && page.usable().count() > 0;
        // Whoever plays with the mouse has a button for it.
        let words = |one: &Widget| format!("{} {}", one.path.rsplit('/').next().unwrap_or_default(), one.text);
        let has_button = page.usable().any(|one| says(&words(one), &["pause", "menu", "settings", "options"]));
        if !opens && !has_button && hash == without.1 && page.shape == without.0 {
            flaws.add(
                Flaw::new(Topic::Menu, "no pause", 0.42, 0.85)
                    .at(tick, None)
                    .what(format!("`{key}` does nothing: there is no way to pause, to change settings or to leave"))
                    .fix("open a page with resume, settings and quit, and let `step` do nothing while it is open")
                    .seek("menu pause settings"),
            );
        }
        if let Some(who) = goes.filter(|_| opens) {
            flaws.add(
                Flaw::new(Topic::Menu, "no rest", 0.5, 0.75)
                    .of(who.clone())
                    .at(tick, None)
                    .what(format!("while the page of `{key}` is open, `{who}` goes on moving"))
                    .fix("leave out the rules and the physics in `step` while the game is paused"),
            );
        }
        if opens {
            // Those who look at its pages open it themselves.
            return Ok(true);
        }
        Ok(false)
    }

    /// Open every page of the menus, read what is on it, and see whether the settings are kept.
    fn judge_menus(
        &mut self,
        starts: Vec<(Session<G>, Option<String>)>,
        texts: &mut Texts,
        sources: &Sources,
        flaws: &mut Flaws,
        facts: &mut Facts,
    ) -> Result<()> {
        let mut known: BTreeSet<String> = BTreeSet::new();
        let (mut pages, mut volume, mut menus) = (0, false, false);
        let (mut clicks, mut heard) = (0, false);
        let mut kept: BTreeSet<String> = BTreeSet::new();
        for (start, key) in starts {
            let mut open: VecDeque<Vec<String>> = VecDeque::from([Vec::new()]);
            while let Some(way) = open.pop_front() {
                if pages >= PAGES {
                    break;
                }
                let mut copy = start.copy()?;
                let found = self.on_copy(&mut copy, |host| {
                    let sounds = host.go(key.as_deref(), &way)?;
                    host.settle()?;
                    let page = host.page()?;
                    Ok((page, sounds))
                });
                // A way that was there before and is not now is no fault of the game.
                let Ok((page, sounds)) = found else { continue };
                if !way.is_empty() {
                    clicks += 1;
                    heard |= sounds;
                }
                if page.widgets.is_empty() || !known.insert(page.shape.clone()) {
                    continue;
                }
                pages += 1;
                menus |= page.usable().count() > 0;
                let before = flaws.0.len();
                facts.pages.push(page.name());
                self.on_copy(&mut copy, |host| {
                    let shot = Shot::new(host.size);
                    let picture = host.compose(&shot)?;
                    let mut written = host.written(&picture)?;
                    if key.is_some() || !way.is_empty() {
                        // What the game draws around the page was there before it, and is known.
                        written.retain(|one| one.interface);
                    }
                    let pixels = host.develop(picture)?;
                    host.judge_texts(texts, &shot, &pixels, &written, sources, true, flaws)?;
                    host.judge_page(texts, &written, sources, true, flaws)
                })?;
                // Nobody has opened it in the run, so no picture of the run shows it.
                let opened: Vec<String> = key.iter().chain(&way).map(|one| format!("`{one}`")).collect();
                for flaw in flaws.0.iter_mut().skip(before).filter(|_| !opened.is_empty()) {
                    flaw.at = None;
                    flaw.what += &format!(" (on the page behind {})", opened.join(", "));
                }
                let settings: Vec<Widget> = page
                    .widgets
                    .iter()
                    .filter(|one| matches!(one.role, Role::Slider | Role::Toggle | Role::Check | Role::Stepper))
                    .filter(|one| !one.is(State::Disabled) && !one.is(State::Hidden))
                    .cloned()
                    .collect();
                volume |= settings.iter().any(|one| {
                    let name = format!("{} {}", one.path, one.text).to_lowercase();
                    ["volume", "music", "sound", "audio", "loud"].iter().any(|word| name.contains(word))
                });
                for widget in settings.into_iter().take(3) {
                    if kept.len() < 4 && kept.insert(widget.path.clone()) {
                        self.judge_setting(&start, key.as_deref(), &way, &widget, flaws)?;
                    }
                }
                if way.len() < DEPTH {
                    let next = page.usable().filter(|one| {
                        let words = format!("{} {}", one.path.rsplit('/').next().unwrap_or_default(), one.text);
                        !says(&words, &NEVER)
                    });
                    open.extend(next.map(|one| way.iter().cloned().chain([one.path.clone()]).collect::<Vec<_>>()));
                }
            }
        }
        if clicks >= 2 && !heard && menus {
            flaws.add(
                Flaw::new(Topic::Sound, "silent buttons", 0.35, 0.9)
                    .what("no button of the menus makes a sound when it is clicked")
                    .fix("leave `settings.ui_sounds` on, or play a sound of your own for each command of the interface")
                    .seek("sound click"),
            );
        }
        if !volume && menus {
            flaws.add(
                Flaw::new(Topic::Menu, "no volume", 0.3, 0.7)
                    .what("no page of the menus lets players change the volume")
                    .fix("`ui.preferences(&Preference::ALL)` is a whole page of settings, and they are kept")
                    .seek("menu pause settings"),
            );
        }
        Ok(())
    }

    /// Let a page move in until it stands.
    fn settle(&mut self) -> Result<()> {
        let mut before = Vec::new();
        for _ in 0..8 {
            (0..8).for_each(|_| self.session.step());
            self.describe_ui(self.size, true)?;
            let now: Vec<_> = self.menu.ui()?.tree().0.into_iter().map(|one| (one.path, one.rect)).collect();
            if now == before {
                break;
            }
            before = now;
        }
        Ok(())
    }

    /// Open a page: a key, then one button after the other. `true` if something was heard at the last one.
    fn go(&mut self, key: Option<&str>, way: &[String]) -> Result<bool> {
        self.describe_ui(self.size, true)?;
        if let Some(key) = key {
            self.key(key, true, Some(1))?;
            (0..6).for_each(|_| self.session.step());
            self.describe_ui(self.size, true)?;
        }
        let mut heard = false;
        for path in way {
            self.session.forget_told();
            self.menu.sounds.clear();
            self.act(path, Act::Click)?;
            (0..4).for_each(|_| self.session.step());
            self.describe_ui(self.size, true)?;
            heard =
                !self.menu.sounds.is_empty() || !self.session.sounds.is_empty() || !self.session.stingers.is_empty();
        }
        Ok(heard)
    }

    /// Change a setting, end the game and begin it again.
    fn judge_setting(
        &mut self,
        start: &Session<G>,
        key: Option<&str>,
        way: &[String],
        widget: &Widget,
        flaws: &mut Flaws,
    ) -> Result<()> {
        let other = match (&widget.value, widget.role) {
            (Value::Bool(on), _) => Value::from(!on),
            (Value::Number(_), _) => {
                let now = widget.value.as_f64().unwrap_or(0.);
                Value::from(if now >= 1. { if now > 1.5 { now - 1. } else { 0. } } else { 1. })
            }
            _ => return Ok(()),
        };
        let read = |host: &mut Self| -> Result<Value> {
            host.describe_ui(host.size, true)?;
            Ok(host.menu.ui()?.get(&widget.path)?.value)
        };
        let mut copy = start.copy()?;
        let seen = self.on_copy(&mut copy, |host| {
            host.go(key, way)?;
            host.act(&widget.path, Act::Set(other.clone()))?;
            (0..3).for_each(|_| host.session.step());
            let changed = read(host)?;
            Ok(changed)
        });
        let Ok(changed) = seen else { return Ok(()) };
        if changed == widget.value {
            // A step of another size: nothing is known.
            return Ok(());
        }
        // One that is opened in the middle of play may not be there at the start. Then nothing is said.
        let again = copy.restart(None).and_then(|()| {
            self.on_copy(&mut copy, |host| {
                (0..3).for_each(|_| host.session.step());
                host.go(key, way)?;
                read(host)
            })
        });
        if again.is_ok_and(|again| again == widget.value) {
            flaws.add(
                Flaw::new(Topic::Menu, "forgets", 0.5, 0.9)
                    .of(widget.path.clone())
                    .what(format!("the setting `{}` is forgotten when the game ends", widget.path))
                    .fix("keep it with `step.keep(NAME, value)` and read it with `start.kept`, or use `ui.preferences(..)`")
                    .seek("menu pause settings"),
            );
        }
        Ok(())
    }
}
