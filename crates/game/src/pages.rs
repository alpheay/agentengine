//! Ready parts of a page with settings: how the player wants it, and the keys.
use crate::Smoothing;
use crate::controls::{Bindings, Device, Line, Range, Source};
use crate::grip::{Gamepad, Grip};
use crate::menu::{KEY_NONE, Menu, key_of, pad_of};
use crate::player::{Kept, Preferences};
use crate::saves::{Saved, Saves};
use agentengine_core::Fault;
use agentengine_reflect::Reflect;
use agentengine_ui::{Align, Binding, Event, Icon, Justify, Length, Pad, Response, Tone, Ui};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

/// What a page with settings needs, as widgets for [`Game::ui`](crate::Game::ui). They need no command and no field in
/// the state: what the player changes is theirs, is written into their folder, and counts at once.
///
/// ```
/// # use agentengine_game::prelude::*;
/// # #[derive(Clone, Reflect)] struct Hop { settings: bool }
/// # impl Game for Hop {
/// #     const NAME: &str = "hop";
/// #     type Command = ();
/// #     fn settings(settings: &mut Settings) {
/// #         settings.bindings.action("jump", ["space", "pad south"]).axis("walk", ["a/d", "pad left x"]);
/// #     }
/// #     fn new(_: &mut Start) -> Result<Self> { Ok(Self { settings: true }) }
/// #     fn step(&mut self, _: &mut Step<()>) {}
/// fn ui(&self, ui: &mut Ui, _send: &mut Vec<()>) {
///     ui.anchor(Anchor::Center).width(640).id("settings").panel(|ui| {
///         ui.preferences(&[Preference::Volume, Preference::Music, Preference::Rumble]);
///         ui.max_height(320).scroll(|ui| ui.keys());
///     });
/// }
/// # }
/// # let mut play = Play::<Hop>::new(1).unwrap();
/// play.act("settings/volume", "set", 0.5).unwrap();
/// play.click("settings/keys/jump-key").unwrap().press("j").step(1);
/// assert!(play.controls().bindings().actions()["jump"].contains(&"j".to_string()));
/// ```
pub trait Pages {
    /// All actions and axes of [`Settings::bindings`](crate::Settings::bindings) with their keys, a second key and the
    /// gamepad. A click on a key waits for the next one, Delete empties it, and an arrow brings back what the game has.
    /// Where two do the same it is said below the name. `true` if the player has changed something.
    ///
    /// The names come from [`Bindings::label`], or are made from those of the actions. Put it into a `scroll` when there
    /// are many. Paths for agents: `keys/jump-key`, `keys/jump-key-2`, `keys/jump-pad`, `keys/jump-reset`, `keys/reset`,
    /// and for the two ways of an axis `keys/walk-minus-key`, `keys/walk-plus-key` and so on.
    fn keys(&mut self) -> bool;
    /// Whether a key of this action was pressed while the page is there, for the one that opened it and closes it too:
    /// `if ui.pressed("bag") { ui.close() }`. A page keeps all keys from the game, but not Start and Select of a gamepad.
    fn pressed(&mut self, action: &str) -> bool;
    /// A row for each of these: `ui.preferences(&Preference::ALL)`. `true` if the player has changed something.
    fn preferences(&mut self, rows: &[Preference]) -> bool;
    /// One of the rows with a text of your own.
    fn preference(&mut self, label: &str, what: Preference) -> Response;
    /// What the player has chosen, for widgets of your own. [`set_player`](Self::set_player) takes it back.
    fn player(&self) -> Preferences;
    fn set_player(&mut self, preferences: Preferences);
    /// The saved games of the player, the newest first: what [`Step::save_with`](crate::Step::save_with) has written, with
    /// what the game has said about each, when that was, its picture, and why one cannot be loaded.
    ///
    /// ```no_run
    /// # use agentengine_game::{canvas::Image, prelude::*};
    /// # enum Command { Load(String) }
    /// # fn page(ui: &mut Ui, send: &mut Vec<Command>) {
    /// for saved in ui.saved() {
    ///     if !saved.picture.is_empty() {
    ///         ui.width(160).height(90).image(&Image::new(saved.picture.as_str(), 384, 216));
    ///     }
    ///     let text = format!("{}, {:.0} minutes ago", saved.about["level"].as_str().unwrap_or("?"), saved.ago / 60.);
    ///     if ui.id(&saved.name).disabled(!saved.fault.is_empty()).button(text).clicked() {
    ///         send.push(Command::Load(saved.name)); // And in `step`: `step.load(name)`.
    ///     }
    /// }
    /// # }
    /// ```
    fn saved(&mut self) -> Vec<Saved>;
    /// What [`Step::keep`](crate::Step::keep) has kept, for a page that shows which levels are open.
    fn kept<T: Reflect>(&mut self, name: &str) -> Option<T>;
    /// What the player holds and which keys they have, for a hint that shows the right ones. See [`Grip`].
    fn grip(&self) -> Grip;
}

