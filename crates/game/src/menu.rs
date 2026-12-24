//! The interface of a game: menus, dialogs, text fields. It gets the input before the game does, and what comes of
//! it are commands, so a recording holds everything.
use crate::controls::Source;
use crate::crash::guard;
use crate::frame::fonts;
use crate::game::{Game, Place, Sound};
use crate::session::Session;
use agentengine_canvas::{Canvas, Draw, Fonts};
use agentengine_core::{Fault, Rect2, Result, Tick, Transform2D, Vec2};
use agentengine_platform::*;
use agentengine_reflect::{Reader, Reflect, Value, json};
use agentengine_ui::{Act, Button, Cue, Cursor, Event, Faces, Key, Mods, Pad, Screen, Theme, Ui};
use std::ops::Range;

#[derive(Default)]
pub struct Menu {
    ui: Option<Ui>,
    pub canvas: Canvas,
    /// Pixels for one unit of `canvas`.
    pub scale: f32,
    /// To notice that the file was read again.
    theme: Option<&'static Theme>,
    mods: Mods,
    sticks: [Vec2; 2],
    /// There was input that the description has not seen.
    pub waits: bool,
    /// Seconds for animations and double clicks. A window adds its own, and without one the ticks count.
    pub clock: f64,
    tick: Tick,
    pub sounds: Vec<Sound>,
}

impl Menu {
    /// Describe the interface for a window of this size. What the player has done becomes commands of the next tick,
    /// unless this is only a look at another moment.
    pub fn frame<G: Game>(
        &mut self,
        session: &mut Session<G>,
        fonts: &mut Fonts,
        size: [u32; 2],
        still: bool,
        live: bool,
    ) -> Result<Vec<Value>> {
        let ui = self.ui.get_or_insert_with(|| Ui::new(Faces { body: fonts::TEXT, heading: fonts::TITLE }));
        if let Some(theme) = session.settings.theme {
            let theme = theme.get();
            if !self.theme.is_some_and(|old| std::ptr::eq(old, theme)) {
                ui.set_theme(theme.clone());
                self.theme = Some(theme);
            }
        }
        if still {
            ui.finish_animations();
        }
        if !session.smooth {
            self.clock += session.tick.0.saturating_sub(self.tick.0) as f64 * Tick::DT;
        }
        self.tick = session.tick;
        self.canvas.clear();
        self.waits = false;
        let (mut sent, canvas, game) = (Vec::new(), &mut self.canvas, &session.state.game);
        let mut screen = Screen::new(size[0], size[1], self.clock);
        let wanted = game.preferences().interface;
        screen.scale = Some(screen.scale() * if wanted.is_finite() { wanted.clamp(0.5, 3.) } else { 1. });
        self.scale = screen.scale();
        if let Err(fault) = guard(|| ui.frame(&screen, fonts, canvas, |ui| game.ui(ui, &mut sent))).flatten() {
            // It is half described.
            (self.ui, self.theme) = (None, None);
            return Err(Fault { cause: format!("{} in `Game::ui`", fault.cause), ..fault });
        }
        if session.settings.ui_sounds {
            self.sounds.extend(ui.cues().iter().map(|cue| heard(*cue)));
        }
        if !live || session.is_played() {
            return Ok(Vec::new());
        }
        let told = sent.iter().map(Reflect::to_value).collect();
        sent.into_iter().for_each(|command| session.send(command));
        Ok(told)
    }

    pub fn ui(&mut self) -> Result<&mut Ui> {
        self.ui.as_mut().ok_or_else(|| Fault::new("the interface has never been described"))
    }

    /// `true` if the interface has used it, so the game must not.
    pub fn input(&mut self, event: Event) -> bool {
        let Some(ui) = &mut self.ui else { return false };
        self.waits = true;
        ui.input(event)
    }

