//! Keys, mouse and gamepad as named actions.
//!
//! A press is kept until a tick has seen it, so a tap between two ticks is not lost. Whoever plays
//! through the socket presses the same actions by name.
use agentengine_core::{Fault, Result, Vec2, Vec3};
use agentengine_platform::{Input, KEYS};
use agentengine_reflect::{Value, closest, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

#[cfg(not(feature = "packaged"))]
pub(crate) mod acts;

/// Something that is up or down.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Source {
    Key(u32),
    Mouse(u8),
    Pad(u8),
    /// A trigger as a button, from half of its way.
    Trigger(u8),
}

/// Something with a value from -1 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Range {
    /// Down and up. A side without a key is `None`, and is written as `none`.
    Pair(Option<Source>, Option<Source>),
    /// With the direction: up is positive, while a gamepad counts down.
    Stick(u8, f64),
}

const MOUSE: &[(&str, u8)] = &[("left", 1), ("right", 2), ("middle", 3), ("back", 8), ("forward", 9)];
const PAD: &[(&str, u8)] = &[
    ("south", 0),
    ("east", 1),
    ("west", 2),
    ("north", 3),
    ("select", 4),
    ("mode", 5),
    ("start", 6),
    ("left stick", 7),
    ("right stick", 8),
    ("left shoulder", 9),
    ("right shoulder", 10),
    ("up", 11),
    ("down", 12),
    ("left", 13),
    ("right", 14),
];
const TRIGGERS: &[(&str, u8)] = &[("left trigger", 4), ("right trigger", 5)];
const STICKS: &[(&str, u8, f64)] = &[
    ("left x", 0, 1.),
    ("left y", 1, -1.),
    ("right x", 2, 1.),
    ("right y", 3, -1.),
    ("left trigger", 4, 1.),
    ("right trigger", 5, 1.),
];
/// Other names that people use.
const ALIASES: &[(&str, &str)] = &[
    ("return", "enter"),
    ("esc", "escape"),
    ("control", "ctrl"),
    ("command", "meta"),
    ("cmd", "meta"),
    ("option", "alt"),
    ("page up", "pageup"),
    ("page down", "pagedown"),
    (",", "comma"),
    (".", "period"),
    ("-", "minus"),
    ("=", "equal"),
    (";", "semicolon"),
    ("[", "bracketleft"),
    ("]", "bracketright"),
    ("`", "quoteleft"),
    ("backquote", "quoteleft"),
];

/// `KEY_KP_ENTER` is `kp enter`.
fn key_names() -> impl Iterator<Item = (String, u32)> {
    KEYS.iter().filter(|k| k.1 != 0).map(|(name, code, _)| {
        let name = name.trim_start_matches("KEY_").to_lowercase();
        (name.replace('_', " "), *code)
    })
}

/// The names of all keys, buttons and sticks, for somebody who writes bindings or a `press`.
pub(crate) fn describe() -> String {
    let own: Vec<String> = sources().keys().cloned().collect();
    let sticks = STICKS.iter().map(|(name, ..)| format!("pad {name}")).collect::<Vec<_>>();
    let others = ALIASES.iter().map(|(other, own)| format!("{other} = {own}")).collect::<Vec<_>>();
    format!(
        "Keys and buttons, for `Bindings::action`, `input.toml` and `press`:\n{}\n\nSticks and triggers, for \
         `Bindings::axis`, which also takes two keys such as `a/d`:\n{}\n\nOther names: {}\n",
        own.join(", "),
        sticks.join(", "),
        others.join(", ")
    )
}

/// Every source by its name.
pub(crate) fn sources() -> &'static BTreeMap<String, Source> {
    static ALL: OnceLock<BTreeMap<String, Source>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mouse = MOUSE.iter().map(|(name, n)| (format!("mouse {name}"), Source::Mouse(*n)));
        let pad = PAD.iter().map(|(name, n)| (format!("pad {name}"), Source::Pad(*n)));
        let triggers = TRIGGERS.iter().map(|(name, n)| (format!("pad {name}"), Source::Trigger(*n)));
        key_names().map(|(name, code)| (name, Source::Key(code))).chain(mouse).chain(pad).chain(triggers).collect()
    })
}

impl Source {
    pub(crate) fn parse(name: &str) -> Result<Self> {
        let name = name.trim().to_lowercase();
        let name = ALIASES.iter().find(|(other, _)| *other == name).map_or(name.as_str(), |(_, own)| own);
        sources().get(name).copied().ok_or_else(|| {
            Fault::new(format!("there is no key or button `{name}`"))
                .fix(closest(name, sources().keys().map(String::as_str)))
        })
    }

    pub(crate) fn name(self) -> String {
        sources().iter().find(|(_, own)| **own == self).map(|(name, _)| name.clone()).unwrap_or_default()
    }
}

impl Range {
    pub(crate) fn parse(name: &str) -> Result<Self> {
        let (flip, plain) = match name.trim().strip_prefix('-') {
            Some(rest) if !rest.is_empty() => (-1., rest.trim()),
            _ => (1., name.trim()),
        };
        if let Some(stick) = plain.strip_prefix("pad ")
            && let Some((_, axis, sign)) = STICKS.iter().find(|(own, ..)| *own == stick)
        {
            return Ok(Self::Stick(*axis, sign * flip));
        }
        // The key `/` itself is called `slash`.
        let Some((minus, plus)) = plain.split_once('/') else {
            return Err(Fault::new(format!("`{name}` is no axis"))
                .fix("write two keys such as `a/d`, or a stick such as `pad left x`"));
        };
        let side = |name: &str| if name.trim() == "none" { Ok(None) } else { Source::parse(name).map(Some) };
        let (minus, plus) = (side(minus)?, side(plus)?);
        Ok(if flip < 0. { Self::Pair(plus, minus) } else { Self::Pair(minus, plus) })
    }
}

