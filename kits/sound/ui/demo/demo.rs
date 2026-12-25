//! A menu, somebody who talks, and points at the end of a level, as a game would have them, and a list of all sounds.
use agentengine_game::Flash;
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub page: usize,
    pub item: usize,
    pub level: f32,
    pub music: bool,
    pub coins: u32,
    /// Who talks: 0 somebody large, 1 anybody, 2 somebody small. How many letters are there, and ticks since the last.
    pub voice: usize,
    pub letters: usize,
    /// Ticks since the level was won.
    pub won: Option<u32>,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// The sound with this name.
    Hear(String),
    Page(usize),
    Item(usize),
    Level(f32),
    Music(bool),
    Buy,
    Talk(usize),
    Win,
}

static THEME: Tuning<Theme> = Tuning::new(
    "ui.toml",
    "text = { caption = 12, body = 15 }\nspace = { gap = 7, padding = 18, margin = 18, control = 32 }",
);
const PAGES: [&str; 3] = ["Items", "Shop", "Options"];
const ITEMS: [&str; 4] = ["Lantern", "Rope", "Old key", "Letter"];
const VOICES: [(&str, &str, &str); 3] = [
    ("The miller", "letter-low", "Hm. Nobody has been down there since the winter. Take the lantern."),
    ("Mira", "letter", "You found it! Come on, the boat leaves before the sun is up."),
    ("The mouse", "letter-high", "Psst! Over here! I know a way in, but it is very, very small."),
];
const POINTS: u32 = 1250;
/// Ticks until all points are counted, and from one star to the next.
const COUNTED: u32 = 72;
const STAR: u32 = 22;

const SOUNDS: [(&str, &[&str]); 5] = [
    ("Press", &["click", "blip", "tick", "tab", "select", "toggle-on", "toggle-off", "open", "close"]),
    ("Answer", &["confirm", "back", "refuse", "error", "warning", "notice", "message", "buy"]),
    ("Talk", &["letter-low", "letter", "letter-high"]),
    ("Play", &["start", "countdown", "go", "count", "star", "secret", "mystery", "shock"]),
    ("End", &["level-up", "win", "win-big", "lose", "lose-big"]),
];

impl Game for Demo {
    const NAME: &str = "ui";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn settings(settings: &mut Settings) {
        settings.title = "Interface".into();
        settings.theme = Some(&THEME);
        // Here each widget says by itself how it sounds. A game that leaves this out has `click` and `blip` at once.
        settings.ui_sounds = false;
    }

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self {
            world: start.load("sound/ui")?,
            page: 0,
            item: 0,
            level: 0.7,
            music: true,
            coins: 60,
            voice: 1,
            letters: 0,
            won: None,
        })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Hear(name) => self.hear(step, name),
                Command::Page(page) => {
                    self.page = (*page).min(PAGES.len() - 1);
                    self.hear(step, "tab");
                }
                Command::Item(item) => {
                    self.item = (*item).min(ITEMS.len() - 1);
                    self.hear(step, "select");
                }
                Command::Level(level) => {
                    // Once for each tenth, or a slider rattles.
                    if (level * 10.).round() != (self.level * 10.).round() {
                        self.hear(step, "tick");
                    }
                    self.level = level.clamp(0., 1.);
                }
                Command::Music(on) => {
                    self.music = *on;
                    self.hear(step, if *on { "toggle-on" } else { "toggle-off" });
                }
                Command::Buy => {
                    let is_enough = self.coins >= 25;
                    self.coins -= if is_enough { 25 } else { 0 };
                    self.hear(step, if is_enough { "buy" } else { "refuse" });
                }
                Command::Talk(voice) => (self.voice, self.letters) = ((*voice).min(VOICES.len() - 1), 0),
                Command::Win => self.won = Some(0),
            }
        }
        self.talk(step);
        self.count(step);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        ui.anchor(Anchor::TopLeft).width(330).id("menu").panel(|ui| {
            let mut page = self.page;
            if ui.tabs("pages", &mut page, &PAGES) != self.page {
                send.push(Command::Page(page));
            }
            match self.page {
                0 => {
                    for (i, item) in ITEMS.iter().enumerate() {
                        if ui.selectable(item, i == self.item).clicked() {
                            send.push(Command::Item(i));
                        }
                    }
                }
                1 => {
                    ui.label(format!("You have {} coins.", self.coins));
                    if ui.primary().button("Buy a rope for 25").clicked() {
                        send.push(Command::Buy);
                    }
                }
                _ => {
                    let mut level = self.level;
                    if ui.slider("Volume", &mut level, 0.0..=1.).changed() {
                        send.push(Command::Level(level));
                    }
                    let mut music = self.music;
                    if ui.toggle("Music", &mut music).changed() {
                        send.push(Command::Music(music));
                    }
                }
            }
        });
        ui.anchor(Anchor::BottomLeft).width(850).id("talk").panel(|ui| {
            let (who, _, text) = VOICES[self.voice];
            ui.caption(who);
            let shown: String = text.chars().take(self.letters).collect();
            ui.label(if shown.is_empty() { " " } else { &shown });
            ui.row(|ui| {
                for (i, (who, ..)) in VOICES.iter().enumerate() {
                    if ui.selected(i == self.voice).button(who).clicked() {
                        send.push(Command::Talk(i));
                    }
                }
                if ui.primary().button("End of the level").clicked() {
                    send.push(Command::Win);
                }
            });
        });
        ui.anchor(Anchor::Right).width(330).id("sounds").panel(|ui| {
            for (group, names) in SOUNDS {
                ui.caption(group);
                ui.gap(5).wrap().row(|ui| {
                    for name in names {
                        if ui.button(name).clicked() {
                            send.push(Command::Hear((*name).into()));
                        }
                    }
                });
            }
        });
    }

    fn draw(&self, frame: &mut Frame) {
        let Some(ticks) = self.won else { return };
        let (points, stars) = shown(ticks);
        let at = Vec2::new(620., 60.);
        frame.text_centered(&points.to_string(), at, 64., Color::WHITE);
        for i in 0..3 {
            let color = if i < stars { Color::hex(0xf5b942ff) } else { Color::hex(0x10141b99) };
            star(frame, at + Vec2::new(-90. + 90. * i as f32, 118.), 36., color);
        }
    }
}