    /// The same for an event of the window.
    pub fn window(&mut self, input: &Input) -> bool {
        let command = if cfg!(target_os = "macos") { KEY_META } else { KEY_CTRL };
        let event = match input {
            Input::Key { label, down, repeat, .. } => {
                Event::Key { key: key_of(*label, command), down: *down, repeat: *repeat, mods: self.mods }
            }
            Input::Text(text) | Input::Commit(text) => Event::Text(text.clone()),
            Input::Preedit(text) => Event::Compose(text.clone()),
            Input::Paste { text, .. } => Event::Paste(text.clone()),
            Input::Modifiers { shift, ctrl, alt, meta } => {
                let command = if cfg!(target_os = "macos") { *meta } else { *ctrl };
                self.mods = Mods { shift: *shift, alt: *alt, command };
                return false;
            }
            Input::Button { button, down, at, .. } => {
                self.input(Event::Pointer(*at));
                Event::Button { button: button_of(*button), down: *down }
            }
            Input::Move { at, .. } => Event::Pointer(*at),
            Input::Wheel { delta, .. } => Event::Wheel(*delta),
            // A touchpad tells pixels.
            Input::Pan(delta) => Event::Wheel(*delta * 0.05),
            Input::PadButton { button, down } => Event::Pad { button: pad_of(*button), down: *down },
            Input::PadAxis { axis: axis @ 0..=3, value } => {
                let stick = &mut self.sticks[usize::from(*axis / 2)];
                if axis % 2 == 0 {
                    stick.x = *value;
                } else {
                    stick.y = *value;
                }
                if *axis < 2 { Event::Stick(*stick) } else { Event::RightStick(*stick) }
            }
            Input::PadAxis { axis, value } => {
                let button = if *axis == 4 { Pad::LeftTrigger } else { Pad::RightTrigger };
                Event::Pad { button, down: *value > 0.5 }
            }
            Input::Focus(false) => Event::Blur,
            _ => return false,
        };
        self.input(event)
    }

    /// A key or button by its name, as an agent presses it. `None` if there is none of this name.
    pub fn named(name: &str, down: bool) -> Option<Event> {
        Some(match Source::parse(name).ok()? {
            Source::Key(code) => Event::Key { key: key_of(code, KEY_NONE), down, repeat: false, mods: Mods::default() },
            Source::Mouse(button) => Event::Button { button: button_of(button), down },
            Source::Pad(button) => Event::Pad { button: pad_of(button), down },
            Source::Trigger(4) => Event::Pad { button: Pad::LeftTrigger, down },
            Source::Trigger(_) => Event::Pad { button: Pad::RightTrigger, down },
        })
    }

    pub fn cursor(&self) -> CursorIcon {
        match self.ui.as_ref().map(Ui::cursor).unwrap_or_default() {
            Cursor::Arrow => CursorIcon::Default,
            Cursor::Hand => CursorIcon::Pointer,
            Cursor::Text => CursorIcon::Text,
            Cursor::Grab => CursorIcon::Grabbing,
        }
    }
    /// Where text is written, in pixels.
    pub fn caret(&self) -> Option<Vec2> {
        let rect = self.ui.as_ref()?.caret()?;
        Some(rect.position + Vec2::new(0., rect.size.y))
    }
    pub fn take_clipboard(&mut self) -> Option<String> {
        self.ui.as_mut()?.take_clipboard()
    }

    /// All widgets as text, or those below a path, and what is wrong with them.
    pub fn text(&mut self, below: &str) -> Result<String> {
        let ui = self.ui()?;
        let tree = ui.tree();
        if tree.0.is_empty() {
            return Ok("no widgets: `Game::ui` describes nothing in this state\n".into());
        }
        let mut out = String::new();
        let inside = |path: &str| {
            let rest = path.strip_prefix(below.trim_matches('/'));
            below.is_empty() || rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        };
        for widget in tree.0.iter().filter(|widget| inside(&widget.path)) {
            out += &format!("{widget}\n");
        }
        if out.is_empty() {
            return Err(ui.get(below).err().unwrap_or_else(|| Fault::new(format!("there is no widget `{below}`"))));
        }
        for problem in ui.problems().iter().filter(|problem| inside(&problem.path)) {
            out += &format!("problem: {problem}\n");
        }
        Ok(out)
    }
}

