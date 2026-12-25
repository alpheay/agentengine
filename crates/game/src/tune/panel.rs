//! The panel over the running game. What is on it is in [`page`](super::page), and here is everything around: when it is
//! open, who has the mouse and the keys, and what comes of a click.
use super::page::{Do, Kept, Look, NEW, Page, View};
use super::{Report, Spot};
use crate::game::{Game, Mouse, Place};
use crate::host::Host;
use crate::menu::Menu;
use crate::picture::Shot;
use crate::session::Session;
use agentengine_core::{Color, Fault, Rect2, Result, Vec2};
use agentengine_platform::{Clipboard, Input};
use agentengine_reflect::{Reader, Reflect, Value, serde_json};
use agentengine_ui::{Button, Colors, Device, Event, Key, Motion, Pad, Radius, Screen, Sizes, Space, Theme};
use std::path::Path;
use std::time::{Duration, Instant};

const KEPT: &str = ".x/tune/panel.json";
/// Where the panel stands is known again after this time.
const LOOK: Duration = Duration::from_millis(120);

/// Who gets what a person does while the panel is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hands {
    /// The mouse belongs to what is under it, and the keys to the game while nobody writes.
    #[default]
    Both,
    /// Everything is for the panel, the gamepad too.
    Panel,
    /// The game holds the mouse, as when the panel is closed.
    Game,
}

#[derive(Default)]
pub struct Panel {
    pub open: bool,
    pub menu: Menu,
    pub hands: Hands,
    /// The game stands still.
    pub held: bool,
    /// Somebody wants it to stand still, or to go on.
    pub hold: Option<bool>,
    pub(super) view: View,
    /// The two sticks that are pressed together.
    sticks: [bool; 2],
    pointer: Vec2,
    /// A place of the picture that was clicked to choose what is there.
    pick: Option<Vec2>,
    looked: Option<Instant>,
    written: Option<String>,
}

impl Panel {
    pub fn close<G: Game>(&mut self, session: &Session<G>) {
        self.open = false;
        self.hands = Hands::Both;
        self.view.picks = false;
        if let Ok(ui) = self.menu.ui() {
            ui.rest();
        }
        self.keep(session);
    }
    /// What a window does with the mouse.
    pub fn mouse(&self, wanted: Mouse) -> Mouse {
        if self.open && self.hands != Hands::Game { Mouse::Visible } else { wanted }
    }
    /// Whether the pointer or the keys are on it.
    pub fn is_used(&self) -> bool {
        self.open && self.hands != Hands::Game && (self.menu.is_over() || self.menu.caret().is_some())
    }

    fn keep<G: Game>(&mut self, session: &Session<G>) {
        if cfg!(feature = "packaged") || !session.keeps {
            return;
        }
        let text = self.view.kept.to_value().to_string();
        if self.written.as_ref() != Some(&text) {
            let file = session.root.join(KEPT);
            // Where a panel was is not worth a message.
            let _ = file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&file, &text));
            self.written = Some(text);
        }
    }
    fn remember(&mut self, root: &Path) {
        if self.written.is_some() {
            return;
        }
        let text = std::fs::read_to_string(root.join(KEPT)).unwrap_or_default();
        let value: Value = serde_json::from_str(&text).unwrap_or_default();
        if let Some(kept) = Kept::from_value(&value, &mut Reader::tolerant()) {
            self.view.kept = kept;
        }
        self.written = Some(text);
    }
}