/// Which keys, buttons and sticks belong to which action.
///
/// ```
/// use agentengine_game::Bindings;
/// let mut bindings = Bindings::default();
/// bindings.action("jump", ["space", "pad south"]).axis("walk", ["a/d", "left/right", "pad left x"]);
/// ```
///
/// The same as a file, `input.toml` in the folder of the game, whose lines replace those of the code:
///
/// ```toml
/// dead = 0.2          # How far a stick has to move to count. This is the default.
/// [actions]
/// jump = ["space", "pad south"]
/// [axes]
/// walk = ["a/d", "left/right", "pad left x"]
/// ```
///
/// Players change them on a page with [`ui.keys()`](crate::Pages::keys), which lists them in the order of the code.
#[derive(Clone, Debug, PartialEq)]
pub struct Bindings {
    actions: BTreeMap<String, Vec<String>>,
    axes: BTreeMap<String, Vec<String>>,
    dead: f64,
    list: List,
}

/// How a page shows the bindings.
#[derive(Clone, Debug, Default)]
struct List {
    lines: Vec<Line>,
    labels: BTreeMap<String, String>,
}
/// No key does anything else because of it.
impl PartialEq for List {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Line {
    /// The name of an action or axis.
    Name(String),
    /// A heading over those that follow.
    Group(String),
}

impl Default for Bindings {
    fn default() -> Self {
        Self { actions: BTreeMap::new(), axes: BTreeMap::new(), dead: 0.2, list: List::default() }
    }
}

impl Bindings {
    /// Keys are called as on an American keyboard: `space`, `a`, `left`, `f1`. Others are `mouse left`,
    /// `pad south`, `pad left trigger`.
    pub fn action<const N: usize>(&mut self, name: &str, sources: [&str; N]) -> &mut Self {
        self.list.lines.push(Line::Name(name.into()));
        self.actions.insert(name.into(), sources.map(str::to_owned).into());
        self
    }
    /// Two keys as `left/right`, or a stick as `pad left x`. Up is positive. A way without a key is `none`.
    pub fn axis<const N: usize>(&mut self, name: &str, sources: [&str; N]) -> &mut Self {
        self.list.lines.push(Line::Name(name.into()));
        self.axes.insert(name.into(), sources.map(str::to_owned).into());
        self
    }
    /// What the page with the keys calls it, in place of its name. The two ways of an axis are written like its keys:
    /// `Lean left/Lean right`. Without a text the page does not show it.
    pub fn label(&mut self, name: &str, label: &str) -> &mut Self {
        self.list.labels.insert(name.into(), label.into());
        self
    }
    /// A heading on that page, over all that come after it.
    pub fn group(&mut self, heading: &str) -> &mut Self {
        self.list.lines.push(Line::Group(heading.into()));
        self
    }
    pub(crate) fn label_of(&self, name: &str) -> Option<&str> {
        self.list.labels.get(name).map(String::as_str)
    }
    /// In the order of the code, then what only a file knows.
    pub(crate) fn lines(&self) -> Vec<Line> {
        let mut lines: Vec<Line> = Vec::new();
        let own = self.list.lines.iter().cloned();
        for line in own.chain(self.axes.keys().chain(self.actions.keys()).cloned().map(Line::Name)) {
            let known = match &line {
                Line::Name(name) => self.actions.contains_key(name) || self.axes.contains_key(name),
                Line::Group(_) => true,
            };
            if known && !lines.contains(&line) {
                lines.push(line);
            }
        }
        lines
    }
    /// Give an axis or an action other keys.
    pub(crate) fn change(&mut self, name: &str, sources: Vec<String>) {
        match self.axes.get_mut(name) {
            Some(axis) => *axis = sources,
            None => drop(self.actions.insert(name.into(), sources)),
        }
    }
    pub(crate) fn sources_of(&self, name: &str) -> Option<&Vec<String>> {
        self.axes.get(name).or_else(|| self.actions.get(name))
    }
    /// Those that are different in `other`, with the sources that they have there.
    pub(crate) fn changes(&self, other: &Self) -> BTreeMap<String, Vec<String>> {
        let all = other.axes.iter().chain(&other.actions);
        let changed = all.filter(|(name, sources)| self.sources_of(name) != Some(*sources));
        changed.map(|(name, sources)| (name.clone(), sources.clone())).collect()
    }
    /// Take a key or a button from all that have it so far, for something that needs it more: `keys.free("pad left")`
    /// before the cross chooses a weapon. An axis loses the whole pair. Nothing loses its last way for the keyboard or
    /// for the gamepad. Tells whether nobody has it now.
    pub fn free(&mut self, source: &str) -> bool {
        let is_pad = |source: &str| source.contains("pad ");
        let mut is_free = true;
        for sources in self.actions.values_mut().chain(self.axes.values_mut()) {
            while let Some(at) = sources.iter().position(|own| own.split('/').any(|half| half.trim() == source)) {
                if sources.iter().filter(|own| is_pad(own) == is_pad(source)).count() < 2 {
                    is_free = false;
                    break;
                }
                sources.remove(at);
            }
        }
        is_free
    }
    pub fn actions(&self) -> &BTreeMap<String, Vec<String>> {
        &self.actions
    }
    pub fn axes(&self) -> &BTreeMap<String, Vec<String>> {
        &self.axes
    }

