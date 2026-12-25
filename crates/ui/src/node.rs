//! What a description leaves behind: a list of nodes in the order in which they were described. The
//! children of a node follow it at once and end at `end`, so every pass is one walk over the list.
use crate::{icon::Icon, theme::Tone};
use agentengine_canvas::Font;
use agentengine_core::{Color, Rect2, Vec2};
use agentengine_reflect::Reflect;
use std::ops::Range;

/// The width or height of a widget. Numbers are pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub enum Length {
    /// As its content.
    #[default]
    Auto,
    Px(f32),
    /// Of the room that the parent has, from 0 to 1.
    Part(f32),
    /// A share of the room that is left, by weight.
    Grow(f32),
}
macro_rules! pixels {
    ($($kind:ty)+) => {$(
        impl From<$kind> for Length {
            /// What is no number is `Auto`.
            fn from(pixels: $kind) -> Self {
                let pixels = pixels as f32;
                if pixels.is_finite() { Self::Px(pixels.max(0.)) } else { Self::Auto }
            }
        }
    )+};
}
pixels!(i32 u32 usize f32 f64);

/// Where the children are across the direction of their container, or text in its width.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
    /// As wide or high as there is room.
    Stretch,
}

/// Where the children are along the direction of their container.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
    /// The first at the start, the last at the end.
    Between,
    /// Equal room beside each.
    Around,
}

/// A place in the window or in the parent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Anchor {
    #[default]
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}
impl Anchor {
    /// 0, 0.5 or 1 on both axes.
    pub(crate) fn part(self) -> [f32; 2] {
        let i = self as u8;
        [(i % 3) as f32 * 0.5, (i / 3) as f32 * 0.5]
    }
}

