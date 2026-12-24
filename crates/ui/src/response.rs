//! What came of a widget.
use crate::{
    node::is,
    ui::{Told, Ui},
};
use agentengine_core::Rect2;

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
}
impl Response {
    /// Clicked, tapped, or accepted with Enter, Space or A.
    pub fn clicked(&self) -> bool {
        self.clicks > 0
    }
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
    /// Where it was in the last frame, in logical pixels.
    pub fn rect(&self) -> Rect2 {
        self.rect
    }
    /// What every widget can be told.
    pub(crate) fn note(&mut self, told: &Told) {
        match told {
            Told::Click(count) => self.clicks = *count,
            Told::Menu => self.menu = true,
            Told::Long => self.long = true,
            Told::Submit => self.submitted = true,
            Told::Drop(number) => self.dropped = Some(*number),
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
