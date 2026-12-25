//! Pictures of keys, mice and gamepads for hints that are always right: they show what the player holds, and the keys
//! that they have chosen. `HINTS.hint(ui, "jump", "Jump")` is all that a game needs.
use agentengine_game::canvas::{Align as Side, Canvas, Image, StyleBox};
use agentengine_game::math::real;
use agentengine_game::prelude::*;
use agentengine_game::ui::{Align, Justify};
use agentengine_game::{Device, Gamepad, Grip, Spot, fonts};

/// All pictures, as they lie in the file: thirteen in a row.
#[rustfmt::skip]
pub const NAMES: [&str; 163] = [
    "key", "pad-create", "pad-options", "key-a", "key-b", "key-c", "key-d", "key-e", "key-f", "key-g", "key-h", "key-i",
    "key-j", "key-k", "key-l", "key-m", "key-n", "key-o", "key-p", "key-q", "key-r", "key-s", "key-t", "key-u", "key-v",
    "key-w", "key-x", "key-y", "key-z", "key-0", "key-1", "key-2", "key-3", "key-4", "key-5", "key-6", "key-7", "key-8",
    "key-9", "key-f1", "key-f2", "key-f3", "key-f4", "key-f5", "key-f6", "key-f7", "key-f8", "key-f9", "key-f10",
    "key-f11", "key-f12", "key-up", "key-down", "key-left", "key-right", "key-arrows", "key-arrows-x", "key-arrows-y",
    "key-space", "key-enter", "key-kp-enter", "key-escape", "key-tab", "key-shift", "key-ctrl", "key-alt", "key-option",
    "key-command", "key-backspace", "key-delete", "key-insert", "key-home", "key-end", "key-pageup", "key-pagedown",
    "key-capslock", "key-print", "key-pause", "key-any", "key-comma", "key-period", "key-slash", "key-backslash",
    "key-minus", "key-plus", "key-equal", "key-semicolon", "key-apostrophe", "key-bracketleft", "key-bracketright",
    "key-asterisk", "key-less", "mouse", "mouse-left", "mouse-right", "mouse-middle", "mouse-back", "mouse-forward",
    "mouse-wheel", "mouse-wheel-up", "mouse-wheel-down", "mouse-move", "mouse-move-x", "mouse-move-y", "pad-a", "pad-b",
    "pad-x", "pad-y", "pad-lb", "pad-rb", "pad-lt", "pad-rt", "pad-ls", "pad-rs", "pad-view", "pad-menu", "pad-cross",
    "pad-circle", "pad-square", "pad-triangle", "pad-l1", "pad-r1", "pad-l2", "pad-r2", "pad-l3", "pad-r3",
    "pad-a-white", "pad-b-white", "pad-x-white", "pad-y-white", "pad-l", "pad-r", "pad-zl", "pad-zr", "pad-minus",
    "pad-plus", "pad-south", "pad-east", "pad-west", "pad-north", "stick-left", "stick-left-x", "stick-left-y",
    "stick-left-up", "stick-left-down", "stick-left-left", "stick-left-right", "stick-right", "stick-right-x",
    "stick-right-y", "stick-right-up", "stick-right-down", "stick-right-left", "stick-right-right", "dpad", "dpad-x",
    "dpad-y", "dpad-up", "dpad-down", "dpad-left", "dpad-right", "stick-left-press", "stick-right-press",
];
const FILE: &str = "sprites/prompts.webp";
const SIDE: f32 = 128.;
const INK: u32 = 0x1f2433ff;

/// What stands for one key or button: a picture of [`NAMES`], or an empty key with this text on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sign {
    Picture(&'static str),
    Key(String),
}

/// How hints look. `const HINTS: Prompts = Prompts::new(40.);` and then `HINTS.hint(ui, "jump", "Jump")`.
///
/// The name in all of these is that of an action or an axis of the game. Two axes with a plus between them are one hint:
/// `right+up` shows a whole stick, all four arrows, or W, A, S and D. A key that is always the same can be named
/// itself: `escape`, `mouse left`, `pad start`, or a name of [`NAMES`]. `gas>` is only the key for more of the axis `gas`,
/// and `gas<` the one for less.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prompts {
    /// How high a picture is, in the units of the interface or the canvas. A key fills four fifths of it.
    pub size: f32,
    /// Always show the keyboard or always the gamepad, for example beside each other on a page. Without it, it is
    /// what the player used last.
    pub device: Option<Device>,
    /// What is written on the buttons of the gamepad, if the player shall choose it. Without it a window asks the
    /// gamepad.
    pub gamepad: Option<Gamepad>,
    /// How high the letters beside the pictures are. Without it they are as the theme has them.
    pub text: Option<f32>,
}

