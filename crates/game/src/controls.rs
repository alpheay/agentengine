//! Keys, mouse and gamepad as named actions.
//!
//! A press is kept until a tick has seen it, so a tap between two ticks is not lost. Whoever plays
//! through the socket presses the same actions by name.
use agentengine_core::{Fault, Result, Vec2, Vec3};
use agentengine_platform::{Input, KEYS};
use agentengine_reflect::{Value, closest, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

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
enum Range {
    Pair(Source, Source),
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
fn sources() -> &'static BTreeMap<String, Source> {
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

    fn name(self) -> String {
        sources().iter().find(|(_, own)| **own == self).map(|(name, _)| name.clone()).unwrap_or_default()
    }
}

impl Range {
    fn parse(name: &str) -> Result<Self> {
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
        let (minus, plus) = (Source::parse(minus)?, Source::parse(plus)?);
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
#[derive(Clone, Debug, PartialEq)]
pub struct Bindings {
    actions: BTreeMap<String, Vec<String>>,
    axes: BTreeMap<String, Vec<String>>,
    dead: f64,
}

impl Default for Bindings {
    fn default() -> Self {
        Self { actions: BTreeMap::new(), axes: BTreeMap::new(), dead: 0.2 }
    }
}

impl Bindings {
    /// Keys are called as on an American keyboard: `space`, `a`, `left`, `f1`. Others are `mouse left`,
    /// `pad south`, `pad left trigger`.
    pub fn action<const N: usize>(&mut self, name: &str, sources: [&str; N]) -> &mut Self {
        self.actions.insert(name.into(), sources.map(str::to_owned).into());
        self
    }
    /// Two keys as `left/right`, or a stick as `pad left x`. Up is positive.
    pub fn axis<const N: usize>(&mut self, name: &str, sources: [&str; N]) -> &mut Self {
        self.axes.insert(name.into(), sources.map(str::to_owned).into());
        self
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
}

/// What the player does, as one tick sees it.
///
/// Where a method takes the name of an action, it also takes a key such as `"space"`, `"w"`, `"mouse left"`
/// or `"pad south"`, and an axis can be two keys, `"a/d"`. So a small game needs no bindings.
#[derive(Clone, Debug)]
pub struct Controls {
    bindings: Bindings,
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
}

impl Controls {
    pub(crate) fn new(bindings: Bindings) -> Result<Self> {
        Ok(Self {
            parsed: bindings.parse()?,
            bindings,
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
        })
    }

    /// Went down since the last tick.
    pub fn pressed(&self, action: &str) -> bool {
        self.tapped.contains(action) || self.any(action, |source| self.pressed.contains(&source))
    }
    /// Is down. Also true for a tap that began and ended since the last tick.
    pub fn held(&self, action: &str) -> bool {
        self.held.contains_key(action)
            || self.tapped.contains(action)
            || self.any(action, |source| self.down.contains(&source) || self.pressed.contains(&source))
    }
    /// Went up since the last tick.
    pub fn released(&self, action: &str) -> bool {
        self.lifted.contains(action) || self.any(action, |source| self.released.contains(&source))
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
        let value = |range: &Range| match range {
            Range::Pair(minus, plus) => is_down(plus) - is_down(minus),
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
        self.pointer
    }
    /// The pointer in a flat world, seen as [`Frame::flat`](crate::Frame::flat) shows it.
    pub fn pointer_in(&self, center: Vec2, height: f64) -> Vec2 {
        crate::Flat::new(center, height, self.size).to_world(self.pointer)
    }
    /// The pointer in the flat world, as the [`Camera2`](crate::sprite::Camera2) or [`Frame::flat`](crate::Frame::flat)
    /// has shown it in the last picture.
    pub fn pointer2(&self) -> Vec2 {
        self.flat.map_or(Vec2::ZERO, |flat| flat.to_world(self.pointer))
    }
    /// From the camera through the pointer into the scene: a point and a direction of length 1. The camera is
    /// that of the last tick. `None` without one.
    pub fn ray(&self) -> Option<(Vec3, Vec3)> {
        self.eye.as_ref().map(|eye| eye.ray(self.pointer, self.size))
    }
    /// How far the pointer moved since the last tick, in units of the canvas. While the mouse is captured, see
    /// [`Game::mouse`](crate::Game::mouse), it is in points of the mouse, so the view turns as fast in every window.
    /// For a camera see [`View`](crate::View).
    pub fn motion(&self) -> Vec2 {
        self.motion
    }
    /// In lines, to the right and up, since the last tick.
    pub fn wheel(&self) -> Vec2 {
        self.wheel
    }
    /// What was typed since the last tick.
    pub fn text(&self) -> &str {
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
        self.bindings = bindings;
        Ok(())
    }

    /// Changed bindings, if all their names are right.
    pub(crate) fn rebound(&self, changes: Vec<(String, Vec<String>)>) -> Result<Bindings> {
        let mut next = self.bindings.clone();
        for (name, sources) in changes {
            match next.axes.get_mut(&name) {
                Some(axis) => *axis = sources,
                None => drop(next.actions.insert(name, sources)),
            }
        }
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
                self.set(*source, false);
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
    pub(crate) fn uses(&self, code: u32) -> bool {
        let is = |source: &Source| *source == Source::Key(code);
        let pairs = self.parsed.axes.values().flatten();
        self.parsed.actions.values().flatten().any(is)
            || pairs.into_iter().any(|range| matches!(range, Range::Pair(a, b) if is(a) || is(b)))
    }

    fn set(&mut self, source: Source, down: bool) {
        if down {
            if self.down.insert(source) {
                self.pressed.insert(source);
                self.last = Some(source);
            }
        } else if self.down.remove(&source) {
            self.released.insert(source);
        }
    }

    pub(crate) fn input(&mut self, event: &Input) {
        match event {
            Input::Key { code, down, repeat: false, .. } => {
                self.device = Device::Keyboard;
                self.set(Source::Key(*code), *down);
            }
            Input::Text(text) | Input::Commit(text) | Input::Paste { text, .. } => self.text.push_str(text),
            Input::Button { button, down, at, .. } => {
                self.device = Device::Keyboard;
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
            Input::PadButton { button, down } => {
                self.device = Device::Pad;
                self.set(Source::Pad(*button), *down);
            }
            Input::PadAxis { axis, value } if usize::from(*axis) < self.sticks.len() => {
                if f64::from(value.abs()) > self.bindings.dead {
                    self.device = Device::Pad;
                }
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

    /// Press an action or a key by its name. After `ticks` it is released, or with `None` when told.
    pub(crate) fn hold(&mut self, name: &str, ticks: Option<u32>) -> Result<()> {
        // One tick is a tap.
        let hold = Hold { ticks: ticks.map(|n| n.max(1)) };
        match self.known(name)? {
            Some(source) => {
                self.set(source, true);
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
                self.set(source, false);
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
    fn a_wrong_name_leads_to_the_action_or_the_key() {
        let mut c = controls();
        let mut fix = |name: &str| c.hold(name, None).unwrap_err().fix;
        assert_eq!((fix("jmp"), fix("pad-south")), ("did you mean `jump`?".into(), "did you mean `pad south`?".into()));
        assert_eq!(fix("something"), "use one of: jump, or a key such as `space`, `mouse left` or `pad south`");
    }

    #[test]
    fn a_file_changes_some_bindings_and_names_its_mistakes() {
        let mut b = controls().bindings;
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
