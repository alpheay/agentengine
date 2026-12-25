//! What the tests share: the pages of the example, and a player.
#![allow(dead_code, unused_imports)]
#[path = "../../examples/gallery/scenes.rs"]
pub mod scenes;

use agentengine_core::Vec2;
use agentengine_ui::*;
pub use scenes::{Game, Page, Stage};

pub fn stage() -> Stage {
    Stage::new(1280, 720)
}
impl Stage {
    pub fn key(&mut self, key: Key) -> bool {
        let used = self.ui.input(Event::key(key));
        self.ui.input(Event::key_up(key));
        used
    }
    pub fn command(&mut self, key: char) {
        self.ui.input(Event::chord(Key::Char(key), Mods { command: true, ..Mods::default() }));
        self.ui.input(Event::key_up(Key::Char(key)));
    }
    pub fn pad(&mut self, button: Pad) -> bool {
        let used = self.ui.input(Event::Pad { button, down: true });
        self.ui.input(Event::Pad { button, down: false });
        used
    }
    pub fn left(&mut self, down: bool) -> bool {
        self.ui.input(Event::Button { button: Button::Left, down })
    }
    pub fn point(&mut self, path: &str) {
        let at = self.center(path);
        self.ui.input(Event::Pointer(at));
    }
    pub fn click(&mut self, path: &str) {
        self.point(path);
        self.left(true);
        self.left(false);
    }
    pub fn wait(&mut self, seconds: f64, mut describe: impl FnMut(&mut Ui)) {
        for _ in 0..(seconds * 60.).ceil() as u32 {
            self.frame(&mut describe);
        }
    }
    pub fn focus(&self) -> String {
        let tree = self.ui.tree();
        tree.0.iter().find(|widget| widget.is(State::Focused)).map_or(String::new(), |widget| widget.path.clone())
    }
    pub fn text(&self, path: &str) -> String {
        self.ui.get(path).expect("the widget exists").text
    }
    pub fn at(&self, x: f64, y: f64) -> Event {
        Event::Pointer(Vec2::new(x as f32, y as f32))
    }
}
/// The refusal of an act, with its fix.
pub fn refused(result: agentengine_core::Result<()>) -> String {
    let fault = result.expect_err("it should be refused");
    format!("{} | {}", fault.cause, fault.fix)
}