/// What a widget is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Role {
    /// Only there for the layout. It is not in the tree unless it has a name.
    #[default]
    Group,
    Panel,
    Label,
    Image,
    Canvas,
    /// A field that opens the choice of a colour.
    Color,
    Button,
    Toggle,
    Check,
    Radio,
    Slider,
    Stepper,
    Number,
    Progress,
    TextField,
    TextArea,
    Dropdown,
    Tabs,
    Tab,
    /// Something in a list that can be chosen.
    Option,
    List,
    Table,
    Header,
    Row,
    /// A part of a tree that opens and closes.
    Branch,
    Scroll,
    Dialog,
    Menu,
    MenuItem,
    Slot,
    Binding,
    Radial,
    Toast,
    Tooltip,
}
impl Role {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Group => "group",
            Self::Panel => "panel",
            Self::Label => "label",
            Self::Image => "image",
            Self::Canvas => "canvas",
            Self::Color => "color",
            Self::Button => "button",
            Self::Toggle => "toggle",
            Self::Check => "check",
            Self::Radio => "radio",
            Self::Slider => "slider",
            Self::Stepper => "stepper",
            Self::Number => "number",
            Self::Progress => "progress",
            Self::TextField => "text-field",
            Self::TextArea => "text-area",
            Self::Dropdown => "dropdown",
            Self::Tabs => "tabs",
            Self::Tab => "tab",
            Self::Option => "option",
            Self::List => "list",
            Self::Table => "table",
            Self::Header => "header",
            Self::Row => "row",
            Self::Branch => "branch",
            Self::Scroll => "scroll",
            Self::Dialog => "dialog",
            Self::Menu => "menu",
            Self::MenuItem => "menu-item",
            Self::Slot => "slot",
            Self::Binding => "binding",
            Self::Radial => "radial",
            Self::Toast => "toast",
            Self::Tooltip => "tooltip",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Flow {
    #[default]
    Column,
    Row,
    /// On top of each other.
    Stack,
    /// With this many columns.
    Grid(u16),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Place {
    /// After the child before it.
    #[default]
    Flow,
    /// Outside of the flow, in the parent.
    Parent(Anchor),
    /// In the window, inside of the safe area.
    Screen(Anchor),
    /// The whole window.
    Cover,
    /// Under this node or, without room there, above it.
    Beside(u32),
    /// With the corner here.
    Point(Vec2),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Layout {
    pub flow: Flow,
    pub wrap: bool,
    pub place: Place,
    pub offset: Vec2,
    pub size: [Length; 2],
    pub min: [f32; 2],
    pub max: [f32; 2],
    /// Left, top, right, bottom.
    pub pad: [f32; 4],
    pub gap: [f32; 2],
    pub align: Option<Align>,
    pub align_self: Option<Align>,
    pub justify: Justify,
    pub scroll: [bool; 2],
    /// Height of all rows of a list, of which only some are there.
    pub extent: f32,
}
impl Default for Layout {
    fn default() -> Self {
        Self {
            flow: Flow::Column,
            wrap: false,
            place: Place::Flow,
            offset: Vec2::ZERO,
            size: [Length::Auto; 2],
            min: [0.; 2],
            max: [f32::INFINITY; 2],
            pad: [0.; 4],
            gap: [0.; 2],
            align: None,
            align_self: None,
            justify: Justify::Start,
            scroll: [false; 2],
            extent: 0.,
        }
    }
}

/// How text looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Ink {
    pub font: Font,
    pub size: u16,
    pub tone: Tone,
    /// Drawn a little wider, because the fonts have one weight.
    pub strong: bool,
    pub align: Align,
    /// A dark edge, for text on a picture.
    pub edge: bool,
}

/// A surface that changes with hover, press and focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Skin {
    Button,
    Primary,
    Danger,
    /// Only a surface under the pointer.
    Quiet,
    /// Nothing but the ring of the focus.
    Bare,
    /// An entry of a large menu.
    Entry,
    /// An entry of a small menu or list.
    Item,
    /// A line of a page with settings.
    Setting,
    Field,
    Slot,
    Tab,
    Header,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Surface {
    pub fill: Color,
    pub border: Color,
    pub width: f32,
    pub radius: f32,
    pub shadow: f32,
    /// A little light from above.
    pub sheen: bool,
    /// Which picture of the theme takes its place, if there is one.
    pub kind: Kind,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Always drawn.
    #[default]
    Plain,
    Panel,
    Popup,
    Title,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Look {
    #[default]
    None,
    Surface(Surface),
    Skin(Skin),
    /// One line. It is cut with an ellipsis when there is no room.
    Line(Range<u32>, Ink),
    /// Lines that break at words.
    Paragraph(Range<u32>, Ink),
    /// Parts of `Scene::runs`.
    /// Its runs, and how many letters can be seen. The last one is on its way.
    Rich(Range<u32>, Align, f32),
    /// The text of a field, with cursor and selection. The last is the text shown when it is empty.
    Edit {
        text: Range<u32>,
        hint: Range<u32>,
        ink: Ink,
        multiline: bool,
    },
    Icon(Icon, f32, Tone),
    /// Which of `Scene::images`.
    Image(u32, Color),
    /// Which of `Scene::pictures`.
    Canvas(u32),
    /// The line of a slider.
    Track {
        /// Where it was before, or another place worth a mark.
        mark: Option<f32>,
        part: f32,
        tone: Tone,
    },
    Bar {
        part: f32,
        tone: Tone,
    },
    Switch(bool),
    Tick(bool),
    Dot(bool),
    Divider,
    /// Which of `count` sectors is chosen.
    Radial {
        count: u32,
        chosen: Option<u32>,
    },
}

/// Flags of a node.
pub(crate) mod is {
    /// Has a name of its own in the path.
    pub const NAMED: u32 = 1;
    /// The pointer does not reach what is behind.
    pub const SOLID: u32 = 1 << 1;
    /// Can be clicked.
    pub const ACTIVE: u32 = 1 << 2;
    pub const DISABLED: u32 = 1 << 3;
    /// Never takes keys or a gamepad: part of a HUD, or only for the pointer.
    pub const PASSIVE: u32 = 1 << 4;
    /// Left and right change the value.
    pub const ADJUST: u32 = 1 << 5;
    /// The pointer moves the value while it is held.
    pub const SLIDE: u32 = 1 << 6;
    pub const EDIT: u32 = 1 << 7;
    pub const MULTILINE: u32 = 1 << 8;
    pub const DRAG: u32 = 1 << 9;
    pub const DROP: u32 = 1 << 10;
    /// Gets the focus when its page or dialog appears.
    pub const FIRST: u32 = 1 << 11;
    pub const SELECTED: u32 = 1 << 12;
    /// Starts a layer above the rest.
    pub const LAYER: u32 = 1 << 13;
    /// A layer that holds the focus.
    pub const MODAL: u32 = 1 << 14;
    /// A row of a list, `number` is which.
    pub const ROW: u32 = 1 << 15;
    /// Belongs to the widget around it.
    pub const PART: u32 = 1 << 16;
    /// Keeps its own width in a column.
    pub const COMPACT: u32 = 1 << 17;
    /// Holds others.
    pub const CONTAINER: u32 = 1 << 18;
    /// The name was already taken.
    pub const DOUBLE: u32 = 1 << 19;
    /// Shoulder buttons switch it.
    pub const TABS: u32 = 1 << 20;
    /// Waits for a key to bind.
    pub const LISTENS: u32 = 1 << 21;
    /// Has a menu for the right button.
    pub const MENU: u32 = 1 << 22;
    /// Comes in softly.
    pub const ENTERS: u32 = 1 << 23;
    /// Has a dark ground of its own for text on a picture.
    pub const HUD: u32 = 1 << 24;
    /// Left and right open and close it.
    pub const OPEN: u32 = 1 << 25;
    /// What belongs to it is open.
    pub const UNFOLDED: u32 = 1 << 26;
    /// What is in it belongs to what is around it, for a scroll area that nobody has named.
    pub const UNSCOPED: u32 = 1 << 27;
}

/// What a widget holds, for the tree and for `Act::Set`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Holds {
    #[default]
    Nothing,
    Bool(bool),
    Number {
        value: f64,
        min: f64,
        max: f64,
        step: f64,
        whole: bool,
    },
    /// The chosen one of `Scene::options`, which starts at `from` and has `count`.
    Choice {
        value: u32,
        from: u32,
        count: u32,
    },
    /// Its own text.
    Text,
    Color(Color),
    /// How many rows.
    Count(u32),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Node {
    pub id: u64,
    pub end: u32,
    pub parent: u32,
    /// The node whose path is before the own name.
    pub scope: u32,
    pub flags: u32,
    pub role: Role,
    pub layout: Layout,
    pub look: Look,
    /// The colour of the surface, if somebody has asked for one.
    pub tint: Tone,
    pub holds: Holds,
    /// Ranges in `Scene::text`.
    pub name: Range<u32>,
    pub label: Range<u32>,
    pub tip: Range<u32>,
    /// Which row, or the number that a drag carries.
    pub number: u64,
    /// Seconds for which it has to be held.
    pub hold: f32,

    /// The content of this node itself, without padding.
    pub own: [f32; 2],
    pub own_least: f32,
    pub natural: [f32; 2],
    pub least: [f32; 2],
    /// All children and the padding.
    pub content: [f32; 2],
    pub size: [f32; 2],
    pub position: [f32; 2],
    pub offset: [f32; 2],
    pub clip: Rect2,
    /// Starts a new line in a row that wraps.
    pub breaks: bool,
    /// Where the columns or rows of a grid start in `Scene::tracks`.
    pub tracks: [u32; 2],
}
impl Node {
    pub fn is(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }
    pub fn rect(&self) -> Rect2 {
        Rect2 { position: self.position.into(), size: self.size.into() }
    }
    /// What can be seen of it.
    pub fn visible(&self) -> Rect2 {
        self.rect().intersection(self.clip)
    }
    /// Whether there is more in it than fits.
    pub fn scrolls(&self, axis: usize) -> bool {
        self.layout.scroll[axis] && self.content[axis] > self.size[axis] + 0.5
    }
    /// Can have the focus.
    pub fn takes_focus(&self) -> bool {
        self.flags & (is::ACTIVE | is::DISABLED | is::PASSIVE) == is::ACTIVE
    }
}

/// A part of rich text.
#[derive(Clone, Debug)]
pub(crate) struct Piece {
    pub text: Range<u32>,
    pub ink: Ink,
    /// Drawn as a key.
    pub key: bool,
    pub sway: Sway,
}
/// How the letters of a run move.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Sway {
    #[default]
    Still,
    Waves,
    Shakes,
}