/// The points and the stars that are seen so many ticks after a level.
fn shown(ticks: u32) -> (u32, u32) {
    (POINTS * ticks.min(COUNTED) / COUNTED, (ticks.saturating_sub(COUNTED) / STAR).min(3))
}

fn star(frame: &mut Frame, middle: Vec2, size: f32, color: Color) {
    use agentengine_game::math::{real, vec2};
    let point = |i: u32| {
        let turn = f64::from(i) * std::f64::consts::PI / 5.;
        let far = f64::from(size) * if i.is_multiple_of(2) { 1. } else { 0.42 };
        middle + vec2(real::sin(turn), -real::cos(turn)) * far
    };
    // From thick lines, as there are no filled shapes with corners.
    for i in 0..10 {
        for part in 0..12 {
            let inner = 1. - f64::from(part) / 12.;
            let (from, to) = (middle + (point(i) - middle) * inner, middle + (point(i + 1) - middle) * inner);
            frame.line(from, to, 4., color);
        }
    }
}

impl Demo {
    fn hear(&mut self, step: &mut Step<Command>, name: &str) {
        step.sound(name, ());
        self.shine(name);
    }

    /// One of the bars shines, so that somebody who cannot hear sees it.
    fn shine(&mut self, name: &str) {
        let bar = name.bytes().map(u32::from).sum::<u32>() % 5 + 1;
        if let Some(bar) = self.world.find(&format!("bar-{bar}")) {
            self.world.insert(bar, Flash::new(Color::WHITE, 14));
        }
    }

    fn talk(&mut self, step: &mut Step<Command>) {
        let (_, sound, text) = VOICES[self.voice];
        if !step.tick.0.is_multiple_of(3) || self.letters >= text.chars().count() {
            return;
        }
        self.letters += 1;
        let is_letter = text.chars().nth(self.letters - 1).is_some_and(char::is_alphabetic);
        if is_letter && self.letters % 2 == 1 {
            step.sound(sound, ()).volume = 0.5;
        }
    }

    fn count(&mut self, step: &mut Step<Command>) {
        let Some(ticks) = self.won else { return };
        self.won = Some(ticks + 1);
        if ticks < COUNTED && ticks % 6 == 0 {
            step.sound("count", ()).pitch = 1. + ticks as f32 / COUNTED as f32;
        }
        let stars = shown(ticks).1;
        if stars < shown(ticks + 1).1 {
            self.hear(step, &format!("star-{}", stars + 1));
        }
        if ticks == COUNTED + 4 * STAR {
            self.hear(step, "win");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widgets_letters_and_points_are_heard() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.step(60);
        // Every second letter, and no space.
        assert!((8..=10).contains(&play.sounds().iter().filter(|sound| **sound == "letter").count()));
        play.send(Command::Page(1)).step(1);
        for _ in 0..3 {
            play.send(Command::Buy).step(1);
        }
        assert_eq!(play.sounds().iter().filter(|sound| **sound == "refuse").count(), 1);
        play.send(Command::Win).step(200);
        for sound in ["tab", "buy", "count", "star-1", "star-2", "star-3", "win"] {
            assert!(play.sounds().contains(&sound), "{sound}");
        }
        for name in SOUNDS.iter().flat_map(|(_, names)| *names) {
            play.send(Command::Hear((*name).into())).step(1);
        }
        play.check()
    }
}
