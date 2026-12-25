//! How an interface looks, as data. A file names only what differs from the default.
use agentengine_core::Color;
use agentengine_reflect::Reflect;

/// Colours, sizes and times of all widgets. Lengths are pixels of a window that is 720 high.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Theme {
    pub colors: Colors,
    pub text: Sizes,
    pub space: Space,
    pub radius: Radius,
    pub states: States,
    pub motion: Motion,
    #[reflect(added)]
    pub pictures: Pictures,
}

#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Colors {
    /// Behind everything, for a page without a game behind it.
    pub background: Color,
    /// Panels and dialogs.
    pub surface: Color,
    /// Buttons and other things that stand on a panel.
    pub raised: Color,
    /// Wells: the inside of text fields, slots and tracks.
    pub sunken: Color,
    /// Thin lines around panels and between parts.
    pub line: Color,
    pub text: Color,
    /// Text that matters less.
    pub muted: Color,
    /// What is chosen, filled or most important.
    pub accent: Color,
    /// Text on the accent colour.
    pub on_accent: Color,
    pub good: Color,
    pub warn: Color,
    pub bad: Color,
    /// The ring around the widget that has the focus.
    pub focus: Color,
    /// Over the game while a dialog is open.
    pub scrim: Color,
    pub shadow: Color,
}
impl Default for Colors {
    fn default() -> Self {
        Self {
            background: Color::hex(0x0b1014ff),
            surface: Color::hex(0x141b21f2),
            raised: Color::hex(0x243039ff),
            sunken: Color::hex(0x0a0f13d9),
            line: Color::hex(0xffffff1c),
            text: Color::hex(0xeef2f3ff),
            muted: Color::hex(0xa9b6bdff),
            accent: Color::hex(0xf2b04bff),
            on_accent: Color::hex(0x1b1206ff),
            good: Color::hex(0x63c987ff),
            warn: Color::hex(0xf0913eff),
            bad: Color::hex(0xf2776dff),
            focus: Color::hex(0xffd792ff),
            scrim: Color::hex(0x04070aa8),
            shadow: Color::hex(0x00000066),
        }
    }
}

/// Font sizes.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Sizes {
    #[reflect(min = 6, max = 200)]
    pub caption: f32,
    #[reflect(min = 6, max = 200)]
    pub body: f32,
    #[reflect(min = 6, max = 200)]
    pub large: f32,
    #[reflect(min = 6, max = 200)]
    pub heading: f32,
    #[reflect(min = 6, max = 400)]
    pub title: f32,
    /// From one line of a paragraph to the next, in heights of the font.
    #[reflect(min = 0.8, max = 3)]
    pub line_height: f32,
}
impl Default for Sizes {
    fn default() -> Self {
        Self { caption: 13., body: 16., large: 20., heading: 26., title: 54., line_height: 1.18 }
    }
}

#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Space {
    /// Between the parts of a container.
    #[reflect(min = 0)]
    pub gap: f32,
    /// Inside a panel.
    #[reflect(min = 0)]
    pub padding: f32,
    /// Between the interface and the edges of the window.
    #[reflect(min = 0)]
    pub margin: f32,
    /// Height of buttons, fields and rows.
    #[reflect(min = 8)]
    pub control: f32,
    /// Width of the control beside the label of a setting.
    #[reflect(min = 20)]
    pub field: f32,
}
impl Default for Space {
    fn default() -> Self {
        Self { gap: 10., padding: 22., margin: 24., control: 40., field: 240. }
    }
}

#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Radius {
    #[reflect(min = 0)]
    pub control: f32,
    #[reflect(min = 0)]
    pub panel: f32,
}
impl Default for Radius {
    fn default() -> Self {
        Self { control: 7., panel: 14. }
    }
}

#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct States {
    /// How much lighter a widget gets under the pointer.
    #[reflect(min = -1, max = 1)]
    pub hover: f32,
    /// How much darker while it is pressed.
    #[reflect(min = -1, max = 1)]
    pub press: f32,
    /// How much of a disabled widget can be seen.
    #[reflect(min = 0, max = 1)]
    pub disabled: f32,
    /// Width of the ring around the focus.
    #[reflect(min = 0)]
    pub ring: f32,
}
impl Default for States {
    fn default() -> Self {
        Self { hover: 0.07, press: 0.12, disabled: 0.42, ring: 2. }
    }
}

