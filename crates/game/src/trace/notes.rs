//! What is written down for a trace: by the interface when it uses something, and by a tick that is computed again.
use crate::controls::{Asks, Heard, sources};
use crate::game::{Ask, Told};
use crate::menu::Menu;
use agentengine_reflect::Value;
use agentengine_ui::{Event, Key, Mods, Taker, Ui, Why};
use std::collections::BTreeSet;
use std::ops::Range;

/// Nobody steps for hours, and somebody clicks all the time.
const MOST: usize = 64;

/// Input that the interface has used.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Taken {
    /// `space` or `click menu/play`.
    pub input: String,
    /// `false` for a key that comes up again, or for what the interface does later.
    pub down: bool,
    pub by: String,
    pub why: &'static str,
    pub disabled: bool,
    /// Those of the waiting commands that came of it.
    pub sent: Range<usize>,
}

/// What the interface has done with the input since the last tick.
#[derive(Clone, Debug, Default)]
pub(crate) struct Notes {
    pub taken: Vec<Taken>,
    /// A click that has hit nothing: the closest widget, and how many pixels it is away.
    pub beside: Option<(String, f32)>,
    /// A key went past a page that is open: the widget there with the focus.
    pub page: Option<String>,
    /// An action that somebody has pressed by its name, and what the interface does with a key of it.
    pub keys: Vec<(String, Taken)>,
    /// The last of `taken`, also after a tick: its commands can come with the next picture.
    last: Option<Taken>,
}

/// Why a widget has got something that it can send a command for.
pub(super) const BY_PATH: &str = "somebody has used it by its path";
pub(super) const POINTER: &str = "it is under the pointer";

fn reason(why: Why) -> &'static str {
    match why {
        Why::Pointer => POINTER,
        Why::Disabled => "it is disabled",
        Why::Covers => "a panel under the pointer, which lets no click through",
        Why::Page => "an open page takes every key",
        Why::Focus => "something on the page can have the focus, and this key moves or uses it",
        Why::Writes => "a text field with the focus takes what is typed",
        Why::Listens => "it waits for a key to bind",
        Why::Asks => "`ui` asks for this key itself",
        Why::Popup => "its list is open, and this only closes it",
        Why::Carried => "it is being dragged",
    }
}

/// How a script calls it, and whether something goes down. `None` for what nobody asks about.
fn name_of(event: &Event) -> Option<(String, bool)> {
    let named = |event: &Event, down: bool| {
        let mut all = sources().keys().filter(|name| Menu::named(name, down).as_ref() == Some(event));
        all.next().cloned().unwrap_or_else(|| "a key".into())
    };
    Some(match event {
        Event::Key { repeat: true, .. } => return None,
        Event::Key { key, down, .. } => {
            let plain = Event::Key { key: *key, down: *down, repeat: false, mods: Mods::default() };
            (named(&plain, *down), *down)
        }
        Event::Button { down, .. } | Event::Pad { down, .. } => (named(event, *down), *down),
        Event::Wheel(_) => ("the wheel".into(), true),
        Event::Text(text) | Event::Paste(text) => (format!("text {text:?}"), true),
        Event::Stick(_) => ("the left stick".into(), true),
        Event::RightStick(_) => ("the right stick".into(), true),
        _ => return None,
    })
}

fn is_text(name: &str) -> bool {
    name.starts_with("text ")
}

impl Taken {
    /// Who would use this event now.
    pub fn of(ui: &Ui, event: &Event, input: String) -> Option<Self> {
        let Taker { path, why } = ui.taker(event)?;
        Some(Self { input, down: true, by: path, why: reason(why), disabled: why == Why::Disabled, sent: 0..0 })
    }
}