    /// Take over what a file says about some or all of them.
    pub fn read(&mut self, path: &str, text: &str) -> Result<()> {
        let file: toml::Table = toml::from_str(text).map_err(|e| {
            let line = e.span().map_or(0, |span| 1 + text[..span.start].matches('\n').count() as u32);
            Fault::new(e.message().trim().replace('\n', ", ")).at(path, line).fix("correct the TOML")
        })?;
        let line = |word: &str| 1 + text.lines().position(|line| line.contains(word)).unwrap_or(0) as u32;
        let mut next = self.clone();
        for (part, value) in &file {
            let list = match part.as_str() {
                "actions" => &mut next.actions,
                "axes" => &mut next.axes,
                "dead" => {
                    let number = value.as_float().or(value.as_integer().map(|n| n as f64));
                    next.dead = number.filter(|n| (0.0..1.0).contains(n)).ok_or_else(|| {
                        Fault::new("`dead` is a number from 0 up to 1").at(path, line("dead")).fix("write dead = 0.2")
                    })?;
                    continue;
                }
                other => {
                    return Err(Fault::new(format!("there is no part `{other}`"))
                        .at(path, line(other))
                        .fix(closest(other, ["actions", "axes", "dead"].into_iter())));
                }
            };
            let entries = value.as_table().ok_or_else(|| {
                Fault::new(format!("`{part}` is a table")).at(path, line(part)).fix(format!("start it with [{part}]"))
            })?;
            for (name, sources) in entries {
                let one = sources.as_str().map(|s| vec![s.to_owned()]);
                let many =
                    sources.as_array().map(|list| list.iter().filter_map(|s| Some(s.as_str()?.into())).collect());
                let sources = one.or(many).ok_or_else(|| {
                    Fault::new(format!("`{name}` needs a list of keys"))
                        .at(path, line(name))
                        .fix(format!("write {name} = [\"space\"]"))
                })?;
                list.insert(name.clone(), sources);
            }
        }
        next.parse().map_err(|fault| {
            let word = fault.cause.split('`').nth(1).unwrap_or_default().to_owned();
            fault.at(path, line(&word))
        })?;
        *self = next;
        Ok(())
    }

    /// As a file that [`read`](Self::read) takes.
    pub fn to_toml(&self) -> String {
        let list = |map: &BTreeMap<String, Vec<String>>| {
            map.iter().map(|(name, sources)| format!("{name:?} = {sources:?}\n")).collect::<String>()
        };
        format!("dead = {:?}\n\n[actions]\n{}\n[axes]\n{}", self.dead, list(&self.actions), list(&self.axes))
    }

    pub(crate) fn check(&self) -> Result<()> {
        self.parse().map(drop)
    }
    fn parse(&self) -> Result<Parsed> {
        let within = |name: &String, fault: Fault| Fault { cause: format!("{} for `{name}`", fault.cause), ..fault };
        let mut parsed = Parsed::default();
        for (name, sources) in &self.actions {
            let sources = sources.iter().map(|s| Source::parse(s)).collect::<Result<_>>();
            parsed.actions.insert(name.clone(), sources.map_err(|f| within(name, f))?);
        }
        for (name, sources) in &self.axes {
            let sources = sources.iter().map(|s| Range::parse(s)).collect::<Result<_>>();
            parsed.axes.insert(name.clone(), sources.map_err(|f| within(name, f))?);
        }
        Ok(parsed)
    }
}

#[derive(Clone, Debug, Default)]
struct Parsed {
    actions: BTreeMap<String, Vec<Source>>,
    axes: BTreeMap<String, Vec<Range>>,
}

/// What the player used last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Device {
    #[default]
    Keyboard,
    Pad,
}

/// An action that somebody holds without a key.
#[derive(Clone, Debug)]
struct Hold {
    /// After so many ticks it is released.
    ticks: Option<u32>,
}
impl Hold {
    /// One tick is over.
    fn goes_on(&mut self) -> bool {
        self.ticks = self.ticks.map(|ticks| ticks.saturating_sub(1));
        self.ticks != Some(0)
    }
}

/// What the game asks for while it reads the controls.
#[derive(Clone, Debug, Default)]
pub(crate) struct Asks {
    pub unknown: BTreeSet<String>,
    pub rebind: Vec<(String, Vec<String>)>,
    /// Somebody wants to know what the game looks at in this state.
    pub heard: Option<Heard>,
}

/// What a game has looked at, by the names that it used. Bots try these and nothing else.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Heard {
    pub actions: BTreeSet<String>,
    pub axes: BTreeSet<String>,
    pub pointer: bool,
    /// The motion of the mouse.
    pub motion: bool,
    pub wheel: bool,
    pub text: bool,
}
#[cfg(not(feature = "packaged"))]
impl Heard {
    /// Whether that was more than before.
    pub fn add(&mut self, other: Self) -> bool {
        let before = self.clone();
        self.actions.extend(other.actions);
        self.axes.extend(other.axes);
        self.pointer |= other.pointer;
        self.motion |= other.motion;
        self.wheel |= other.wheel;
        self.text |= other.text;
        *self != before
    }
}