/// Seconds. All zero turns every animation off.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Motion {
    /// Hover, press, focus and values.
    #[reflect(min = 0)]
    pub change: f32,
    /// Dialogs, menus and messages come in.
    #[reflect(min = 0)]
    pub enter: f32,
    /// Until a tooltip appears.
    #[reflect(min = 0)]
    pub tooltip: f32,
    /// How long a message stays.
    #[reflect(min = 0)]
    pub toast: f32,
}
impl Default for Motion {
    fn default() -> Self {
        Self { change: 0.11, enter: 0.16, tooltip: 0.45, toast: 3.5 }
    }
}

/// Parts of one image in place of the surfaces that are drawn. What is not named here is drawn as before, in the
/// colours, which also say which text can be read: let them fit to the pictures.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Pictures {
    /// Below `assets`, such as `sprites/ui/wood.webp`. Without one all others count for nothing.
    pub image: String,
    /// Pixels of the image for one of a window that is 720 high. With 2 it is still sharp at 1440.
    #[reflect(min = 0.1, max = 16)]
    pub density: f32,
    /// Panels and dialogs.
    pub panel: Plate,
    /// Menus, explanations and messages.
    pub popup: Plate,
    /// A ribbon behind the title of a dialog, and behind every `banner`. It is as high as its picture.
    pub title: Plate,
    pub button: Plate,
    pub primary: Plate,
    pub danger: Plate,
    /// A white button, for one with a colour of its own.
    pub colored: Plate,
    pub field: Plate,
    pub slot: Plate,
    /// Over a slot that is chosen.
    pub chosen: Plate,
    pub tab: Plate,
    /// The tab whose page is open.
    pub tabbed: Plate,
    /// A box to tick, and over it the same with its tick. `dot` and `switch` are alike.
    pub tick: Plate,
    pub ticked: Plate,
    pub dot: Plate,
    pub dotted: Plate,
    pub switch: Plate,
    pub switched: Plate,
    /// What one moves in a slider and in a switch.
    pub knob: Plate,
    /// Behind the filled part of a bar and a slider.
    pub track: Plate,
    /// The filled part, in white: it takes the colour of the bar.
    pub fill: Plate,
}
impl Default for Pictures {
    fn default() -> Self {
        let none = Plate::default();
        Self {
            image: String::new(),
            density: 2.,
            panel: none,
            popup: none,
            title: none,
            button: none,
            primary: none,
            danger: none,
            colored: none,
            field: none,
            slot: none,
            chosen: none,
            tab: none,
            tabbed: none,
            tick: none,
            ticked: none,
            dot: none,
            dotted: none,
            switch: none,
            switched: none,
            knob: none,
            track: none,
            fill: none,
        }
    }
}

/// A part of the image that fits to every size: its corners stay as they are, and what is between them is stretched.
/// All in pixels of the image, in the order left, top, right, bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Plate {
    /// Its place: left, top, width, height.
    pub at: [f32; 4],
    /// How wide the edges are that are not stretched.
    pub edge: [f32; 4],
    /// How far it reaches over the widget, such as with an ornament. Less than 0 is inside of it.
    pub out: [f32; 4],
    /// The left upper corner of the same part as it looks under the pointer. It fades in. Without one it gets lighter.
    pub over: Option<[f32; 2]>,
    /// The same for while it is pressed. Without one it gets darker.
    pub down: Option<[f32; 2]>,
    /// What a text on it stands on, if that is not the colour that the theme has for it.
    pub color: Option<Color>,
}
impl Plate {
    pub(crate) fn is_there(&self) -> bool {
        self.at[2] > 0. && self.at[3] > 0.
    }
}

/// A colour by its meaning. It follows the theme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub enum Tone {
    /// What the widget has by itself.
    #[default]
    Plain,
    Text,
    Muted,
    Accent,
    Good,
    Warn,
    Bad,
    Color(Color),
}
impl From<Color> for Tone {
    fn from(color: Color) -> Self {
        Self::Color(color)
    }
}
impl Tone {
    /// `plain` is what the widget has by itself.
    pub(crate) fn of(self, theme: &Theme, plain: Color) -> Color {
        let c = &theme.colors;
        match self {
            Self::Plain => plain,
            Self::Text => c.text,
            Self::Muted => c.muted,
            Self::Accent => c.accent,
            Self::Good => c.good,
            Self::Warn => c.warn,
            Self::Bad => c.bad,
            Self::Color(color) => color,
        }
    }
}