/// Dark and quiet, so that it is read over every game and never taken for a part of it.
fn theme() -> Theme {
    let hex = Color::hex;
    Theme {
        colors: Colors {
            background: hex(0x0d1115ff),
            surface: hex(0x11161bf4),
            raised: hex(0x29323aff),
            sunken: hex(0x070a0dcc),
            line: hex(0xffffff24),
            text: hex(0xebeff2ff),
            muted: hex(0xa3afb8ff),
            accent: hex(0x62b9f5ff),
            on_accent: hex(0x06141fff),
            good: hex(0x6fd08cff),
            warn: hex(0xffb950ff),
            bad: hex(0xff8b80ff),
            focus: hex(0xc4e6ffff),
            scrim: hex(0x04070aa8),
            shadow: hex(0x00000080),
        },
        text: Sizes { caption: 12., body: 13.5, large: 15., heading: 16., title: 24., line_height: 1.2 },
        space: Space { gap: 6., padding: 10., margin: 10., control: 28., field: 150. },
        radius: Radius { control: 5., panel: 10. },
        motion: Motion { tooltip: 0.6, toast: 4., ..Motion::default() },
        ..Theme::default()
    }
}

/// Larger windows show it larger, but not by as much.
fn scale(size: [u32; 2]) -> f32 {
    Screen::new(size[0], size[1], 0.).scale().powf(0.85)
}

impl<G: Game> Host<G> {
    /// The key that opens it. `None` if the game has switched it off, or uses the key itself.
    fn panel_key(&self) -> Option<Key> {
        let settings = &self.session.settings;
        if cfg!(feature = "packaged") && !settings.tune_exported || settings.tune_key.is_empty() {
            return None;
        }
        self.free_key(&settings.tune_key)
    }
    fn free_key(&self, name: &str) -> Option<Key> {
        if self.session.controls.has(name) {
            return None;
        }
        match Menu::named(name, true)? {
            Event::Key { key, .. } => Some(key),
            _ => None,
        }
    }

    /// Open it, at an entity, a file or a value if there is a path.
    pub fn open_panel(&mut self, path: Option<&str>) -> Result<String> {
        let folder = self.session.base().folder.clone();
        self.panel.remember(&self.session.root.clone());
        self.tune.dials.look(&folder);
        let mut out = String::from("the panel is open");
        let kept = &mut self.panel.view.kept;
        if let Some(path) = path {
            let (spot, _) = self.tune.find(&self.session, path)?;
            out += &format!(" at {spot}");
            kept.show(&spot);
            let whole = spot.inside().is_empty();
            let view = &mut self.panel.view;
            (view.flash, view.goes, view.wanted) = (Some(NEW), !whole, (!whole).then_some(spot));
        } else if !self.panel.open && kept.page.is_none() {
            let dials = !self.tune.dials.all.is_empty() || !self.tune.dials.faults.is_empty();
            kept.page = Some(if dials { Page::Dials } else { Page::Entities });
        }
        if !self.panel.open {
            self.panel.open = true;
            self.panel.hands = Hands::Both;
            self.panel.view.left = self.tune.left(&self.session);
            self.panel.view.main = self.main_entity().unwrap_or_default();
            if self.panel.view.kept.left.is_none() {
                let main = self.panel.view.main.clone();
                let at = self.place_of(&main);
                self.panel.view.left_side = at.is_some_and(|at| at.get_center().x > self.size[0] as f32 * 0.62);
            }
        }
        self.look_at_panel();
        Ok(out + "\n")
    }

    /// Whom the player looks at: what the camera follows, or somebody with a name that says it.
    fn main_entity(&self) -> Option<String> {
        let world = self.session.world()?;
        let rig = world.all::<crate::Rig>().find_map(|(_, rig)| rig.target);
        let flat = || world.all::<agentengine_sprite::Camera2>().find_map(|(_, camera)| camera.follow);
        let named = || ["player", "hero"].iter().find_map(|name| world.find(name));
        rig.or_else(flat).or_else(named).map(|entity| world.label(entity))
    }