/// What the player does, as one tick sees it.
///
/// Where a method takes the name of an action, it also takes a key such as `"space"`, `"w"`, `"mouse left"`
/// or `"pad south"`, and an axis can be two keys, `"a/d"`. So a small game needs no bindings.
#[derive(Clone, Debug)]
pub struct Controls {
    bindings: Arc<Bindings>,
    parsed: Parsed,
    down: BTreeSet<Source>,
    pressed: BTreeSet<Source>,
    released: BTreeSet<Source>,
    /// Actions by name, and until when.
    held: BTreeMap<String, Hold>,
    /// The same for keys. They are in `down` too, so they do all that a finger does.
    keys: BTreeMap<Source, Hold>,
    tapped: BTreeSet<String>,
    lifted: BTreeSet<String>,
    axes: BTreeMap<String, f64>,
    sticks: [f64; 6],
    pointer: Vec2,
    motion: Vec2,
    /// The motion that the last tick has seen.
    turned: Vec2,
    wheel: Vec2,
    text: String,
    device: Device,
    focused: bool,
    last: Option<Source>,
    /// Of the picture, in the units of the canvas.
    pub(crate) size: Vec2,
    /// From the pixels of the window to the canvas.
    pub(crate) scale: f64,
    /// Pixels of the window per point.
    density: f64,
    /// The mouse only turns the view.
    captured: bool,
    pub(crate) eye: Option<crate::view::Eye>,
    /// How the flat world lies on the canvas.
    pub(crate) flat: Option<crate::Flat>,
    pub(crate) asks: RefCell<Asks>,
    /// What the game does not hear of, for somebody who asks why. Mostly nothing, and these hands are copied in every tick.
    #[cfg(not(feature = "packaged"))]
    pub(crate) aside: Option<Box<acts::Aside>>,
}

impl Controls {
    pub(crate) fn new(bindings: Bindings) -> Result<Self> {
        Ok(Self {
            parsed: bindings.parse()?,
            bindings: Arc::new(bindings),
            down: BTreeSet::new(),
            pressed: BTreeSet::new(),
            released: BTreeSet::new(),
            held: BTreeMap::new(),
            keys: BTreeMap::new(),
            tapped: BTreeSet::new(),
            lifted: BTreeSet::new(),
            axes: BTreeMap::new(),
            sticks: [0.; 6],
            pointer: Vec2::ZERO,
            motion: Vec2::ZERO,
            turned: Vec2::ZERO,
            wheel: Vec2::ZERO,
            text: String::new(),
            device: Device::Keyboard,
            focused: true,
            last: None,
            size: Vec2::new(1600., 900.),
            scale: 1.,
            density: 1.,
            captured: false,
            eye: None,
            flat: None,
            asks: RefCell::default(),
            #[cfg(not(feature = "packaged"))]
            aside: None,
        })
    }

    /// Went down since the last tick.
    pub fn pressed(&self, action: &str) -> bool {
        self.hear(|heard| {
            heard.actions.insert(action.into());
        });
        self.tapped.contains(action) || self.any(action, |source| self.pressed.contains(&source))
    }
    /// Is down. Also true for a tap that began and ended since the last tick.
    pub fn held(&self, action: &str) -> bool {
        self.hear(|heard| {
            heard.actions.insert(action.into());
        });
        self.held.contains_key(action)
            || self.tapped.contains(action)
            || self.any(action, |source| self.down.contains(&source) || self.pressed.contains(&source))
    }
    /// Went up since the last tick.
    pub fn released(&self, action: &str) -> bool {
        self.hear(|heard| {
            heard.actions.insert(action.into());
        });
        self.lifted.contains(action) || self.any(action, |source| self.released.contains(&source))
    }

    /// Write down for a bot what the game looks at.
    fn hear(&self, what: impl FnOnce(&mut Heard)) {
        if let Some(heard) = &mut self.asks.borrow_mut().heard {
            what(heard);
        }
    }

    fn any(&self, action: &str, is: impl Fn(Source) -> bool) -> bool {
        match self.parsed.actions.get(action) {
            Some(sources) => sources.iter().any(|source| is(*source)),
            None => match Source::parse(action) {
                Ok(source) => is(source),
                Err(_) => {
                    self.asks.borrow_mut().unknown.insert(action.into());
                    false
                }
            },
        }
    }

    /// From -1 to 1. The strongest of its keys and sticks counts.
    pub fn axis(&self, axis: &str) -> f32 {
        self.hear(|heard| {
            heard.axes.insert(axis.into());
        });
        if let Some(value) = self.axes.get(axis) {
            return *value as f32;
        }
        let own;
        let ranges = match self.parsed.axes.get(axis) {
            Some(ranges) => ranges.as_slice(),
            None => match Range::parse(axis) {
                Ok(range) => {
                    own = [range];
                    &own
                }
                Err(_) => {
                    self.asks.borrow_mut().unknown.insert(axis.into());
                    return 0.;
                }
            },
        };
        let is_down =
            |source: &Source| f64::from(u8::from(self.down.contains(source) || self.pressed.contains(source)));
        let side = |source: &Option<Source>| source.as_ref().map_or(0., is_down);
        let value = |range: &Range| match range {
            Range::Pair(minus, plus) => side(plus) - side(minus),
            Range::Stick(axis, sign) => {
                let value = self.sticks[usize::from(*axis)] * sign;
                let dead = self.bindings.dead;
                ((value.abs() - dead) / (1. - dead)).clamp(0., 1.) * value.signum()
            }
        };
        ranges.iter().map(value).fold(0., |a: f64, b| if b.abs() > a.abs() { b } else { a }) as f32
    }

    /// Two axes as a direction, never longer than 1.
    pub fn vector(&self, x: &str, y: &str) -> Vec2 {
        Vec2::new(self.axis(x), self.axis(y)).limit_length(1.)
    }