/// `click`, or `{"set": 0.5}` from the name and its value.
pub fn act_of(name: &str, value: &Value) -> Result<Act> {
    let name = name.trim().to_lowercase().replace([' ', '-'], "_");
    let whole = if value.is_null() { Value::from(name.clone()) } else { json!({name.clone(): value}) };
    let mut reader = Reader::strict();
    let made = Act::from_value(&whole, &mut reader);
    reader.finish().map_err(|fault| Fault { cause: format!("`{name}` cannot be done: {}", fault.cause), ..fault })?;
    made.ok_or_else(|| {
        Fault::new(format!("`{name}` cannot be done to a widget"))
            .fix("click, set VALUE, type TEXT, submit, hover, focus, scroll LINES, press, release or drag_to PATH")
    })
}

/// A quiet answer to everything that the player does.
fn heard(cue: Cue) -> Sound {
    let (name, volume, pitch) = match cue {
        Cue::Focus => ("blip", 0.18, 1.2),
        Cue::Click => ("click", 0.5, 1.),
        Cue::Change => ("blip", 0.3, 1.),
        Cue::Open => ("click", 0.35, 1.25),
        Cue::Close => ("click", 0.35, 0.8),
        Cue::Refuse => ("blip", 0.35, 0.5),
    };
    Sound { name: name.into(), place: Place::Everywhere, volume, pitch }
}

fn button_of(button: u8) -> Button {
    match button {
        1 => Button::Left,
        2 => Button::Right,
        3 => Button::Middle,
        8 => Button::Extra(4),
        9 => Button::Extra(5),
        other => Button::Extra(other),
    }
}

/// `command` is the key for shortcuts on this computer.
fn key_of(code: u32, command: u32) -> Key {
    match code {
        KEY_UP => Key::Up,
        KEY_DOWN => Key::Down,
        KEY_LEFT => Key::Left,
        KEY_RIGHT => Key::Right,
        KEY_TAB | KEY_BACKTAB => Key::Tab,
        KEY_ENTER | KEY_KP_ENTER => Key::Enter,
        KEY_ESCAPE => Key::Escape,
        KEY_SPACE => Key::Space,
        KEY_BACKSPACE => Key::Backspace,
        KEY_DELETE => Key::Delete,
        KEY_HOME => Key::Home,
        KEY_END => Key::End,
        KEY_PAGEUP => Key::PageUp,
        KEY_PAGEDOWN => Key::PageDown,
        KEY_SHIFT => Key::Shift,
        KEY_ALT => Key::Alt,
        code if code == command => Key::Command,
        KEY_CTRL => Key::Control,
        KEY_F1..=KEY_F24 => Key::F((code - KEY_F1 + 1) as u8),
        code => match char::from_u32(code) {
            Some(sign) if code < KEY_SPECIAL && !sign.is_control() => {
                Key::Char(sign.to_lowercase().next().unwrap_or(sign))
            }
            _ => Key::Other(code),
        },
    }
}

/// The numbers of [`Bindings`](crate::Bindings).
fn pad_of(button: u8) -> Pad {
    match button {
        0 => Pad::A,
        1 => Pad::B,
        2 => Pad::X,
        3 => Pad::Y,
        4 => Pad::Select,
        6 => Pad::Start,
        7 => Pad::LeftStick,
        8 => Pad::RightStick,
        9 => Pad::LeftShoulder,
        10 => Pad::RightShoulder,
        11 => Pad::Up,
        12 => Pad::Down,
        13 => Pad::Left,
        14 => Pad::Right,
        other => Pad::Other(other),
    }
}