/// A row of [`ui.preferences`](Pages::preferences), one for each field of [`Preferences`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Preference {
    Volume,
    Music,
    Sounds,
    Speech,
    Interface,
    /// It cannot be used on a system without it.
    Rumble,
    Shake,
    /// How edges get smooth. It is not in [`ALL`](Self::ALL), because only the pictures of a game in space have it.
    Smoothing,
    /// The whole screen or a window. F11 does it too, so it is not in [`ALL`](Self::ALL).
    Full,
}
impl Preference {
    /// What every game has.
    pub const ALL: [Self; 7] =
        [Self::Volume, Self::Music, Self::Sounds, Self::Speech, Self::Interface, Self::Rumble, Self::Shake];

    fn label(self) -> &'static str {
        match self {
            Self::Volume => "Volume",
            Self::Music => "Music",
            Self::Sounds => "Sounds",
            Self::Speech => "Speech",
            Self::Interface => "Size of the interface",
            Self::Rumble => "Rumble",
            Self::Shake => "Camera shake",
            Self::Smoothing => "Smooth edges",
            Self::Full => "Full screen",
        }
    }
    /// The number behind it, if it is one.
    fn of(self, all: &mut Preferences) -> Option<&mut f32> {
        Some(match self {
            Self::Volume => &mut all.volume,
            Self::Music => &mut all.music,
            Self::Sounds => &mut all.sounds,
            Self::Speech => &mut all.speech,
            Self::Interface => &mut all.interface,
            Self::Rumble => &mut all.rumble,
            Self::Shake => &mut all.shake,
            Self::Smoothing | Self::Full => return None,
        })
    }
}

/// What the program lends the widgets for one picture.
pub(crate) struct Lent {
    pub now: Arc<Bindings>,
    pub usual: Arc<Bindings>,
    pub labels: Arc<BTreeMap<String, String>>,
    pub device: Device,
    pub gamepad: Gamepad,
    pub preferences: Preferences,
    pub kept: Kept,
    /// Looking into the folder takes a moment, so only a page that asks for them does it.
    pub saves: Rc<RefCell<Saves>>,
    /// A page has asked.
    pub listed: bool,
    /// The keys are others now.
    pub rebound: bool,
    /// The preferences are.
    pub changed: bool,
    pub faults: Vec<Fault>,
}

impl Pages for Ui {
    fn keys(&mut self) -> bool {
        // An interface without a game around it has no keys.
        let Some(mut lent) = self.take_lent::<Lent>() else { return false };
        let before = lent.now.clone();
        self.scope("keys", |ui| table(ui, &mut lent));
        let changed = *before != *lent.now;
        lent.rebound |= changed;
        self.lend(lent);
        changed
    }
    fn pressed(&mut self, action: &str) -> bool {
        let Some(now) = self.lent::<Lent>().map(|lent| lent.now.clone()) else { return false };
        let keys = now.actions().get(action).into_iter().flatten().filter_map(|key| match Source::parse(key) {
            Ok(Source::Key(code)) => Some(key_of(code, KEY_NONE)),
            _ => None,
        });
        // Each of them has to be asked for, also after the first that was.
        keys.filter(|key| self.pressed_key(*key)).count() > 0
    }