impl Default for Prompts {
    fn default() -> Self {
        Self::new(40.)
    }
}

impl Prompts {
    pub const fn new(size: f32) -> Self {
        Self { size, device: None, gamepad: None, text: None }
    }

    /// The pictures alone, in an interface.
    pub fn show(&self, ui: &mut Ui, name: &str) {
        let signs = self.signs(&ui.grip(), name);
        let wide = signs.iter().map(|sign| sign.wide(self.size)).sum::<f32>();
        // So that `ui` and a test can read what is there.
        let told: Vec<&str> = signs.iter().map(Sign::name).collect();
        ui.id(told.join(" ")).canvas(wide, self.size, |canvas, _| {
            draw(canvas, &signs, Vec2::ZERO, self.size);
        });
    }

    /// The pictures and what they do, in an interface.
    pub fn hint(&self, ui: &mut Ui, name: &str, does: &str) {
        ui.gap(self.size * 0.08).align(Align::Center).row(|ui| {
            self.show(ui, name);
            self.word(ui, does);
        });
    }
    fn word(&self, ui: &mut Ui, text: &str) {
        if let Some(size) = self.text {
            ui.text_size(size);
        }
        ui.label(text);
    }

    /// A sentence with pictures in it: `HINTS.line(ui, "Hold {dash} to run, and press {jump} at the edge.")`. Where there
    /// is no room for all of it, it goes on in a second line.
    pub fn line(&self, ui: &mut Ui, text: &str) {
        let letters = self.text.unwrap_or(ui.theme().text.body);
        ui.wrap().gap(letters * 0.3).align(Align::Center).justify(Justify::Center).row(|ui| {
            for word in words(text) {
                match word[..] {
                    [(text, false)] => self.word(ui, text),
                    [(name, true)] => self.show(ui, name),
                    // A full stop stays with the picture before it.
                    _ => ui.gap(0).align(Align::Center).row(|ui| {
                        for (part, is_picture) in &word {
                            if *is_picture { self.show(ui, part) } else { self.word(ui, part) }
                        }
                    }),
                }
            }
        });
    }

    /// A sign in the world, whose tip is at this place: `HINTS.sign(frame, above_the_door, "use", "Open")`, in
    /// [`Game::draw`]. It hangs in the air and moves a little. At the edge of the picture it stays inside, and it fades
    /// when its place has left the picture.
    pub fn sign(&self, frame: &mut Frame, place: impl Into<Spot>, name: &str, does: &str) {
        let Some(tip) = frame.at(place) else { return };
        let size = self.size;
        let letters = size * 0.5;
        let signs = self.signs(&frame.grip(), name);
        let keys = signs.iter().map(|sign| sign.wide(size)).sum::<f32>();
        let words = if does.is_empty() { 0. } else { frame.text_width(does, letters) + size * 0.42 };
        let body = Vec2::new(keys + words + size * 0.12, size * 1.08);
        let float = real::sin(frame.time * 3.) as f32 * size * 0.04;
        let mut corner = tip + Vec2::new(-body.x * 0.5, -body.y - size * 0.3 + float);
        let (edge, window) = (size * 0.2, frame.size);
        let away = |at: f32, end: f32| (-at).max(at - end).max(0.);
        let away = away(tip.x, window.x).max(away(tip.y, window.y));
        if away > size {
            return;
        }
        corner.x = corner.x.min(window.x - body.x - edge).max(edge);
        corner.y = corner.y.min(window.y - body.y - edge).max(edge);
        // The tail still points to its place, as far as the plate goes.
        let tip_x = tip.x.min(corner.x + body.x - size * 0.5).max(corner.x + size * 0.5);
        if away > 0. {
            frame.canvas.group(Color::WHITE.with_alpha(f64::from(1. - away / size)), None);
        }
        let ground = Color::hex(INK).with_alpha(0.86);
        let style = StyleBox { fill: ground, radius: [size * 0.34; 4], ..StyleBox::default() };
        frame.canvas.draw_style_box(&style, Rect2::new(corner, body));
        let low = corner.y + body.y;
        let tail = [
            Vec2::new(tip_x - size * 0.16, low),
            Vec2::new(tip_x + size * 0.16, low),
            Vec2::new(tip_x, low + size * 0.18),
        ];
        frame.canvas.draw_colored_polygon(&tail, ground, &[], None);
        let keys = draw(&mut frame.canvas, &signs, corner + Vec2::new(size * 0.06, size * 0.03), size);
        let beside = if signs.is_empty() { 0.27 } else { 0.12 };
        let at = corner + Vec2::new(keys + size * beside, (body.y - letters * 1.2) * 0.5);
        frame.text(does, at, letters, Color::WHITE);
        if away > 0. {
            frame.canvas.end_group();
        }
    }