    /// The pointer on the canvas, from its upper left corner. See [`Frame::size`](crate::Frame::size).
    pub fn pointer(&self) -> Vec2 {
        self.hear(|heard| heard.pointer = true);
        self.pointer
    }
    /// The pointer in a flat world, seen as [`Frame::flat`](crate::Frame::flat) shows it.
    pub fn pointer_in(&self, center: Vec2, height: f64) -> Vec2 {
        crate::Flat::new(center, height, self.size).to_world(self.pointer())
    }
    /// The pointer in the flat world, as the [`Camera2`](crate::sprite::Camera2) or [`Frame::flat`](crate::Frame::flat)
    /// has shown it in the last picture.
    pub fn pointer2(&self) -> Vec2 {
        let pointer = self.pointer();
        self.flat.map_or(Vec2::ZERO, |flat| flat.to_world(pointer))
    }
    /// From the camera through the pointer into the scene: a point and a direction of length 1. The camera is
    /// that of the last tick. `None` without one.
    pub fn ray(&self) -> Option<(Vec3, Vec3)> {
        let pointer = self.pointer();
        self.eye.as_ref().map(|eye| eye.ray(pointer, self.size))
    }
    /// Where the pointer is on level ground of this height, for a game that is seen from above:
    /// `if input.pressed("mouse left") && let Some(to) = input.ground(0.) { send.push(Command::Go { to }) }`.
    pub fn ground(&self, height: f64) -> Option<Vec3> {
        let pointer = self.pointer();
        self.eye.as_ref()?.ground(pointer, self.size, height)
    }
    /// What the pointer is on, with the place: the first collider under it. `.entity` says whose it is.
    #[cfg(feature = "physics")]
    pub fn hit(&self, physics: &crate::physics::Physics) -> Option<crate::physics::Hit> {
        let (from, way) = self.ray()?;
        physics.ray(from, way, 10_000., &crate::physics::Filter::all())
    }
    /// How far the pointer moved since the last tick, in units of the canvas. While the mouse is captured, see
    /// [`Game::mouse`](crate::Game::mouse), it is in points of the mouse, so the view turns as fast in every window.
    /// For a camera see [`View`](crate::View).
    pub fn motion(&self) -> Vec2 {
        self.hear(|heard| heard.motion = true);
        self.motion
    }
    /// In lines, to the right and up, since the last tick.
    pub fn wheel(&self) -> Vec2 {
        self.hear(|heard| heard.wheel = true);
        self.wheel
    }
    /// What was typed since the last tick.
    pub fn text(&self) -> &str {
        self.hear(|heard| heard.text = true);
        &self.text
    }
    /// To show `Space` or the button of a gamepad in a hint.
    pub fn device(&self) -> Device {
        self.device
    }
    /// The player looks at the window. Without focus no key is down.
    pub fn focused(&self) -> bool {
        self.focused
    }
    pub fn bindings(&self) -> &Bindings {
        &self.bindings
    }
    /// The key or button that went down since the last tick, for a menu that asks for a new one.
    pub fn last_pressed(&self) -> Option<String> {
        self.last.map(Source::name)
    }
    /// Give an action or axis other keys from the next tick on, and remember them for this player.
    pub fn rebind(&self, action: &str, sources: &[&str]) {
        self.asks.borrow_mut().rebind.push((action.into(), sources.iter().map(|s| (*s).into()).collect()));
    }

    pub(crate) fn set_bindings(&mut self, bindings: Bindings) -> Result<()> {
        self.parsed = bindings.parse()?;
        self.bindings = Arc::new(bindings);
        Ok(())
    }
    pub(crate) fn share_bindings(&self) -> Arc<Bindings> {
        self.bindings.clone()
    }

    /// Changed bindings, if all their names are right.
    pub(crate) fn rebound(&self, changes: Vec<(String, Vec<String>)>) -> Result<Bindings> {
        let mut next = (*self.bindings).clone();
        changes.into_iter().for_each(|(name, sources)| next.change(&name, sources));
        next.parse().map(|_| next)
    }

    /// After a tick: what happened before it is over.
    pub(crate) fn end_tick(&mut self) {
        self.pressed.clear();
        self.released.clear();
        self.tapped.clear();
        self.lifted.clear();
        self.turned = std::mem::take(&mut self.motion);
        (self.wheel, self.last) = (Vec2::ZERO, None);
        self.text.clear();
        #[cfg(not(feature = "packaged"))]
        {
            self.aside = None;
        }
        let lifted = &mut self.lifted;
        self.held.retain(|name, hold| {
            let goes_on = hold.goes_on();
            if !goes_on {
                lifted.insert(name.clone());
            }
            goes_on
        });
        let mut keys = std::mem::take(&mut self.keys);
        keys.retain(|source, hold| {
            let goes_on = hold.goes_on();
            if !goes_on {
                self.finger(*source, false);
            }
            goes_on
        });
        self.keys = keys;
    }

    /// Whether the mouse only turns the view. What it did before that turns nothing.
    pub(crate) fn capture(&mut self, captured: bool) {
        if std::mem::replace(&mut self.captured, captured) != captured {
            (self.motion, self.turned) = (Vec2::ZERO, Vec2::ZERO);
        }
    }

    /// Whether the mouse only turns the view, as [`Game::mouse`](crate::Game::mouse) has asked for. Then
    /// [`motion`](Self::motion) is for the camera, and the pointer stands still.
    pub fn captured(&self) -> bool {
        self.captured
    }

    /// Whoever pressed something by its name lets it go, and what happened since the last tick is forgotten. What a
    /// person holds stays down.
    pub(crate) fn let_go(&mut self) {
        let keys = std::mem::take(&mut self.keys);
        keys.into_keys().for_each(|source| self.finger(source, false));
        self.held.clear();
        let axes = std::mem::take(&mut self.axes);
        axes.into_keys().for_each(|name| self.stick(&name, 0.));
        (self.pressed, self.released) = (BTreeSet::new(), BTreeSet::new());
        (self.tapped, self.lifted) = (BTreeSet::new(), BTreeSet::new());
    }

