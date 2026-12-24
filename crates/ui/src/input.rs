//! What the player does, in a form of this crate, so that it needs no window.
use agentengine_core::Vec2;
use agentengine_reflect::Reflect;
use std::fmt;

/// One thing the player did. Give it to [`Ui::input`](crate::Ui::input). Positions are pixels of the window.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Event {
    /// The pointer is here now.
    Pointer(Vec2),
    /// The pointer left the window.
    PointerLeft,
    Button {
        button: Button,
        down: bool,
    },
    /// Lines of the wheel. Positive `y` shows what is above, positive `x` what is on the left.
    Wheel(Vec2),
    /// `repeat` when the system repeats a key that is held.
    Key {
        key: Key,
        down: bool,
        #[reflect(default)]
        repeat: bool,
        #[reflect(default)]
        mods: Mods,
    },
    /// Typed text, also the final text of an input method.
    Text(String),
    /// Text that an input method is still working on. Empty when it ends.
    Compose(String),
    /// The clipboard, after somebody asked for it.
    Paste(String),
    Pad {
        button: Pad,
        down: bool,
    },
    /// The left stick, each axis from -1 to 1. Positive `y` is down.
    Stick(Vec2),
    /// The right stick. It scrolls.
    RightStick(Vec2),
    /// The window lost the focus: nothing is held any more.
    Blur,
}

impl Event {
    /// A key goes down without modifiers.
    pub fn key(key: Key) -> Self {
        Self::Key { key, down: true, repeat: false, mods: Mods::default() }
    }
    /// A key comes up.
    pub fn key_up(key: Key) -> Self {
        Self::Key { key, down: false, repeat: false, mods: Mods::default() }
    }
    /// A key goes down while modifiers are held.
    pub fn chord(key: Key, mods: Mods) -> Self {
        Self::Key { key, down: true, repeat: false, mods }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Reflect)]
pub enum Button {
    Left,
    Right,
    Middle,
    /// The fourth and fifth button of a mouse, as 4 and 5.
    Extra(u8),
}

/// A key by what is written on it in the layout of the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Reflect)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Tab,
    Enter,
    Escape,
    Space,
    Backspace,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Shift,
    Control,
    Alt,
    Command,
    /// A letter, digit or sign. Letters are lower case.
    Char(char),
    /// `F1` is 1.
    F(u8),
    /// Any other key, by the code of the platform.
    Other(u32),
}

/// Keys that are held with another one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect)]
#[reflect(default)]
pub struct Mods {
    pub shift: bool,
    pub alt: bool,
    /// The key for shortcuts: Command on a Mac, Control elsewhere.
    pub command: bool,
}

/// The buttons of a gamepad, by their place on an Xbox controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Reflect)]
pub enum Pad {
    A,
    B,
    X,
    Y,
    Up,
    Down,
    Left,
    Right,
    LeftShoulder,
    RightShoulder,
    LeftTrigger,
    RightTrigger,
    LeftStick,
    RightStick,
    Start,
    Select,
    Other(u8),
}

/// What the player used last. Prompts and the focus ring follow it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Device {
    Mouse,
    #[default]
    Keyboard,
    Gamepad,
}

/// What a key binding field holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect)]
pub enum Binding {
    #[default]
    None,
    Key(Key),
    Mouse(Button),
    Pad(Pad),
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Char(c) => write!(f, "{}", c.to_uppercase()),
            Self::F(n) => write!(f, "F{n}"),
            Self::Other(code) => write!(f, "Key {code}"),
            Self::PageUp => f.write_str("Page Up"),
            Self::PageDown => f.write_str("Page Down"),
            Self::Escape => f.write_str("Esc"),
            other => write!(f, "{other:?}"),
        }
    }
}
impl fmt::Display for Pad {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::A => "A",
            Self::B => "B",
            Self::X => "X",
            Self::Y => "Y",
            Self::Up => "D-pad Up",
            Self::Down => "D-pad Down",
            Self::Left => "D-pad Left",
            Self::Right => "D-pad Right",
            Self::LeftShoulder => "LB",
            Self::RightShoulder => "RB",
            Self::LeftTrigger => "LT",
            Self::RightTrigger => "RT",
            Self::LeftStick => "LS",
            Self::RightStick => "RS",
            Self::Start => "Start",
            Self::Select => "Select",
            Self::Other(n) => return write!(f, "Pad {n}"),
        })
    }
}
impl fmt::Display for Binding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::None => f.write_str("Not set"),
            Self::Key(key) => key.fmt(f),
            Self::Mouse(Button::Left) => f.write_str("Mouse Left"),
            Self::Mouse(Button::Right) => f.write_str("Mouse Right"),
            Self::Mouse(Button::Middle) => f.write_str("Mouse Middle"),
            Self::Mouse(Button::Extra(n)) => write!(f, "Mouse {n}"),
            Self::Pad(pad) => pad.fmt(f),
        }
    }
}

/// A direction in which the focus moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dir {
    Up,
    Down,
    Left,
    Right,
}
impl Dir {
    pub const ALL: [Self; 4] = [Self::Up, Self::Down, Self::Left, Self::Right];
    /// 0 for left and right, 1 for up and down.
    pub fn axis(self) -> usize {
        usize::from(matches!(self, Self::Up | Self::Down))
    }
    pub fn forward(self) -> bool {
        matches!(self, Self::Down | Self::Right)
    }
    pub fn opposite(self) -> Self {
        match self {
            Self::Up => Self::Down,
            Self::Down => Self::Up,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
    pub fn of_key(key: Key) -> Option<Self> {
        Some(match key {
            Key::Up => Self::Up,
            Key::Down => Self::Down,
            Key::Left => Self::Left,
            Key::Right => Self::Right,
            _ => return None,
        })
    }
    pub fn of_pad(pad: Pad) -> Option<Self> {
        Some(match pad {
            Pad::Up => Self::Up,
            Pad::Down => Self::Down,
            Pad::Left => Self::Left,
            Pad::Right => Self::Right,
            _ => return None,
        })
    }
    /// Where a stick points, if it is far enough from the centre. `held` needs less.
    pub fn of_stick(stick: Vec2, held: bool) -> Option<Self> {
        let limit = if held { 0.35 } else { 0.55 };
        let (x, y) = (stick.x, stick.y);
        if x.abs().max(y.abs()) < limit {
            None
        } else if x.abs() > y.abs() {
            Some(if x > 0. { Self::Right } else { Self::Left })
        } else {
            Some(if y > 0. { Self::Down } else { Self::Up })
        }
    }
}