    /// What [`show`](Self::show) shows, for a drawing of your own with [`draw`].
    pub fn signs(&self, grip: &Grip, name: &str) -> Vec<Sign> {
        if name.trim().is_empty() {
            // Only words: a door that is locked, a name.
            return Vec::new();
        }
        let mut grip = grip.clone();
        grip.device = self.device.unwrap_or(grip.device);
        grip.gamepad = self.gamepad.unwrap_or(grip.gamepad);
        // An axis has two keys, `a/d`, or is one half of a stick, `pad left x`.
        let sources = name.split('+').map(|name| {
            let (name, half) = match name.trim() {
                name if name.len() > 1 && name.ends_with(['<', '>']) => name.split_at(name.len() - 1),
                name => (name, ""),
            };
            let source = grip.first(name).unwrap_or(name).trim_start_matches('-');
            match (source.split_once('/'), half) {
                (Some((less, _)), "<") => less,
                (Some((_, more)), ">") => more,
                _ => source,
            }
        });
        let mut halves: Vec<Vec<&str>> =
            sources.map(|source| source.split('/').map(str::trim).filter(|half| *half != "none").collect()).collect();
        if let [across, up] = &mut halves[..]
            && let ([left, right], [down, up]) = (&across[..], &up[..])
        {
            halves = vec![vec![up, left, down, right]];
        }
        let keys: Vec<&str> = halves.concat();
        let has = |all: &[&str]| keys.len() == all.len() && all.iter().all(|one| keys.contains(one));
        for (all, name) in TOGETHER {
            if has(all) {
                return vec![Sign::Picture(name)];
            }
        }
        let keys = if keys == ["s", "w"] { vec!["w", "s"] } else { keys };
        keys.into_iter().map(|key| Sign::of(key, &grip)).collect()
    }
}