    /// The motion that a picture between the last two ticks does not show yet: what came after them, and the part of
    /// the last one that the picture is still away from.
    pub(crate) fn unseen(&self, weight: f64) -> Vec2 {
        self.motion + self.turned * (1. - weight)
    }

    /// Of a window whose picture has this many pixels.
    pub(crate) fn resize(&mut self, pixels: [u32; 2], canvas: Vec2) {
        let scale = crate::frame::scale(pixels, canvas);
        self.scale = 1. / scale;
        self.size = Vec2::new((f64::from(pixels[0]) / scale) as f32, (f64::from(pixels[1]) / scale) as f32);
    }

    /// Whether the game has a use for this key.
    /// Whether the game uses a key, by its name.
    pub(crate) fn has(&self, name: &str) -> bool {
        matches!(Source::parse(name), Ok(Source::Key(code)) if self.uses(code))
    }
    pub(crate) fn uses(&self, code: u32) -> bool {
        let key = Source::Key(code);
        let pairs = self.parsed.axes.values().flatten();
        self.parsed.actions.values().flatten().any(|source| *source == key)
            || pairs.into_iter().any(|range| matches!(range, Range::Pair(a, b) if [a, b].contains(&&Some(key))))
    }

    fn set(&mut self, source: Source, down: bool) {
        if down {
            if self.down.insert(source) {
                self.pressed.insert(source);
                self.last = Some(source);
                // Also for one that nobody really pressed: `press "pad south"` of a script.
                let pad = matches!(source, Source::Pad(_) | Source::Trigger(_));
                self.device = if pad { Device::Pad } else { Device::Keyboard };
            }
        } else if self.down.remove(&source) {
            self.released.insert(source);
        }
    }

    /// What the player uses, also when the interface takes it and the game never hears of it.
    pub(crate) fn notice(&mut self, event: &Input) {
        self.device = match event {
            Input::Key { repeat: false, .. } | Input::Button { .. } => Device::Keyboard,
            Input::PadButton { .. } => Device::Pad,
            Input::PadAxis { value, .. } if f64::from(value.abs()) > self.bindings.dead => Device::Pad,
            _ => return,
        }
    }
    /// The same for the name of a key, a button or a stick. That of an action tells nothing.
    pub(crate) fn notice_name(&mut self, name: &str) {
        self.device = match Source::parse(name) {
            Ok(Source::Key(_) | Source::Mouse(_)) => Device::Keyboard,
            Ok(Source::Pad(_) | Source::Trigger(_)) => Device::Pad,
            Err(_) if name.starts_with("pad ") => Device::Pad,
            Err(_) => return,
        }
    }

    pub(crate) fn input(&mut self, event: &Input) {
        self.notice(event);
        match event {
            Input::Key { code, down, repeat: false, .. } => self.set(Source::Key(*code), *down),
            Input::Text(text) | Input::Commit(text) | Input::Paste { text, .. } => self.text.push_str(text),
            Input::Button { button, down, at, .. } => {
                self.pointer = *at * self.scale;
                self.set(Source::Mouse(*button), *down);
            }
            Input::Move { at, delta } => {
                self.pointer = *at * self.scale;
                self.motion += *delta * if self.captured { 1. / self.density } else { self.scale };
            }
            Input::Resize { scale, .. } if *scale > 0. => self.density = f64::from(*scale),
            Input::Wheel { delta, .. } => self.wheel += *delta,
            // A touchpad tells pixels.
            Input::Pan(delta) => self.wheel += *delta * 0.05,
            Input::PadButton { button, down } => self.set(Source::Pad(*button), *down),
            Input::PadAxis { axis, value } if usize::from(*axis) < self.sticks.len() => {
                self.sticks[usize::from(*axis)] = f64::from(*value);
                if TRIGGERS.iter().any(|(_, trigger)| trigger == axis) {
                    self.set(Source::Trigger(*axis), *value > 0.5);
                }
            }
            Input::Focus(focused) => {
                self.focused = *focused;
                if !focused {
                    self.released.extend(std::mem::take(&mut self.down));
                    self.sticks = [0.; 6];
                }
            }
            _ => {}
        }
    }

    /// A key, a button or a trigger, as if somebody had a finger on it.
    fn finger(&mut self, source: Source, down: bool) {
        self.device =
            if matches!(source, Source::Pad(_) | Source::Trigger(_)) { Device::Pad } else { Device::Keyboard };
        if let Source::Trigger(axis) = source {
            self.sticks[usize::from(axis)] = f64::from(u8::from(down));
        }
        self.set(source, down);
    }
    /// A stick by its name, for the axes that are bound to it. Every other name is that of an axis itself.
    fn stick(&mut self, name: &str, value: f64) {
        if !self.parsed.axes.contains_key(name)
            && let Ok(Range::Stick(axis, sign)) = Range::parse(name)
        {
            self.input(&Input::PadAxis { axis, value: (value * sign) as f32 });
        }
    }