impl Notes {
    /// Before the interface gets an event. The answer is for [`used`](Self::used).
    pub fn look(&mut self, ui: &Ui, event: &Event) -> Option<Taken> {
        if matches!(event, Event::Pointer(_) | Event::Compose(_) | Event::Blur | Event::PointerLeft) {
            return None;
        }
        let is_click = matches!(event, Event::Button { down: true, .. });
        let taken = ui.taker(event).is_some();
        if !taken && is_click {
            self.beside = ui.nearest();
            return None;
        }
        let (input, down) = name_of(event)?;
        if !taken && down {
            // The game gets it, although a page is open.
            self.page = ui.taker(&Event::key(Key::Enter)).map(|page| page.path).or(self.page.take());
            return None;
        }
        // Something that comes up belongs to whoever had it when it went down.
        if down {
            return Taken::of(ui, event, input);
        }
        let old = self.taken.iter().rev().chain(&self.last).find(|one| one.input == input)?;
        Some(Taken { input, down: false, sent: 0..0, ..old.clone() })
    }
    /// The interface has used it.
    pub fn used(&mut self, taken: Taken) {
        // A window tells also what a key types, again and again while it is down. That belongs to the key.
        let types = |key: &Taken| key.by == taken.by && key.down && ![BY_PATH, POINTER].contains(&key.why);
        if is_text(&taken.input) && self.last.as_ref().is_some_and(|last| types(last) && !is_text(&last.input)) {
            return;
        }
        self.last = Some(taken.clone());
        // A stick is told again and again.
        let same = self.taken.last().is_some_and(|last| *last == taken);
        if !same && self.taken.len() < MOST {
            self.taken.push(taken);
        }
    }
    /// Somebody does something to a widget by its path.
    pub fn act(&mut self, name: String, path: &str) {
        self.used(Taken { input: name, down: true, by: path.to_owned(), why: BY_PATH, disabled: false, sent: 0..0 });
    }
    /// The interface was described, and these of the waiting commands came of that.
    pub fn sent(&mut self, commands: Range<usize>) {
        if commands.is_empty() {
            return;
        }
        match self.taken.last_mut() {
            Some(last) if last.sent.is_empty() => last.sent = commands,
            Some(last) if last.sent.end == commands.start => last.sent.end = commands.end,
            _ => {
                let own = || Taken {
                    input: "the interface".into(),
                    down: true,
                    by: "ui".into(),
                    why: "it sends this by itself",
                    disabled: false,
                    sent: 0..0,
                };
                // It came with an earlier tick.
                let late = self.last.clone().map(|last| Taken { down: false, ..last });
                self.taken.push(Taken { sent: commands, ..late.unwrap_or_else(own) });
            }
        }
    }
    pub fn is_empty(&self) -> bool {
        self.taken.is_empty() && self.beside.is_none() && self.page.is_none() && self.keys.is_empty()
    }
    /// All of it for the next tick.
    pub fn take(&mut self) -> Self {
        let last = self.last.clone();
        std::mem::replace(self, Self { last, ..Self::default() })
    }
    pub fn add(&mut self, other: Self) {
        self.taken.extend(other.taken);
        self.beside = other.beside.or(self.beside.take());
        self.page = other.page.or(self.page.take());
    }
}

/// What a tick has asked for, got and told.
#[derive(Clone, Debug, Default)]
pub(crate) struct Heeded {
    pub heard: Heard,
    /// Names that the game has asked for and nobody has.
    pub unknown: BTreeSet<String>,
    pub commands: Vec<Value>,
    pub refused: Vec<(String, String)>,
    /// What the step has asked for that is in no state: to save, to load, to end.
    pub asks: Vec<String>,
    /// One of these loads a state.
    pub loads: bool,
    /// Lines of the log and sounds.
    pub events: Vec<String>,
    /// Which music it has asked for. Many games do that in every tick.
    pub music: Option<String>,
    /// The game has said that it waits.
    pub waits: bool,
}

impl Heeded {
    pub fn listen(&mut self, told: &Told, asks: &Asks) {
        self.heard = asks.heard.clone().unwrap_or_default();
        self.unknown.clone_from(&asks.unknown);
        self.refused = told.refused.clone().unwrap_or_default();
        self.waits = told.ran.waits;
        let ask = |ask: &Ask| match ask {
            Ask::Save { name, .. } => format!("saves `{name}`"),
            Ask::Delete(name) => format!("deletes the saved game `{name}`"),
            Ask::Load(name) => format!("loads the saved game `{name}`"),
            Ask::Quit => "ends the program".into(),
        };
        self.asks = told.asks.iter().map(ask).collect();
        self.music =
            told.music.as_ref().map(|name| name.as_ref().map_or("silence".into(), |name| format!("music {name}")));
        self.loads = told.asks.iter().any(|ask| matches!(ask, Ask::Load(_)));
        let text = |event: &Value| match (event["text"].as_str(), event.as_str()) {
            (Some(text), _) | (_, Some(text)) => format!("log {text:?}"),
            _ => format!("log {event}"),
        };
        self.events = told.log.iter().map(text).collect();
        self.events.extend(told.faults.iter().map(|fault| format!("fault: {}", fault.cause)));
        self.events.extend(told.sounds.iter().map(|sound| format!("sound {}", sound.name)));
    }
}