/// The words of a sentence. A picture is one too, and what stands beside it without a space hangs together with it: each
/// part has its text, and whether it is the name of a picture.
fn words(text: &str) -> Vec<Vec<(&str, bool)>> {
    let mut words = vec![Vec::new()];
    for (n, part) in text.split(['{', '}']).enumerate() {
        if n % 2 == 1 {
            words.last_mut().unwrap().push((part, true));
            continue;
        }
        for (k, word) in part.split(char::is_whitespace).enumerate() {
            if k > 0 {
                words.push(Vec::new());
            }
            if !word.is_empty() {
                words.last_mut().unwrap().push((word, false));
            }
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

/// Several that have one picture.
const TOGETHER: [(&[&str], &str); 10] = [
    (&["left", "right", "up", "down"], "key-arrows"),
    (&["left", "right"], "key-arrows-x"),
    (&["up", "down"], "key-arrows-y"),
    (&["pad left", "pad right", "pad up", "pad down"], "dpad"),
    (&["pad left", "pad right"], "dpad-x"),
    (&["pad up", "pad down"], "dpad-y"),
    (&["pad left x", "pad left y"], "stick-left"),
    (&["pad right x", "pad right y"], "stick-right"),
    (&["mouse x", "mouse y"], "mouse-move"),
    (&["mouse wheel"], "mouse-wheel"),
];

/// A button of the gamepad: as letters, as shapes, and with swapped letters.
#[rustfmt::skip]
const PAD: [(&str, [&str; 3]); 20] = [
    ("south", ["pad-a", "pad-cross", "pad-b-white"]),
    ("east", ["pad-b", "pad-circle", "pad-a-white"]),
    ("west", ["pad-x", "pad-square", "pad-y-white"]),
    ("north", ["pad-y", "pad-triangle", "pad-x-white"]),
    ("select", ["pad-view", "pad-create", "pad-minus"]),
    ("start", ["pad-menu", "pad-options", "pad-plus"]),
    ("left shoulder", ["pad-lb", "pad-l1", "pad-l"]),
    ("right shoulder", ["pad-rb", "pad-r1", "pad-r"]),
    ("left trigger", ["pad-lt", "pad-l2", "pad-zl"]),
    ("right trigger", ["pad-rt", "pad-r2", "pad-zr"]),
    ("left stick", ["stick-left-press"; 3]),
    ("right stick", ["stick-right-press"; 3]),
    ("up", ["dpad-up"; 3]),
    ("down", ["dpad-down"; 3]),
    ("left", ["dpad-left"; 3]),
    ("right", ["dpad-right"; 3]),
    ("left x", ["stick-left-x"; 3]),
    ("left y", ["stick-left-y"; 3]),
    ("right x", ["stick-right-x"; 3]),
    ("right y", ["stick-right-y"; 3]),
];
const SYMBOLS: [(char, &str); 13] = [
    (',', "comma"),
    ('.', "period"),
    ('/', "slash"),
    ('\\', "backslash"),
    ('-', "minus"),
    ('+', "plus"),
    ('=', "equal"),
    (';', "semicolon"),
    ('\'', "apostrophe"),
    ('[', "bracketleft"),
    (']', "bracketright"),
    ('*', "asterisk"),
    ('<', "less"),
];

/// A long word is small in its picture, so a wide key with a text shows it better. A scene can use the picture.
const SMALL: [&str; 12] = [
    "key-space",
    "key-enter",
    "key-kp-enter",
    "key-shift",
    "key-ctrl",
    "key-backspace",
    "key-home",
    "key-pageup",
    "key-pagedown",
    "key-capslock",
    "key-print",
    "key-pause",
];

impl Sign {
    /// For one key or button by its name in the bindings, such as `space`, `mouse left` or `pad south`.
    pub fn of(source: &str, grip: &Grip) -> Self {
        if let Some(button) = source.strip_prefix("pad ") {
            let signs = PAD.iter().find(|(name, _)| *name == button).map(|(_, signs)| signs[grip.gamepad as usize]);
            return signs.map_or_else(|| Self::Key(grip.written(source)), Self::Picture);
        }
        let written = grip.written(source);
        let mut letters = written.chars();
        // A letter is what the player has on this key, which depends on their keyboard.
        let name = match (letters.next(), letters.next()) {
            (Some(letter), None) => match SYMBOLS.iter().find(|(symbol, _)| *symbol == letter) {
                Some((_, name)) => format!("key-{name}"),
                None => format!("key-{}", letter.to_lowercase()),
            },
            _ => match source {
                "alt" if cfg!(target_os = "macos") => "key-option".into(),
                "meta" if cfg!(target_os = "macos") => "key-command".into(),
                _ if source.starts_with("mouse ") => source.replace(' ', "-"),
                _ => format!("key-{}", source.replace(' ', "-")),
            },
        };
        let known = |name: &str| NAMES.iter().find(|known| **known == name).filter(|name| !SMALL.contains(name));
        known(&name).or_else(|| known(source)).map_or(Self::Key(written), |name| Self::Picture(name))
    }

    /// That of the picture, or the text on the key.
    pub fn name(&self) -> &str {
        match self {
            Self::Picture(name) => name,
            Self::Key(text) => text,
        }
    }

    /// How wide it is when it is so high. Only a key with a long text is wider than high.
    pub fn wide(&self, high: f32) -> f32 {
        match self {
            Self::Picture(_) => high,
            Self::Key(text) => high * (0.52 + text.chars().count() as f32 * LETTER * 0.6).max(1.),
        }
    }
}
/// How high the text on an empty key is.
const LETTER: f32 = 0.38;

/// Draw them beside each other, with their upper left corner here, and tell how wide they are together.
pub fn draw(canvas: &mut Canvas, signs: &[Sign], corner: Vec2, size: f32) -> f32 {
    let mut x = 0.;
    for sign in signs {
        let (at, wide) = (corner + Vec2::new(x, 0.), sign.wide(size));
        let name = if let Sign::Picture(name) = sign { name } else { "key" };
        let index = NAMES.iter().position(|known| *known == name).unwrap_or(0);
        let place = Vec2::new((index % 13) as f32, (index / 13) as f32) * f64::from(SIDE);
        // An empty key is as wide as its text: its two ends keep their shape, and the middle is stretched.
        let ends = [0., SIDE * 0.4, SIDE * 0.6, SIDE];
        let edges = [0., size * 0.4, wide - size * 0.4, wide];
        for n in if wide > size { 0..3 } else { 0..1 } {
            let (from, to, left, right) = match wide > size {
                true => (ends[n], ends[n + 1], edges[n], edges[n + 1]),
                false => (0., SIDE, 0., size),
            };
            let source = Rect2::new(place + Vec2::new(from, 0.), Vec2::new(to - from, SIDE));
            let rect = Rect2::new(at + Vec2::new(left, 0.), Vec2::new(right - left, size));
            canvas.draw_texture_rect_region(&Image::new(FILE, 1, 1), rect, source, Color::WHITE, false, true);
        }
        if let Sign::Key(text) = sign {
            let base = at + Vec2::new(0., size * (0.5 + LETTER * 0.34));
            let high = (size * LETTER).round().max(1.) as u16;
            canvas.draw_string(fonts::TITLE, base, text, Side::Center, wide, high, Color::hex(INK));
        }
        x += wide;
    }
    x
}

#[test]
fn a_hint_shows_what_the_player_has() {
    let mut grip = Grip::default();
    let hints = Prompts::default();
    let names = |hints: Prompts, grip: &Grip, name| {
        hints.signs(grip, name).iter().map(|sign| sign.name().to_owned()).collect::<Vec<_>>().join(" ")
    };
    // Without an action of this name it is the key itself.
    for (source, shown) in [
        ("space", "Space"),
        ("escape", "key-escape"),
        ("w", "key-w"),
        ("comma", "key-comma"),
        ("a/d", "key-a key-d"),
        ("left/right", "key-arrows-x"),
        ("left/right+down/up", "key-arrows"),
        ("a/d+s/w", "key-w key-a key-s key-d"),
        ("s/w", "key-w key-s"),
        ("none/d", "key-d"),
        ("mouse left", "mouse-left"),
        ("mouse-wheel-up", "mouse-wheel-up"),
        ("pad left x+pad left y", "stick-left"),
        ("-pad left y", "stick-left-y"),
        ("pad start", "pad-menu"),
        ("kp 5", "Num 5"),
        ("f13", "F13"),
    ] {
        assert_eq!(names(hints, &grip, source), shown, "{source}");
    }
    grip.gamepad = Gamepad::Shapes;
    assert_eq!(names(hints, &grip, "pad south"), "pad-cross");
    let chosen = Prompts { gamepad: Some(Gamepad::Swapped), ..hints };
    assert_eq!(names(chosen, &grip, "pad south"), "pad-b-white");
    assert!(Sign::Key("Num 5".into()).wide(40.) > 50.);
    // Every name in the tables is one of the file.
    let pads = PAD.iter().flat_map(|(_, names)| names).chain(TOGETHER.iter().map(|(_, name)| name));
    pads.for_each(|name| assert!(NAMES.contains(name), "{name}"));
}

#[test]
fn a_sentence_breaks_between_its_words() {
    let read = |text| words(text).iter().map(|word| word.len()).collect::<Vec<_>>();
    assert_eq!(words("Press {jump}, or not")[1], [("jump", true), (",", false)]);
    assert_eq!(read("Hold {dash} to run,  and press {jump}."), [1, 1, 1, 1, 1, 1, 2]);
    assert_eq!(read("{a+b}"), [1]);
    assert!(words(" ").is_empty());
}