    /// Press an action or a key by its name. After `ticks` it is released, or with `None` when told.
    pub(crate) fn hold(&mut self, name: &str, ticks: Option<u32>) -> Result<()> {
        // One tick is a tap.
        let hold = Hold { ticks: ticks.map(|n| n.max(1)) };
        match self.known(name)? {
            Some(source) => {
                #[cfg(not(feature = "packaged"))]
                if self.down.contains(&source) {
                    self.aside.get_or_insert_default().again.push(source);
                }
                self.finger(source, true);
                self.keys.insert(source, hold);
            }
            None => {
                self.held.insert(name.into(), hold);
                self.tapped.insert(name.into());
            }
        }
        Ok(())
    }
    pub(crate) fn release(&mut self, name: &str) -> Result<()> {
        match self.known(name)? {
            Some(source) => {
                self.keys.remove(&source);
                self.finger(source, false);
            }
            None if self.held.remove(name).is_some() => {
                self.lifted.insert(name.into());
            }
            None => {}
        }
        Ok(())
    }
    /// Move an axis by its name until told otherwise. `None` gives it back to the keys.
    pub(crate) fn push(&mut self, name: &str, value: Option<f64>) -> Result<()> {
        if self.parsed.actions.contains_key(name) {
            let fix = format!("use `press` or `hold`: {{\"name\": \"{name}\"}}");
            return Err(Fault::new(format!("`{name}` is an action, not an axis")).fix(fix));
        }
        if !self.parsed.axes.contains_key(name) && Range::parse(name).is_err() {
            return Err(self.missing("axis", name, self.parsed.axes.keys()));
        }
        self.notice_name(name);
        self.stick(name, value.unwrap_or(0.).clamp(-1., 1.));
        match value {
            Some(value) => self.axes.insert(name.into(), value.clamp(-1., 1.)),
            None => self.axes.remove(name),
        };
        Ok(())
    }
    /// On the canvas.
    pub(crate) fn point(&mut self, at: Vec2) {
        self.motion += at - self.pointer;
        self.pointer = at;
    }
    /// It was somewhere else only for a while, and that was no motion.
    #[cfg(not(feature = "packaged"))]
    pub(crate) fn put_pointer(&mut self, at: Vec2) {
        self.pointer = at;
    }
    /// The mouse moves by so many points while the game has captured it.
    pub(crate) fn turn(&mut self, by: Vec2) {
        self.motion += by;
    }