    fn preferences(&mut self, rows: &[Preference]) -> bool {
        let mut changed = false;
        for row in rows {
            changed |= self.preference(row.label(), *row).changed();
        }
        changed
    }
    fn preference(&mut self, label: &str, what: Preference) -> Response {
        let mut all = self.player();
        if what == Preference::Full {
            let mut full = all.is_full();
            let response = self.toggle(label, &mut full);
            if response.changed() {
                all.full = Some(full);
                self.set_player(all);
            }
            return response;
        }
        let Some(value) = what.of(&mut all) else {
            const WAYS: [Smoothing; 4] = [Smoothing::None, Smoothing::Soft, Smoothing::Samples, Smoothing::Best];
            let mut at = WAYS.iter().position(|way| *way == all.smoothing.unwrap_or_default()).unwrap_or(0);
            let response = self.dropdown(label, &mut at, &["Off", "Soft", "Usual", "Best"]);
            if response.changed() {
                all.smoothing = Some(WAYS[at]);
                self.set_player(all);
            }
            return response;
        };
        let response = match what {
            // A slider would move away below the pointer.
            Preference::Interface => {
                let mut percent = (*value * 100.).round() as u32;
                let response = self.step(10).unit("%").stepper(label, &mut percent, 50..=200);
                *value = percent as f32 / 100.;
                response
            }
            Preference::Rumble if !agentengine_platform::can_rumble() => {
                self.disabled(true).tip("This system cannot let a gamepad rumble").slider(label, value, 0.0..=1.0)
            }
            _ => self.slider(label, value, 0.0..=1.0),
        };
        if response.changed() {
            self.set_player(all);
        }
        response
    }
    fn player(&self) -> Preferences {
        self.lent::<Lent>().map(|lent| lent.preferences).unwrap_or_default()
    }
    fn set_player(&mut self, preferences: Preferences) {
        if let Some(mut lent) = self.take_lent::<Lent>() {
            lent.changed |= lent.preferences != preferences;
            lent.preferences = preferences;
            self.lend(lent);
        }
    }
    fn saved(&mut self) -> Vec<Saved> {
        let Some(mut lent) = self.take_lent::<Lent>() else { return Vec::new() };
        let all = lent.saves.borrow_mut().list();
        lent.listed = true;
        self.lend(lent);
        all
    }
    fn kept<T: Reflect>(&mut self, name: &str) -> Option<T> {
        let mut lent = self.take_lent::<Lent>()?;
        let read = lent.kept.read(name).unwrap_or_else(|fault| {
            lent.faults.push(fault);
            None
        });
        self.lend(lent);
        read
    }
    fn grip(&self) -> Grip {
        let lent = self.lent::<Lent>();
        lent.map_or_else(Grip::default, |lent| Grip {
            device: lent.device,
            gamepad: lent.gamepad,
            bindings: lent.now.clone(),
            labels: lent.labels.clone(),
        })
    }
}

/// How many keys an action shows. More of them stay as they are.
const KEYS: usize = 2;
/// How wide the field for one is at least.
const NARROW: f32 = 118.;

fn table(ui: &mut Ui, lent: &mut Lent) {
    let (now, usual) = (lent.now.clone(), lent.usual.clone());
    let users = Users::of(&now, &usual);
    let mut next = (*now).clone();
    ui.width(Length::Grow(1.)).gap(6).grid(3 + KEYS, |ui| {
        ui.space(0);
        ["Key", "Second key", "Gamepad"].iter().for_each(|title| ui.text_align(Align::Center).caption(title));
        ui.space(0);
        for line in now.lines() {
            match line {
                Line::Group(text) => {
                    ui.min_height(32).justify(Justify::End).column(|ui| ui.strong().color(Tone::Accent).label(text));
                    (0..2 + KEYS).for_each(|_| ui.space(0));
                }
                Line::Name(name) if now.axes().contains_key(&name) => axis(ui, lent, &users, &name, &mut next),
                Line::Name(name) => action(ui, lent, &users, &name, &mut next),
            }
        }
    });
    let same = next == *usual;
    if ui.id("reset").disabled(same).align_self(Align::End).button("Reset all keys").clicked() {
        next = (*usual).clone();
    }
    if next != *now {
        lent.now = Arc::new(next);
    }
}

