//! Pictures in place of the pointer of the system.
use crate::menu::Menu;
use agentengine_canvas::{Canvas, Image};
use agentengine_core::{Color, Fault, Rect2, Transform2D, Vec2};
use agentengine_reflect::{Reflect, closest};
use agentengine_ui::Device;
use std::collections::BTreeMap;

/// Pictures in place of the pointer of the system, for [`Settings::cursors`](crate::Settings::cursors). The engine draws
/// them over everything, as large as the interface, so they are in a picture too: `input pointer 640 360`, then `shot`.
///
/// `arrow`, `hand`, `text` and `grab` are what the interface asks for. The others have names of the game, which shows
/// them with [`frame.cursor`](crate::Frame::cursor).
///
/// ```
/// # use agentengine_game::{Cursors, Settings, Tuning};
/// static CURSORS: Tuning<Cursors> = Tuning::new(
///     "assets/ui/cursors.toml",
///     r#" # include_str!("../assets/ui/cursors.toml")
///     image = "sprites/cursors.webp"
///     density = 2                                       # So many pixels of the picture for one of the interface.
///     shapes.arrow = { at = [0, 0, 64, 64], tip = [10, 6] }
///     shapes.sword = { at = [64, 0, 64, 64], tip = [8, 8] }
///     "#,
/// );
/// fn settings(settings: &mut Settings) {
///     settings.cursors = Some(&CURSORS);
/// }
/// assert_eq!(CURSORS.shapes["sword"].tip, [8., 8.]);
/// ```
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Cursors {
    /// Below `assets`.
    pub image: String,
    /// How many pixels of the picture are one of the interface. With 2 it is sharp on every screen.
    #[reflect(min = 0.1)]
    pub density: f32,
    pub shapes: BTreeMap<String, CursorShape>,
}

/// One of the [`Cursors`].
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct CursorShape {
    /// Left, top, width and height in the picture, in pixels.
    pub at: [f32; 4],
    /// The pixel of it that points, counted from its own upper left corner.
    pub tip: [f32; 2],
    /// Turns in a second around the tip, for one that waits.
    pub turns: f32,
    /// White leaves the picture as it is.
    pub tint: Color,
}

impl Default for CursorShape {
    fn default() -> Self {
        Self { at: [0.; 4], tip: [0.; 2], turns: 0., tint: Color::WHITE }
    }
}

/// Smaller while the button is down.
const PRESSED: f64 = 0.88;

impl Cursors {
    /// The cursor as a drawing in the units of the interface, if the player uses the mouse. `wanted` is what the game
    /// has asked for.
    pub(crate) fn draw(&self, menu: &Menu, wanted: Option<&str>) -> Result<Option<Canvas>, Fault> {
        let known = |name: &str| self.shapes.get(name);
        if let Some(name) = wanted.filter(|name| known(name).is_none()) {
            let names = self.shapes.keys().map(String::as_str);
            return Err(Fault::new(format!("there is no cursor `{name}`")).fix(closest(name, names)));
        }
        let Some((at, name)) = menu.pointed(wanted) else { return Ok(None) };
        let Some(shape) = known(name).or_else(|| known("arrow")) else { return Ok(None) };
        let [x, y, width, height] = shape.at;
        let source = Rect2::new(Vec2::new(x, y), Vec2::new(width, height));
        let size = if menu.pressed { PRESSED } else { 1. } / f64::from(self.density.max(0.1));
        let turn = (menu.clock * f64::from(shape.turns)).fract() * std::f64::consts::TAU;
        let mut canvas = Canvas::default();
        canvas.draw_set_transform_matrix(Transform2D::from_rotation(turn, at));
        let tip = Vec2::new(shape.tip[0], shape.tip[1]);
        let rect = Rect2::new(-tip * size, source.size * size);
        canvas.draw_texture_rect_region(&Image::new(self.image.as_str(), 1, 1), rect, source, shape.tint, false, true);
        Ok(Some(canvas))
    }
}

impl Menu {
    /// Where the mouse points in the units of the interface, and at what: at a widget, or at the game behind it.
    fn pointed<'a>(&self, wanted: Option<&'a str>) -> Option<(Vec2, &'a str)> {
        let ui = self.shown()?;
        let at = ui.pointer().filter(|_| ui.device() == Device::Mouse)?;
        let shape = match ui.cursor() {
            agentengine_ui::Cursor::Hand => "hand",
            agentengine_ui::Cursor::Text => "text",
            agentengine_ui::Cursor::Grab => "grab",
            agentengine_ui::Cursor::Arrow if ui.is_under_pointer() => "arrow",
            agentengine_ui::Cursor::Arrow => wanted.unwrap_or("arrow"),
        };
        Some((at, shape))
    }
}