    /// `None` is an action, whose name counts more than that of a key.
    fn known(&self, name: &str) -> Result<Option<Source>> {
        if self.parsed.actions.contains_key(name) {
            return Ok(None);
        }
        if let Ok(source) = Source::parse(name) {
            return Ok(Some(source));
        }
        if self.parsed.axes.contains_key(name) {
            let fix = format!("move it with `axis`: {{\"name\": \"{name}\", \"value\": 1}}");
            return Err(Fault::new(format!("`{name}` is an axis, not an action")).fix(fix));
        }
        let mut fault = self.missing("action or key", name, self.parsed.actions.keys());
        if !self.parsed.actions.is_empty() && !fault.fix.starts_with("did you mean") {
            let key = closest(&name.replace(['-', ':', '_'], " "), sources().keys().map(String::as_str));
            fault.fix = match key.starts_with("did you mean") {
                true => key,
                false => format!("{}, or a key such as `space`, `mouse left` or `pad south`", fault.fix),
            };
        }
        Err(fault)
    }
    pub(crate) fn missing<'a>(&self, what: &str, name: &str, known: impl Iterator<Item = &'a String>) -> Fault {
        let fix = closest(name, known.map(String::as_str));
        let fix = if self.parsed.actions.is_empty() && self.parsed.axes.is_empty() {
            "bind it in `Game::settings`, or use a key such as `space`, `mouse left` or `a/d`".into()
        } else {
            fix
        };
        Fault::new(format!("there is no {what} `{name}`")).fix(fix)
    }
    /// For a name that the game itself asked for.
    pub(crate) fn unknown(&self, name: &str) -> Fault {
        self.missing("action or axis", name, self.parsed.actions.keys().chain(self.parsed.axes.keys()))
    }

    /// All that is down or pushed at the moment, by its name, with how far.
    pub(crate) fn fingers(&self) -> BTreeMap<String, f64> {
        let mut all: BTreeMap<String, f64> = self.down.iter().map(|source| (source.name(), 1.)).collect();
        all.extend(self.held.keys().chain(&self.tapped).map(|name| (name.clone(), 1.)));
        all.extend(self.axes.iter().map(|(name, value)| (name.clone(), *value)));
        let stick = |(name, axis, _): &(&str, u8, f64)| (format!("pad {name}"), self.sticks[usize::from(*axis)]);
        all.extend(STICKS.iter().map(stick).filter(|(_, value)| value.abs() > self.bindings.dead));
        all
    }
    /// What a key of [`fingers`](Self::fingers) is for, such as `jump (space)`.
    pub(crate) fn meaning(&self, finger: &str) -> String {
        let is = |one: &str| one == finger || Source::parse(one).is_ok_and(|source| source.name() == finger);
        // `a/d` are two keys of an axis.
        let has = |all: &Vec<String>| all.iter().any(|one| is(one) || one.split('/').any(is));
        let all = self.bindings.actions.iter().chain(&self.bindings.axes);
        let names: Vec<&str> = all.filter(|(_, sources)| has(sources)).map(|(name, _)| name.as_str()).collect();
        if names.is_empty() { finger.to_owned() } else { format!("{} ({finger})", names.join(", ")) }
    }
    /// How far the mouse has moved since the last tick, or in it.
    pub(crate) fn turning(&self) -> bool {
        self.motion != Vec2::ZERO || self.turned != Vec2::ZERO
    }

    /// For somebody who wants to play.
    pub(crate) fn to_value(&self) -> Value {
        let actions = self
            .bindings
            .actions
            .iter()
            .map(|(name, sources)| (name.clone(), json!({"keys": sources, "held": self.held(name)})));
        let axes = self
            .bindings
            .axes
            .iter()
            .map(|(name, sources)| (name.clone(), json!({"keys": sources, "value": self.axis(name)})));
        let mut all = json!({
            "actions": Value::Object(actions.collect()),
            "axes": Value::Object(axes.collect()),
            "pointer": self.pointer.to_array(),
            "canvas": self.size.to_array(),
        });
        if self.bindings.actions.is_empty() && self.bindings.axes.is_empty() {
            all["note"] = "this game names no actions; press keys such as `space`, `w` or `mouse left`".into();
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn controls() -> Controls {
        let mut bindings = Bindings::default();
        bindings.action("jump", ["space", "pad south"]).axis("walk", ["a/d", "pad left x"]);
        Controls::new(bindings).unwrap()
    }
    fn key(name: &str, down: bool) -> Input {
        let Source::Key(code) = Source::parse(name).unwrap() else { panic!("{name}") };
        Input::Key { code, label: code, down, repeat: false }
    }

    #[test]
    fn a_key_goes_to_who_needs_it_more() {
        let mut keys = Bindings::default();
        keys.axis("right", ["a/d", "pad left x", "pad left/pad right"]).axis("lean", ["pad left/pad right"]);
        keys.action("dash", ["space", "pad south"]).action("menu", ["escape"]);
        assert!(keys.free("pad up") && !keys.free("pad left") && !keys.free("escape"));
        assert_eq!(keys.axes()["right"], ["a/d", "pad left x"]);
        assert_eq!((keys.axes()["lean"].len(), keys.actions()["menu"].len()), (1, 1));
    }

    #[test]
    fn a_tap_between_two_ticks_is_seen_once() {
        let mut c = controls();
        c.input(&key("space", true));
        c.input(&key("space", false));
        assert!(c.pressed("jump") && c.held("jump") && c.released("jump") && c.pressed("space"));
        c.end_tick();
        assert!(!c.pressed("jump") && !c.held("jump") && !c.released("jump"));
    }

    #[test]
    fn sticks_have_a_dead_zone_and_lose_against_a_key() {
        let mut c = controls();
        c.input(&Input::PadAxis { axis: 0, value: 0.15 });
        assert_eq!((c.axis("walk"), c.device()), (0., Device::Keyboard));
        c.input(&Input::PadAxis { axis: 0, value: -0.6 });
        assert!((c.axis("walk") + 0.5).abs() < 1e-6 && c.device() == Device::Pad);
        c.input(&key("d", true));
        assert_eq!(c.axis("walk"), 1.);
        c.input(&Input::PadAxis { axis: 1, value: 1. });
        assert_eq!(c.axis("pad left y"), -1., "down is negative");
        c.input(&Input::Focus(false));
        c.end_tick();
        assert_eq!(c.axis("walk"), 0.);
    }

    #[test]
    fn an_action_is_pressed_by_name() {
        let mut c = controls();
        c.hold("jump", Some(2)).unwrap();
        assert!(c.pressed("jump"));
        c.end_tick();
        assert!(!c.pressed("jump") && c.held("jump"));
        c.end_tick();
        assert!(!c.held("jump") && c.released("jump"));
        c.hold("d", None).unwrap();
        assert_eq!(c.axis("walk"), 1., "a key held by name moves its axis");
        c.hold("Space", Some(1)).unwrap();
        assert!(c.pressed("jump") && c.pressed("space"), "and a pressed one does its action");
        c.end_tick();
        assert!(!c.held("jump") && c.released("jump") && c.held("d"));
        assert!(c.hold("jmup", None).unwrap_err().fix.contains("`jump`"));
        c.pressed("jmup");
        assert!(c.asks.borrow().unknown.contains("jmup"));
    }

    #[test]
    fn a_pad_by_name_is_a_pad_and_everything_can_be_let_go() {
        let mut c = controls();
        c.hold("pad south", None).unwrap();
        assert!(c.held("jump") && c.device() == Device::Pad);
        c.hold("d", None).unwrap();
        assert_eq!((c.axis("walk"), c.device()), (1., Device::Keyboard));
        c.release("d").unwrap();
        c.end_tick();
        c.push("pad left x", Some(-1.)).unwrap();
        assert_eq!(
            (c.axis("walk"), c.axis("pad left x"), c.device()),
            (-1., -1., Device::Pad),
            "what is bound to it moves"
        );
        // A person has a finger on a key too.
        c.input(&key("a", true));
        c.let_go();
        assert!(!c.held("jump") && !c.released("jump") && c.axis("pad left x") == 0. && c.held("a"));
        c.input(&key("a", false));
        assert_eq!(c.axis("walk"), 0.);
    }

    #[test]
    fn a_wrong_name_leads_to_the_action_or_the_key() {
        let mut c = controls();
        let mut fix = |name: &str| c.hold(name, None).unwrap_err().fix;
        assert_eq!((fix("jmp"), fix("pad-south")), ("did you mean `jump`?".into(), "did you mean `pad south`?".into()));
        assert_eq!(fix("something"), "use one of: jump, or a key such as `space`, `mouse left` or `pad south`");
    }

    #[test]
    fn a_file_changes_some_bindings_and_names_its_mistakes() {
        let mut b = (*controls().bindings).clone();
        b.read("input.toml", "[actions]\njump = \"w\"\n").unwrap();
        assert_eq!(b.actions["jump"], ["w"]);
        assert_eq!(b.axes["walk"].len(), 2);
        let fault = b.read("input.toml", "[actions]\njump = [\"spce\"]\n").unwrap_err();
        assert_eq!((fault.line, fault.fix.contains("`space`")), (2, true), "{fault}");
        assert!(b.read("input.toml", "[action]\n").unwrap_err().fix.contains("actions"));
        let mut again = Bindings::default();
        again.read("input.toml", &b.to_toml()).unwrap();
        assert_eq!(again, b);
    }

    #[test]
    fn every_name_leads_back_to_its_source() {
        for name in sources().keys() {
            assert_eq!(Source::parse(name).unwrap().name(), *name);
        }
    }
}
