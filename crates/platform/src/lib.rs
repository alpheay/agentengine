//! Window, keyboard, mouse, gamepad and user folders.
use agentengine_core::Vec2;

/// One input event in window units. Key names follow the physical key.
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    /// `code` is the key on the keyboard, `e.physical_keycode`. `label` is what the layout of
    /// the player has on it, `e.keycode`: the one for shortcuts such as undo.
    Key {
        code: u32,
        label: u32,
        down: bool,
        repeat: bool,
    },
    /// Typed text. That of a key comes right after its `Key`.
    Text(String),
    /// Input method events never belong to the preceding physical key.
    Preedit(String),
    Commit(String),
    /// The text of the clipboard, right after the V that asks for it. `repeat` when the key
    /// is held.
    Paste {
        text: String,
        repeat: bool,
    },
    /// Whether these keys are down, on every change. It also tells of one that went down or
    /// up while the window did not have the focus.
    Modifiers {
        shift: bool,
        ctrl: bool,
        alt: bool,
        meta: bool,
    },
    Button {
        button: u8,
        down: bool,
        at: Vec2,
        double: bool,
    },
    Move {
        at: Vec2,
        delta: Vec2,
    },
    Wheel {
        delta: Vec2,
        at: Vec2,
    },
    PadButton {
        button: u8,
        down: bool,
    },
    PadAxis {
        axis: u8,
        value: f32,
    },
    Focus(bool),
    Resize {
        width: u32,
        height: u32,
        scale: f32,
    },
    Magnify(f32),
    Pan(Vec2),
    Quit,
}

mod beat;
mod clock;
pub mod fonts;
pub mod keys;
pub mod profile;
pub use beat::Beat;
pub use clock::local_stamp;
pub use keys::*;
pub use profile::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(all(target_os = "macos", not(test)))]
pub use macos::{error_dialog, register_key_repeat};
mod window;
use agentengine_core::{Fault, Result};
use std::collections::{BTreeSet, VecDeque};
pub use window::*;
pub use winit::window::{CursorIcon, Window, WindowAttributes};

/// Maintains held physical keys and buttons for either event source.
#[derive(Default)]
pub struct Held {
    pub keys: BTreeSet<u32>,
    pub buttons: BTreeSet<u8>,
}
impl Held {
    pub fn input(&mut self, event: &Input) {
        match *event {
            Input::Key { code, down, .. } => {
                if down {
                    self.keys.insert(code);
                } else {
                    self.keys.remove(&code);
                }
            }
            Input::Button { button, down, .. } => {
                if down {
                    self.buttons.insert(button);
                } else {
                    self.buttons.remove(&button);
                }
            }
            Input::Modifiers { shift, ctrl, alt, meta } => {
                for (code, down) in [(KEY_SHIFT, shift), (KEY_CTRL, ctrl), (KEY_ALT, alt), (KEY_META, meta)] {
                    if down {
                        self.keys.insert(code);
                    } else {
                        self.keys.remove(&code);
                    }
                }
            }
            Input::Focus(false) => {
                self.keys.clear();
                self.buttons.clear();
            }
            _ => {}
        }
    }
}

pub struct Headless {
    script: VecDeque<(u64, Input)>,
    pub profile: Profile,
}
impl Headless {
    pub fn new(script: impl IntoIterator<Item = (u64, Input)>) -> Result<Self> {
        let mut script = script.into_iter().collect::<Vec<_>>();
        script.sort_by_key(|v| v.0);
        Ok(Self { script: script.into(), profile: Profile::disposable()? })
    }
    pub fn through(&mut self, tick: u64, mut emit: impl FnMut(Input)) {
        while self.script.front().is_some_and(|e| e.0 <= tick) {
            if let Some((_, event)) = self.script.pop_front() {
                emit(event)
            }
        }
    }
}

pub struct Clipboard(arboard::Clipboard);
impl Clipboard {
    pub fn new() -> Result<Self> {
        arboard::Clipboard::new().map(Self).map_err(fault)
    }
    pub fn text(&mut self) -> Result<String> {
        self.0.get_text().map_err(fault)
    }
    pub fn set(&mut self, text: &str) -> Result<()> {
        self.0.set_text(text).map_err(fault)
    }
}
fn fault(e: impl std::fmt::Display) -> Fault {
    Fault::new(e.to_string())
}

#[test]
fn script_preserves_same_tick_order() {
    let mut source = Headless::new([
        (5, Input::Focus(false)),
        (2, Input::Key { code: KEY_W, label: KEY_W, down: true, repeat: false }),
        (2, Input::Text("w".into())),
    ])
    .unwrap();
    let mut events = Vec::new();
    let mut held = Held::default();
    source.through(2, |event| {
        held.input(&event);
        events.push(event)
    });
    assert!(held.keys.contains(&KEY_W));
    assert_eq!(events[1], Input::Text("w".into()));
    source.through(5, |event| held.input(&event));
    assert!(held.keys.is_empty());
    held.input(&Input::Modifiers { shift: true, ctrl: false, alt: false, meta: false });
    assert_eq!(held.keys, BTreeSet::from([KEY_SHIFT]));
}

#[cfg(target_os = "macos")]
mod cpu;
#[cfg(target_os = "macos")]
pub use cpu::Cpu;
/// CPU time consumed by the calling thread, excluding time descheduled or waiting.
#[cfg(target_os = "macos")]
pub fn thread_cpu() -> std::io::Result<std::time::Duration> {
    use nix::libc::{CLOCK_THREAD_CPUTIME_ID, clock_gettime, timespec};
    let mut time = timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: clock_gettime writes a single timespec to this valid, exclusive pointer.
    if unsafe { clock_gettime(CLOCK_THREAD_CPUTIME_ID, &mut time) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(std::time::Duration::new(time.tv_sec as u64, time.tv_nsec as u32))
}