fn action(ui: &mut Ui, lent: &Lent, users: &Users, name: &str, next: &mut Bindings) {
    let Some(label) = label(&lent.now, name) else { return };
    let mut sources = lent.now.actions()[name].clone();
    let before = sources.clone();
    let conflicts = users.conflicts(name, before.iter());
    title(ui, &label, &conflicts);
    for n in 0..KEYS + 1 {
        let is_pad = n == KEYS;
        let at = slot(&sources, is_pad, if is_pad { 0 } else { n });
        let id = match n {
            0 => format!("{name}-key"),
            KEYS => format!("{name}-pad"),
            n => format!("{name}-key-{}", n + 1),
        };
        let now = at.map(|at| sources[at].clone());
        let Some(new) = cell(ui, lent, &id, now.as_deref(), &conflicts) else { continue };
        let Some(new) = new else {
            at.map(|at| sources.remove(at));
            continue;
        };
        // A button of the gamepad goes to its own column, whichever of them has waited.
        let at = if self::is_pad(&new) == is_pad { at } else { slot(&sources, !is_pad, 0) };
        sources.retain({
            let mut n = 0;
            let new = new.clone();
            move |source| {
                n += 1;
                Some(n - 1) == at || !same(source, &new)
            }
        });
        match at.and_then(|at| before.get(at)).and_then(|old| sources.iter().position(|source| source == old)) {
            Some(at) => sources[at] = new,
            None => sources.push(new),
        }
    }
    if undo(ui, name, &label, lent) {
        sources = lent.usual.sources_of(name).cloned().unwrap_or_default();
    }
    if sources != before {
        next.change(name, sources);
    }
}

/// Two rows, one for each way, and one choice for the stick.
fn axis(ui: &mut Ui, lent: &Lent, users: &Users, name: &str, next: &mut Bindings) {
    let way = Way::of(lent, name);
    let Some(labels) = ways(&lent.now, name, way) else { return };
    let mut sources = lent.now.axes()[name].clone();
    let before = sources.clone();
    for (side, label) in labels.iter().enumerate() {
        let word = ["minus", "plus"][side];
        let own = before.iter().filter_map(|source| pair(source)?[side].map(Source::name)).collect::<Vec<_>>();
        let conflicts = users.conflicts(&format!("{name}\n{side}"), own.iter());
        title(ui, label, &conflicts);
        for n in 0..KEYS {
            let at = slot(&sources, false, n);
            let halves = at.and_then(|at| pair(&sources[at])).unwrap_or_default();
            let id = if n == 0 { format!("{name}-{word}-key") } else { format!("{name}-{word}-key-{}", n + 1) };
            let now = halves[side].map(Source::name);
            let Some(new) = cell(ui, lent, &id, now.as_deref(), &conflicts) else { continue };
            // The gamepad moves an axis with its sticks.
            let Ok(new) = new.filter(|new| !is_pad(new)).map(|new| Source::parse(&new)).transpose() else { continue };
            let mut halves = halves;
            halves[side] = new;
            let text = halves.map(|half| half.map_or("none".to_owned(), Source::name)).join("/");
            match (at, halves == [None, None]) {
                (Some(at), true) => drop(sources.remove(at)),
                (Some(at), false) => sources[at] = text,
                (None, true) => {}
                (None, false) => sources.push(text),
            }
        }
        if side == 0 {
            stick(ui, name, way, &mut sources);
            if undo(ui, name, label, lent) {
                sources = lent.usual.sources_of(name).cloned().unwrap_or_default();
            }
        } else {
            ui.space(0);
            ui.space(0);
        }
    }
    if sources != before {
        next.change(name, sources);
    }
}

