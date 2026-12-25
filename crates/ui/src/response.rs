//! What came of a widget.
use crate::{
    node::is,
    ui::{Told, Ui},
};
use agentengine_core::{Rect2, Vec2};

/// What the player did with a widget since the last frame, and how it is now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Response {
    pub(crate) id: u64,
    pub(crate) clicks: u8,
    pub(crate) menu: bool,
    pub(crate) long: bool,
    pub(crate) changed: bool,
    pub(crate) submitted: bool,
    pub(crate) hovered: bool,
    pub(crate) focused: bool,
    pub(crate) held: Option<f32>,
    pub(crate) dropped: Option<u64>,
    pub(crate) rect: Rect2,
    pub(crate) place: Option<Vec2>,
    pub(crate) steps: i32,
}
impl Response {
    /// Clicked, tapped, or accepted with Enter, Space or A.
    pub fn clicked(&self) -> bool {
        self.clicks > 0
    }
    /// Clicked twice in a short time. Enter or A takes up what can be dragged, so there it is the second one on the
    /// same thing, at any time.
    pub fn double_clicked(&self) -> bool {
        self.clicks == 2
    }
    /// The right button, X on a gamepad, or a long press.
    pub fn right_clicked(&self) -> bool {
        self.menu
    }
    /// Held for half a second. Told once.
    pub fn long_pressed(&self) -> bool {
        self.long
    }
    /// The player changed the value.
    pub fn changed(&self) -> bool {
        self.changed
    }
    /// Enter in a text field.
    pub fn submitted(&self) -> bool {
        self.submitted
    }
    /// The pointer is over it.
    pub fn hovered(&self) -> bool {
        self.hovered
    }
    pub fn focused(&self) -> bool {
        self.focused
    }
    /// How many seconds it has been held down, if it is.
    pub fn held(&self) -> Option<f32> {
        self.held
    }
    /// The number of what was dropped here, see [`Ui::drag`].
    pub fn dropped(&self) -> Option<u64> {
        self.dropped
    }
    /// Where the pointer is on a [`surface`](Ui::surface) while it is pressed, in parts of its size: `(0.5, 0.5)` is the
    /// middle. It is less than 0 or more than 1 when the pointer has left it.
    pub fn place(&self) -> Option<Vec2> {
        self.place
    }
    /// How far a key or gamepad has moved to the right on a [`surface`](Ui::surface).
    pub fn steps(&self) -> i32 {
        self.steps
    }
    /// Where it was in the last frame, in logical pixels.
    pub fn rect(&self) -> Rect2 {
        self.rect
    }
    /// Hovered, focused or held if one of two is: for a row that is made of several widgets.
    pub fn or(self, other: &Self) -> Self {
        Self {
            hovered: self.hovered || other.hovered,
            focused: self.focused || other.focused,
            held: self.held.or(other.held),
            changed: self.changed || other.changed,
            ..self
        }
    }
    /// What every widget can be told.
    pub(crate) fn note(&mut self, told: &Told) {
        match told {
            Told::Click(count) => self.clicks = *count,
            Told::Menu => self.menu = true,
            Told::Long => self.long = true,
            Told::Submit => self.submitted = true,
            Told::Drop(number) => self.dropped = Some(*number),
            Told::Place([x, y]) => self.place = Some(Vec2::new(*x, *y)),
            Told::Adjust(by) => self.steps += by,
            _ => {}
        }
    }
}

impl Ui {
    /// The state of a widget that has just begun, without what it was told.
    pub(crate) fn state_of(&self, node: usize) -> Response {
        let id = self.own_id(node);
        let press = self.press.filter(|press| press.id == id && !press.spent);
        Response {
            id,
            hovered: self.hovered == Some(id),
            focused: self.focus == Some(id),
            held: press.map(|press| (self.now - press.since) as f32),
            rect: self.old.find(id).map(|i| self.old.nodes[i].rect()).unwrap_or_default(),
            ..Response::default()
        }
    }
    /// Whether the pointer is over the row, column or panel that is being described, also between its widgets: for a line
    /// that explains itself, or a surface that lights up.
    pub fn pointed(&self) -> bool {
        let at = self.pointer.filter(|_| self.device == crate::Device::Mouse);
        let Some((at, i)) = at.zip(self.old.find(self.own_id(self.parent()))) else { return false };
        let nodes = &self.old.nodes;
        let under = |i: usize| nodes[i].rect().has_point(at) && nodes[i].clip.has_point(at);
        let solid = |i: &usize| nodes[*i].is(is::SOLID | is::ACTIVE) && under(*i);
        // Nothing else may lie over it.
        let top = self.old.order.iter().rev().map(|i| *i as usize).find(solid);
        under(i) && top.is_none_or(|top| self.old.below(i).contains(&top) || self.old.below(top).contains(&i))
    }
    /// Scroll so that the row, column or panel that is being described can be seen, with `room` pixels from its top on.
    /// The focus stays where it is.
    pub fn reveal(&mut self, room: impl Into<f64>) {
        self.shown = Some((self.own_id(self.parent()), room.into() as f32));
    }
    /// For a widget without a value.
    pub(crate) fn respond(&mut self, node: usize) -> Response {
        let mut response = self.state_of(node);
        while let Some(told) = self.next_told(response.id) {
            response.note(&told);
        }
        response
    }
    /// The widget is disabled, by itself or by what is around it.
    pub(crate) fn is_disabled(&self, node: usize) -> bool {
        self.scene.nodes[node].is(is::DISABLED)
    }
}
