//! What the player holds and which keys they have, for a hint that shows the right picture.
use crate::controls::{Bindings, Device};
use crate::pages::shown;
use agentengine_reflect::Reflect;
use std::collections::BTreeMap;
use std::sync::Arc;

/// What is written on the four round buttons of a gamepad. A window asks the gamepad who has made it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Gamepad {
    /// A below, B on the right, X on the left and Y above, as almost all have it.
    #[default]
    Letters,
    /// A cross, a circle, a square and a triangle.
    Shapes,
    /// B below, A on the right, Y on the left and X above.
    Swapped,
}

impl Gamepad {
    /// By the number of its maker on the USB.
    pub(crate) fn of(maker: Option<u16>) -> Self {
        match maker {
            Some(0x054c) => Self::Shapes,
            Some(0x057e) => Self::Swapped,
            _ => Self::Letters,
        }
    }
}

/// What a hint such as `Space: jump` needs: [`ui.grip()`](crate::Pages::grip) and
/// [`frame.grip()`](crate::Frame::grip) give it. The piece `ui/prompts` of the kits draws the pictures for it.
///
/// ```
/// # use agentengine_game::prelude::*;
/// # fn hint(ui: &mut Ui) {
/// let grip = ui.grip();
/// if let Some(source) = grip.first("jump") {
///     ui.label(format!("{}: jump", grip.written(source)));
/// }
/// # }
/// ```
#[derive(Clone, Debug, Default)]
pub struct Grip {
    /// What the player used last.
    pub device: Device,
    /// Which gamepad it was, or [`Gamepad::Letters`] until there is one.
    pub gamepad: Gamepad,
    pub(crate) bindings: Arc<Bindings>,
    pub(crate) labels: Arc<BTreeMap<String, String>>,
}

impl Grip {
    /// All keys, buttons and sticks of an action or an axis as the player has them now: `["space", "pad south"]`, or
    /// `["a/d", "pad left x"]`. Nothing if there is no such action.
    pub fn bound(&self, name: &str) -> &[String] {
        let bindings = &*self.bindings;
        bindings.actions().get(name).or_else(|| bindings.axes().get(name)).map_or(&[], Vec::as_slice)
    }
    /// The first of [`bound`](Self::bound) for what the player holds, or else the first of all.
    pub fn first(&self, name: &str) -> Option<&str> {
        let bound = self.bound(name);
        let fits = |source: &&String| is_pad(source) == (self.device == Device::Pad);
        bound.iter().find(fits).or(bound.first()).map(String::as_str)
    }
    /// What is written on a key or a button for this player: `Space`, or `Z` on the place where an American keyboard has
    /// its `y`, if theirs is a German one.
    pub fn written(&self, source: &str) -> String {
        shown(source, &self.labels)
    }
}

/// Whether a source, a stick or a pair such as `pad left/pad right` belongs to a gamepad.
fn is_pad(source: &str) -> bool {
    source.trim_start_matches('-').split('/').any(|half| half.trim().starts_with("pad "))
}

#[test]
fn a_hint_follows_the_player() {
    let mut bindings = Bindings::default();
    bindings.action("jump", ["space", "pad south"]).axis("walk", ["a/d", "pad left x"]).action("map", ["m"]);
    let mut grip = Grip { bindings: Arc::new(bindings), ..Grip::default() };
    assert_eq!((grip.first("jump"), grip.first("walk")), (Some("space"), Some("a/d")));
    grip.device = Device::Pad;
    assert_eq!((grip.first("jump"), grip.first("walk")), (Some("pad south"), Some("pad left x")));
    assert_eq!((grip.first("map"), grip.first("fly")), (Some("m"), None), "better a key than nothing");
    assert_eq!((grip.written("space"), grip.written("y")), ("Space".into(), "Y".into()));
    grip.labels = Arc::new([("y".to_owned(), "z".to_owned())].into());
    assert_eq!(grip.written("y"), "Z");
    assert_eq!(
        [Some(0x054c), Some(0x057e), None].map(Gamepad::of),
        [Gamepad::Shapes, Gamepad::Swapped, Gamepad::Letters]
    );
}