    /// Where an entity is in the picture of the player, in pixels of the window.
    fn place_of(&mut self, name: &str) -> Option<Rect2> {
        let open = std::mem::replace(&mut self.panel.open, false);
        let seen = self.look_only(|host| host.inspect(&Shot::new(host.size), usize::MAX));
        let point = self.point_of(name);
        self.panel.open = open;
        let seen = seen.ok()?;
        let entry = seen["entities"].as_array()?.iter().find(|entry| entry["entity"] == name);
        let n = |i: usize| entry?["rect"][i].as_f64().map(|n| n as f32);
        let rect = || Some(Rect2 { position: Vec2::new(n(0)?, n(1)?), size: Vec2::new(n(2)?, n(3)?) });
        let half = Vec2::new(12., 12.) * f64::from(scale(self.size));
        rect().or(point.map(|at| Rect2 { position: at - half, size: half * 2. }))
    }
    /// A light has no picture of its own, but it is somewhere.
    fn point_of(&mut self, name: &str) -> Option<Vec2> {
        let size = Vec2::new(self.size[0] as f32, self.size[1] as f32);
        let picture = self.look_only(|host| host.compose(&Shot::new(host.size))).ok()?;
        let live = self.session.live();
        let world = live.world?;
        let at = match crate::sound::place_of(world, world.find(name)?) {
            Place::At(at) => picture.eye.as_ref()?.project(at, size)?,
            Place::Flat(at) => picture.plane(live, &self.composer.library.art())?.look().to_screen(at),
            Place::Everywhere => return None,
        };
        Rect2 { position: Vec2::ZERO, size }.has_point(at).then_some(at)
    }

    /// An event of the window. `true` if the panel has used it, so that neither the interface of the game nor the game
    /// gets it.
    pub fn panel_window(&mut self, input: &Input) -> bool {
        if matches!(input, Input::Quit | Input::Resize { .. }) {
            return false;
        }
        let events = self.panel.menu.events(input);
        // What the window is like concerns everybody.
        if matches!(input, Input::Focus(_) | Input::Modifiers { .. }) {
            for event in events {
                self.panel.menu.input(event);
            }
            return false;
        }
        let mut used = false;
        for event in events {
            used = self.panel_event(event);
        }
        used
    }

    /// The same for something that an agent does.
    pub fn panel_event(&mut self, event: Event) -> bool {
        if let Event::Pointer(at) = event {
            self.panel.pointer = at;
        }
        if let Event::Key { key, down: true, repeat: false, .. } = event {
            if self.panel_key() == Some(key) {
                self.turn_panel();
                return true;
            }
            if self.panel.open && self.free_key("f2") == Some(key) {
                let hands = if self.panel.hands == Hands::Both { Hands::Panel } else { Hands::Both };
                self.give(hands, Device::Keyboard);
                return true;
            }
            if self.panel.open && self.free_key("f4") == Some(key) {
                self.does(vec![Do::Compare]);
                return true;
            }
        }
        // Both sticks pressed are the key of a gamepad.
        if let Event::Pad { button, down } = event {
            match button {
                Pad::LeftStick => self.panel.sticks[0] = down,
                Pad::RightStick => self.panel.sticks[1] = down,
                _ => {}
            }
            if self.panel.sticks == [true; 2] && down && self.panel_key().is_some() {
                self.panel.sticks = [false; 2];
                self.turn_panel();
                if self.panel.open {
                    self.give(Hands::Panel, Device::Gamepad);
                }
                return true;
            }
        }
        if !self.panel.open {
            return false;
        }
        let hands = self.panel.hands;
        let menu = &mut self.panel.menu;
        match &event {
            // Whoever got the press gets the release.
            Event::Key { down: false, .. } | Event::Pad { down: false, .. } | Event::Button { down: false, .. } => {
                menu.input(event) || hands == Hands::Panel
            }
            Event::Key { key, .. } if hands != Hands::Panel && matches!(key, Key::Enter | Key::Escape) => {
                // It is written, so the keys are for the game again.
                let writes = menu.caret().is_some();
                if writes {
                    menu.input(event);
                    self.rest();
                }
                writes
            }
            Event::Key { .. } | Event::Text(_) | Event::Compose(_) | Event::Paste(_) => {
                if hands != Hands::Panel && menu.caret().is_none() {
                    return false;
                }
                menu.input(event);
                true
            }
            Event::Pad { .. } | Event::Stick(_) | Event::RightStick(_) => {
                if hands == Hands::Panel {
                    menu.input(event);
                }
                hands == Hands::Panel
            }
            _ if hands == Hands::Game => false,
            Event::Button { button, .. } => {
                let left = *button == Button::Left;
                if menu.input(event) {
                    return true;
                }
                if hands == Hands::Both {
                    self.rest();
                }
                if left && self.panel.view.picks {
                    self.panel.pick = Some(self.panel.pointer);
                    return true;
                }
                if self.session.state.game.mouse() == Mouse::Captured && !self.panel.held {
                    self.give(Hands::Game, Device::Mouse);
                    return true;
                }
                false
            }
            _ => menu.input(event) || self.panel.view.picks,
        }
    }