/// Draw one canvas into another. `place` leads from the units of `from` to those of `to`, and only moves and scales.
/// `clear` is how many pixels a unit of `from` has, so that its texts are as clear as they can be.
pub fn append(to: &mut Canvas, from: &Canvas, place: Transform2D, clear: f32) {
    let (points, colors, strings) = (to.points.len(), to.colors.len(), to.strings.len());
    to.points.extend_from_slice(&from.points);
    to.colors.extend_from_slice(&from.colors);
    to.strings.push_str(&from.strings);
    to.clip(None);
    to.draw_set_transform_matrix(place);
    let moved = |range: &mut Range<usize>, by: usize| *range = range.start + by..range.end + by;
    for command in &from.commands {
        let mut command = command.clone();
        match &mut command {
            Draw::Polyline { points: p, colors: c, .. } => {
                moved(p, points);
                moved(c, colors);
            }
            Draw::Polygon { points: p, colors: c, uvs, .. } => {
                moved(p, points);
                moved(uvs, points);
                moved(c, colors);
            }
            Draw::Text { text, options, .. } => {
                moved(text, strings);
                options.oversampling = if options.oversampling > 0. { options.oversampling } else { clear };
            }
            Draw::Transform(own) => *own = place * *own,
            Draw::Clip(Some(rect)) => {
                let position = place * rect.position;
                *rect = Rect2 { position, size: place * rect.end() - position };
            }
            _ => {}
        }
        to.commands.push(command);
    }
    to.clip(None);
    to.draw_set_transform_matrix(Transform2D::IDENTITY);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    #[test]
    fn every_key_of_the_window_is_one_of_the_interface() {
        let event = |name: &str| Menu::named(name, true).unwrap();
        let key = |key: Key| Event::Key { key, down: true, repeat: false, mods: Mods::default() };
        assert_eq!(event("w"), key(Key::Char('w')));
        assert_eq!(event("escape"), key(Key::Escape));
        assert_eq!(event("f5"), key(Key::F(5)));
        assert_eq!(event("mouse right"), Event::Button { button: Button::Right, down: true });
        assert_eq!(event("pad south"), Event::Pad { button: Pad::A, down: true });
        assert_eq!(event("pad left"), Event::Pad { button: Pad::Left, down: true });
        assert!(Menu::named("jump", true).is_none());
    }

    #[test]
    fn acts_are_read_from_a_name_and_a_value() {
        assert_eq!(act_of("click", &Value::Null).unwrap(), Act::Click);
        assert_eq!(act_of("Set", &json!(0.5)).unwrap(), Act::Set(json!(0.5)));
        assert_eq!(act_of("drag to", &json!("bag/2")).unwrap(), Act::DragTo("bag/2".into()));
        assert!(act_of("clik", &Value::Null).unwrap_err().to_string().contains("click"));
    }

    #[derive(Clone, Reflect)]
    struct Shop {
        open: bool,
        jumps: u32,
        volume: f32,
        name: String,
    }
    #[derive(Clone, Reflect)]
    enum Command {
        Jump,
        Open(bool),
        Volume(f32),
        Name(String),
    }
    impl Game for Shop {
        const NAME: &str = "shop";
        type Command = Command;
        fn settings(settings: &mut Settings) {
            settings.bindings.action("jump", ["space"]);
        }
        fn new(_: &mut Start) -> Result<Self> {
            Ok(Self { open: false, jumps: 0, volume: 1., name: String::new() })
        }
        fn preferences(&self) -> crate::Preferences {
            crate::Preferences { interface: 1. + self.jumps as f32 * 0.25, ..Default::default() }
        }
        fn step(&mut self, step: &mut Step<Command>) {
            for command in step.commands {
                match command {
                    Command::Jump => self.jumps += 1,
                    Command::Open(open) => self.open = *open,
                    Command::Volume(volume) => self.volume = *volume,
                    Command::Name(name) => self.name.clone_from(name),
                }
            }
        }
        fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
            if input.pressed("jump") {
                send.push(Command::Jump);
            }
            if input.pressed("escape") {
                send.push(Command::Open(true));
            }
        }
        fn draw(&self, frame: &mut Frame) {
            frame.text(&format!("jumps {}", self.jumps), Vec2::new(20., 20.), 30., Color::WHITE);
        }
        fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
            if !self.open {
                return;
            }
            ui.anchor(Anchor::Center).width(320).id("menu").panel(|ui| {
                ui.heading("Shop");
                ui.paragraph("Everything here is free today, and tomorrow it is not.");
                let (mut volume, mut name) = (self.volume, self.name.clone());
                if ui.slider("Volume", &mut volume, 0.0..=1.0).changed() {
                    send.push(Command::Volume(volume));
                }
                if ui.text_field("Name", &mut name).changed() {
                    send.push(Command::Name(name));
                }
                if ui.autofocus().button("Leave").clicked() || ui.back() {
                    send.push(Command::Open(false));
                }
            });
        }
    }

    /// In a window and through the socket.
    #[test]
    fn the_interface_gets_the_keys_before_the_game() {
        let mut play = Play::<Shop>::new(1).unwrap();
        play.press("space").step(1);
        assert_eq!(play.get("jumps").unwrap(), 1.);
        play.press("escape").step(1);
        assert!(play.shows("Shop").unwrap() && play.shows("jumps 1").unwrap());
        // The button has the focus, so the key presses it, and nobody jumps.
        play.press("space").step(1);
        assert_eq!((play.get("jumps").unwrap(), play.get("open").unwrap()), (1., 0.));
        play.press("escape").step(1);
        // Escape goes back, and the game does not open it again.
        play.press("escape").step(2);
        assert_eq!(play.get("open").unwrap(), 0.);
        // An action goes to the game in any case.
        play.press("escape").step(1).press("jump").step(1);
        assert_eq!((play.get("jumps").unwrap(), play.get("open").unwrap()), (2., 1.));
        assert!(!play.shows("nothing like this").unwrap());
        // It needs two lines, and is found as it was written.
        assert!(play.shows("free today, and tomorrow it is not").unwrap());
        play.check().unwrap();
    }

    #[test]
    fn widgets_are_used_by_their_path() {
        let mut play = Play::<Shop>::new(1).unwrap();
        assert!(play.ui().unwrap().starts_with("no widgets"));
        assert!(play.click("menu/leave").is_err());
        play.press("escape").step(1);
        let text = play.ui().unwrap();
        assert!(text.contains("volume slider \"Volume\" = 1") && !text.contains("problem"), "{text}");
        play.act("menu/volume", "set", 0.25).unwrap().act("menu/name", "type", "Bo").unwrap().step(1);
        assert_eq!((play.game().volume, play.game().name.as_str()), (0.25, "Bo"));
        let fault = play.click("menu/leav").err().unwrap();
        assert!(fault.to_string().contains("leave"), "{fault}");
        play.click("menu/leave").unwrap().step(1);
        assert!(!play.game().open);
        play.check().unwrap();
    }

    #[test]
    fn the_player_decides_how_large_the_interface_is() {
        let mut play = Play::<Shop>::new(1).unwrap();
        play.press("escape").step(1);
        let height = |play: &mut Play<Shop>, text: &str| {
            let seen = play.inspect().unwrap();
            let one = seen["texts"].as_array().unwrap().iter().find(|one| one["text"] == text).unwrap().clone();
            one["rect"][3].as_f64().unwrap()
        };
        let (label, drawn) = (height(&mut play, "Leave"), height(&mut play, "jumps 0"));
        play.set("jumps", 4).unwrap();
        // The widgets are twice as large, what the game draws is not.
        let (large, still) = (height(&mut play, "Leave"), height(&mut play, "jumps 4"));
        assert!((1.8..2.2).contains(&(large / label)) && (still - drawn).abs() < 1., "{label} {large} {drawn} {still}");
        play.click("menu/leave").unwrap().step(1);
        assert!(!play.game().open);
    }

    /// The pictures of an agent have the interface, and looking changes nothing.
    #[test]
    fn a_smaller_picture_shows_the_same_interface() {
        let mut host = crate::host::Host::new(crate::session::Session::<Shop>::new(1, None, "".into()).unwrap());
        host.session.send(Command::Open(true));
        host.session.step();
        let seen = |host: &mut crate::host::Host<Shop>, size: [u32; 2]| {
            let seen = host.inspect(&crate::picture::Shot::new(size), 40).unwrap();
            let find = |text: &str| seen["texts"].as_array().unwrap().iter().find(|one| one["text"] == text).cloned();
            let rect = find("Leave").unwrap()["rect"].clone();
            [0, 1, 2, 3].map(|i| rect[i].as_f64().unwrap())
        };
        let (large, small) = (seen(&mut host, [1280, 720]), seen(&mut host, [640, 360]));
        assert!(large.iter().zip(small).all(|(a, b)| (a * 0.5 - b).abs() <= 1.), "{large:?} {small:?}");
        let hash = host.session.hash();
        host.sheet(&["game".into(), "game+30".into()]).unwrap();
        host.session.step();
        assert_eq!(host.session.hash(), hash);
    }
}