fn title(ui: &mut Ui, label: &str, conflicts: &BTreeMap<String, String>) {
    ui.width(Length::Grow(1.)).gap(0).justify(Justify::Center).column(|ui| {
        // A long one breaks into lines.
        ui.paragraph(label);
        for text in conflicts.values() {
            ui.color(Tone::Warn).caption(text);
        }
    });
}

/// A field for one key. `Some` is what the player wants there, nothing or another one.
fn cell(
    ui: &mut Ui,
    lent: &Lent,
    id: &str,
    now: Option<&str>,
    conflicts: &BTreeMap<String, String>,
) -> Option<Option<String>> {
    let mut binding = now.map_or(Binding::None, binding_of);
    let before = binding;
    let shown = now.map_or("–".to_owned(), |now| shown(now, &lent.labels));
    if now.is_some_and(|now| conflicts.contains_key(&canonical(now))) {
        ui.color(Tone::Warn);
    }
    // As wide as its text in this font and language, so that the names of the actions have the rest.
    let response = ui.id(id).min_width(NARROW).placeholder(shown).binding("", &mut binding);
    // An agent can set what has no name here.
    (response.changed() && binding != before).then(|| source_of(binding))
}

/// The arrow that brings back what the game has. It is there only when there is something to bring back.
fn undo(ui: &mut Ui, name: &str, label: &str, lent: &Lent) -> bool {
    if lent.now.sources_of(name) == lent.usual.sources_of(name) {
        ui.width(36).column(|_| {});
        return false;
    }
    ui.id(format!("{name}-reset"))
        .width(36)
        .quiet()
        .tip("As it was")
        .icon_button(Icon::Undo, format!("Reset {label}"))
        .clicked()
}

/// Which way an axis goes. It decides how its ends are called and which sticks are offered.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Across,
    Up,
    Other,
}
impl Way {
    fn of(lent: &Lent, name: &str) -> Self {
        let sources = lent.usual.axes().get(name).or_else(|| lent.now.axes().get(name));
        let mut all = sources.into_iter().flatten();
        all.find_map(|source| match Range::parse(source).ok()? {
            Range::Stick(0 | 2, _) => Some(Self::Across),
            Range::Stick(1 | 3, _) => Some(Self::Up),
            Range::Stick(..) => None,
            Range::Pair(minus, plus) => match [minus?.name(), plus?.name()].each_ref().map(String::as_str) {
                ["a", "d"] | ["left", "right"] | ["pad left", "pad right"] => Some(Self::Across),
                ["s", "w"] | ["down", "up"] | ["pad down", "pad up"] => Some(Self::Up),
                _ => None,
            },
        })
        .unwrap_or(Self::Other)
    }
    fn sticks(self) -> &'static [(&'static str, &'static str)] {
        const ACROSS: &[(&str, &str)] =
            &[("Left stick", "pad left x"), ("Right stick", "pad right x"), ("D-pad", "pad left/pad right")];
        const UP: &[(&str, &str)] =
            &[("Left stick", "pad left y"), ("Right stick", "pad right y"), ("D-pad", "pad down/pad up")];
        const ALL: &[(&str, &str)] = &[
            ("Left stick across", "pad left x"),
            ("Left stick up", "pad left y"),
            ("Right stick across", "pad right x"),
            ("Right stick up", "pad right y"),
            ("D-pad across", "pad left/pad right"),
            ("D-pad up", "pad down/pad up"),
            ("Shoulders", "pad left shoulder/pad right shoulder"),
            ("Triggers", "pad left trigger/pad right trigger"),
        ];
        match self {
            Self::Across => ACROSS,
            Self::Up => UP,
            Self::Other => ALL,
        }
    }
}