    fn turn_panel(&mut self) {
        if self.panel.open {
            self.panel.close(&self.session);
        } else if let Err(fault) = self.open_panel(None) {
            self.session.once(&fault);
        }
    }

    /// From now on somebody else has the keys. The game must not go on walking because of one that is held.
    fn give(&mut self, hands: Hands, device: Device) {
        if self.panel.hands != hands {
            self.panel.hands = hands;
            self.session.controls.input(&Input::Focus(false));
            self.session.controls.input(&Input::Focus(true));
        }
        match self.panel.menu.ui() {
            Ok(ui) if hands == Hands::Panel => ui.wake(device),
            _ => self.rest(),
        }
    }
    /// What was being written is done, and the keys are for the game.
    fn rest(&mut self) {
        if let Ok(ui) = self.panel.menu.ui() {
            ui.rest();
        }
    }

    /// Describe the panel for a window of this size, and do what came of it.
    pub fn describe_panel(&mut self, size: [u32; 2], still: bool) -> Result<()> {
        if !self.panel.open {
            return Ok(());
        }
        let mut screen = Screen::new(size[0], size[1], self.menu.clock);
        screen.scale = Some(scale(size));
        self.tune.dials.look(&self.session.base().folder.clone());
        let is_open = self.panel.view.kept.page == Some(Page::Dials);
        let dials = if is_open { self.dial_rows() } else { Vec::new() };
        if let Some(file) = self.panel.view.kept.file.clone() {
            // Its text is read when somebody first looks at it.
            let _ = self.tune.value(&self.session, &Spot::File(file, String::new()));
        }
        let live: Vec<_> = self.tune.changes.iter().map(|change| change.spot.clone()).collect();
        let live: Vec<_> = live.iter().map(|spot| self.tune.row(&self.session, spot).map(|row| row.value)).collect();
        let Self { panel, tune, session, composer, .. } = self;
        let captures = session.state.game.mouse() == Mouse::Captured;
        let look = Look { tune, session, dials: &dials, live: &live, hands: panel.hands, held: panel.held, captures };
        let (menu, view) = (&mut panel.menu, &mut panel.view);
        menu.own(composer.fonts()?, screen, theme, still, |ui| look.page(ui, view))?;
        let todo = std::mem::take(&mut view.todo);
        self.does(todo);
        self.panel.view.now.clear();
        self.panel.view.goes = false;
        Ok(())
    }