/// The choice of a stick for an axis.
fn stick(ui: &mut Ui, name: &str, way: Way, sources: &mut Vec<String>) {
    let at = slot(sources, true, 0);
    let mut options = vec![("–".to_owned(), None)];
    options.extend(way.sticks().iter().map(|(label, source)| ((*label).to_owned(), Some((*source).to_owned()))));
    let now = at.map(|at| sources[at].clone());
    let mut chosen = match &now {
        None => 0,
        Some(now) => {
            let is = |(_, other): &(String, Option<String>)| other.as_ref().is_some_and(|other| same(other, now));
            options.iter().position(is).unwrap_or_else(|| {
                // Something else that the game or a file has asked for.
                let turned = now.trim().strip_prefix('-');
                let known = turned.and_then(|rest| way.sticks().iter().find(|(_, source)| same(source, rest)));
                let other = Way::Other.sticks().iter().find(|(_, source)| same(source, now));
                let label = match (known, other) {
                    (Some((label, _)), _) => format!("{label}, turned"),
                    (_, Some((label, _))) => (*label).to_owned(),
                    _ => words(&now.replace("pad ", "")),
                };
                options.push((label, Some(now.clone())));
                options.len() - 1
            })
        }
    };
    let labels: Vec<&str> = options.iter().map(|(label, _)| label.as_str()).collect();
    if ui.id(format!("{name}-pad")).min_width(NARROW).dropdown("", &mut chosen, &labels).changed() {
        match (at, options.swap_remove(chosen).1) {
            (Some(at), Some(new)) => sources[at] = new,
            (Some(at), None) => drop(sources.remove(at)),
            (None, Some(new)) => sources.push(new),
            (None, None) => {}
        }
    }
}

/// What the player reads for an action. `None` if the game does not want it to be seen.
fn label(bindings: &Bindings, name: &str) -> Option<String> {
    match bindings.label_of(name) {
        Some("") => None,
        Some(label) => Some(label.into()),
        None => Some(words(name)),
    }
}
/// The same for the two ways of an axis.
fn ways(bindings: &Bindings, name: &str, way: Way) -> Option<[String; 2]> {
    let given = label(bindings, name)?;
    if let Some((minus, plus)) = given.split_once('/') {
        return Some([minus.trim().into(), plus.trim().into()]);
    }
    let ends = match way {
        Way::Across => ["left", "right"],
        Way::Up => ["down", "up"],
        Way::Other => ["−", "+"],
    };
    // `move x` is `Move left`, and `x` alone is `Left`.
    let short = if bindings.label_of(name).is_none() && way != Way::Other {
        given.strip_suffix(['x', 'y', 'X', 'Y']).filter(|rest| rest.is_empty() || rest.ends_with(' '))
    } else {
        None
    };
    let base = short.unwrap_or(&given).trim();
    Some(ends.map(|end| if base.is_empty() { words(end) } else { format!("{base} {end}") }))
}
/// `next_card` as `Next card`.
fn words(name: &str) -> String {
    let text = name.replace(['_', '-'], " ");
    let mut letters = text.trim().chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

/// Which actions a key has, and where that was not so in the game itself.
struct Users {
    now: BTreeMap<String, Vec<String>>,
    usual: BTreeMap<String, Vec<String>>,
    labels: BTreeMap<String, String>,
}
impl Users {
    fn of(now: &Bindings, usual: &Bindings) -> Self {
        let mut labels = BTreeMap::new();
        for name in now.actions().keys() {
            labels.extend(label(now, name).map(|label| (name.clone(), label)));
        }
        for (name, sources) in now.axes() {
            let way = if sources.iter().any(|source| source.ends_with(" y")) { Way::Up } else { Way::Other };
            for (side, label) in ways(now, name, way).into_iter().flatten().enumerate() {
                labels.insert(format!("{name}\n{side}"), label);
            }
        }
        Self { now: Self::all(now), usual: Self::all(usual), labels }
    }
    fn all(bindings: &Bindings) -> BTreeMap<String, Vec<String>> {
        let mut all: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (name, sources) in bindings.actions() {
            sources.iter().for_each(|source| all.entry(canonical(source)).or_default().push(name.clone()));
        }
        for (name, sources) in bindings.axes() {
            for (side, half) in sources.iter().filter_map(|source| pair(source)).flat_map(|p| p.into_iter().enumerate())
            {
                if let Some(half) = half {
                    all.entry(half.name()).or_default().push(format!("{name}\n{side}"));
                }
            }
        }
        all
    }
    /// By key: `E is also Use`. A game that gives one key to two actions knows why.
    fn conflicts<'a>(&self, user: &str, sources: impl Iterator<Item = &'a String>) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for source in sources.map(|source| canonical(source)) {
            let both = |other: &str| {
                self.usual
                    .get(&source)
                    .is_some_and(|all| [user, other].iter().all(|one| all.iter().any(|own| own == one)))
            };
            let others = self.now.get(&source).into_iter().flatten().filter(|other| *other != user && !both(other));
            let names: Vec<&str> = others.filter_map(|other| self.labels.get(other)).map(String::as_str).collect();
            if !names.is_empty() {
                let text = format!("{} is also {}", shown(&source, &BTreeMap::new()), names.join(", "));
                out.insert(source, text);
            }
        }
        out
    }
}

/// The two keys of an axis. `None` for a stick.
fn pair(source: &str) -> Option<[Option<Source>; 2]> {
    match Range::parse(source).ok()? {
        Range::Pair(minus, plus) => Some([minus, plus]),
        Range::Stick(..) => None,
    }
}
fn is_pad(source: &str) -> bool {
    source.to_lowercase().split('/').any(|part| part.trim().trim_start_matches('-').starts_with("pad "))
}
/// The same source in one way of writing.
fn canonical(source: &str) -> String {
    Source::parse(source).map_or_else(|_| source.trim().to_lowercase(), Source::name)
}
fn same(a: &str, b: &str) -> bool {
    match (Range::parse(a), Range::parse(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => canonical(a) == canonical(b),
    }
}
/// Where the source for this place of the page is.
fn slot(sources: &[String], pad: bool, n: usize) -> Option<usize> {
    sources.iter().enumerate().filter(|(_, source)| is_pad(source) == pad).nth(n).map(|(i, _)| i)
}

fn binding_of(source: &str) -> Binding {
    match Menu::named(source, true) {
        Some(Event::Key { key, .. }) => Binding::Key(key),
        Some(Event::Button { button, .. }) => Binding::Mouse(button),
        Some(Event::Pad { button, .. }) => Binding::Pad(button),
        _ => Binding::None,
    }
}
/// The name of a source, as `Bindings` has it. The digits and Enter of the number block come after the others.
fn source_of(binding: Binding) -> Option<String> {
    let found = crate::controls::sources().keys().filter(|name| binding_of(name) == binding);
    found.min_by_key(|name| name.starts_with("kp ")).cloned()
}

/// What stands on a key or button.
pub(crate) fn shown(source: &str, labels: &BTreeMap<String, String>) -> String {
    let source = canonical(source);
    if let Some(label) = labels.get(&source) {
        return label.to_uppercase();
    }
    match Source::parse(&source) {
        Ok(Source::Key(code)) => match key_of(code, KEY_NONE) {
            agentengine_ui::Key::Other(_) => match source.strip_prefix("kp ") {
                Some(rest) => format!("Num {}", words(rest)),
                None => words(&source),
            },
            key => key.to_string(),
        },
        Ok(Source::Mouse(_)) => words(&source),
        Ok(Source::Pad(button)) => pad_of(button).to_string(),
        Ok(Source::Trigger(4)) => Pad::LeftTrigger.to_string(),
        Ok(Source::Trigger(_)) => Pad::RightTrigger.to_string(),
        Err(_) => words(&source),
    }
}