    fn does(&mut self, todo: Vec<Do>) {
        for one in todo {
            if let Err(fault) = self.do_one(one) {
                self.say(&fault.to_string(), false);
            }
        }
    }
    fn say(&mut self, text: &str, good: bool) {
        if let Ok(ui) = self.panel.menu.ui() {
            let tone = if good { agentengine_ui::Tone::Good } else { agentengine_ui::Tone::Bad };
            ui.color(tone).toast(text);
        }
    }
    fn do_one(&mut self, one: Do) -> Result<()> {
        let session = &mut self.session;
        match one {
            Do::Set(spot, value) => self.tune.set(session, &spot, &value)?,
            Do::Settle => self.tune.settle(),
            Do::Undo => drop(self.tune.undo(session)?),
            Do::Redo => drop(self.tune.redo(session)?),
            Do::Revert(spot) => self.tune.revert(session, &spot)?,
            Do::Compare => {
                let before = !self.tune.before;
                self.tune.compare(session, before)?;
            }
            Do::Choose(spot, home) => self.tune.choose(session, &spot, home)?,
            Do::Save => {
                let report = self.tune.save(session, None)?;
                self.show_report(&report);
            }
            Do::Every(spot) => self.choose(&spot, true)?,
            Do::Hold(held) => self.panel.hold = Some(held),
            Do::Close => self.panel.close(session),
            Do::Hands(hands) => self.give(hands, Device::Keyboard),
            Do::Copy(text) => {
                Clipboard::new().and_then(|mut clipboard| clipboard.set(&text))?;
                self.say("copied", true);
            }
            Do::Flash => self.panel.view.flash = Some(NEW),
            Do::BringBack => {
                let left = std::mem::take(&mut self.panel.view.left);
                let mut lost = Vec::new();
                for (path, value) in left {
                    let done = self.tune.find(&self.session, &path);
                    let done = done.and_then(|(spot, _)| self.tune.set(&mut self.session, &spot, &value));
                    self.tune.settle();
                    if done.is_err() {
                        lost.push(path);
                    }
                }
                if !lost.is_empty() {
                    return Err(Fault::new(format!("these are not there any more: {}", lost.join(", "))));
                }
            }
        }
        Ok(())
    }
    fn show_report(&mut self, report: &Report) {
        match &report.saved[..] {
            [] => {}
            [one] => self.say(&format!("{} is saved in {}:{}", one.path, one.file, one.line), true),
            all => {
                let mut files: Vec<&str> = all.iter().map(|one| one.file.as_str()).collect();
                files.sort_unstable();
                files.dedup();
                self.say(&format!("{} values are saved in {}", all.len(), files.join(", ")), true);
            }
        }
        if report.open + report.code + report.faults.len() > 0 {
            self.panel.view.kept.page = Some(Page::Changes);
        }
    }

    /// What a click on the picture has chosen, and where the chosen one is. It needs the picture, so it is no part of
    /// the description.
    pub fn tend_panel(&mut self) {
        if !self.panel.open {
            return;
        }
        if let Some(at) = self.panel.pick.take() {
            self.panel.view.picks = false;
            match self.at_pixel(at) {
                Some(name) => {
                    self.panel.view.kept.show(&Spot::Entity(name, String::new()));
                    self.panel.view.flash = Some(NEW);
                }
                None => self.say("there is no entity at this place", false),
            }
        }
        if self.panel.looked.is_none_or(|looked| looked.elapsed() >= LOOK) {
            self.look_at_panel();
        }
    }
    /// The mark around an entity is where the entity is.
    pub fn look_at_panel(&mut self) {
        self.panel.looked = Some(Instant::now());
        self.panel.keep(&self.session);
        let picks = self.panel.view.picks;
        let flashes = self.panel.view.flash.is_some_and(|since| self.menu.clock - since < super::page::FLASH);
        let name = match (picks, &self.panel.view.kept.entity) {
            (true, _) if !self.panel.menu.is_over() => self.at_pixel(self.panel.pointer),
            (false, Some(name)) if flashes && self.panel.view.kept.page == Some(Page::Entities) => Some(name.clone()),
            _ => None,
        };
        let scale = scale(self.size);
        let rect = name.as_deref().and_then(|name| self.place_of(name));
        self.panel.view.frame = name.zip(rect.map(|rect| Rect2 {
            position: rect.position * f64::from(1. / scale),
            size: rect.size * f64::from(1. / scale),
        }));
    }
    /// The entity in front at a pixel of the picture.
    fn at_pixel(&mut self, at: Vec2) -> Option<String> {
        let open = std::mem::replace(&mut self.panel.open, false);
        let found = self.look_only(|host| host.pick(&Shot::new(host.size), at));
        self.panel.open = open;
        found.ok()?.as_array()?.iter().find_map(|one| one["entity"].as_str().map(str::to_owned))
    }
}
