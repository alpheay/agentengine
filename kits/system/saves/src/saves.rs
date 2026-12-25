//! Saved games as players know them: places with a picture, the name of the level and the time, one place that fills
//! itself at checkpoints, and questions before something is lost. Beside them the progress of a player, which no saved
//! game takes back: open levels, best times and stars.
use agentengine_game::canvas::{Canvas, Image, StyleBox};
use agentengine_game::prelude::*;
use agentengine_game::ui::{Align, Icon, Length, Tone};
use agentengine_game::{Pages, Saved};
use std::collections::BTreeMap;

/// The place that [`Saves::checkpoint`] fills. The others are `1`, `2` and so on.
pub const AUTO: &str = "auto";
/// Under this name the player keeps the [`Progress`].
pub const PROGRESS: &str = "progress";
/// To lose fewer seconds than this is no question.
const LITTLE: f64 = 5.;
/// Seconds for which the sign of a saved game is seen.
const SIGN: f64 = 2.4;
/// The picture of a row, in the units of the interface.
const PICTURE: Vec2 = Vec2::new(128., 72.);

/// What a game knows about its saved games. Keep it in the state, and call [`step`](Self::step) in each tick that counts
/// as played.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Saves {
    /// How many places there are beside the one that fills itself.
    #[reflect(min = 0, max = 30)]
    pub places: u32,
    /// What the page calls the present level.
    pub level: String,
    /// How many seconds this game has been played.
    pub played: f64,
    /// `played` when it was saved the last time.
    pub saved: f64,
    /// Into which place that was.
    pub last: String,
    /// Seconds for which the sign can still be seen.
    pub sign: f64,
    /// The question that is open.
    pub asks: Option<Ask>,
    /// Where the sign stands, and how many pixels farther inside: `[0, 74]` is above the shots of `ui/hud`.
    #[reflect(added)]
    pub place: Anchor,
    #[reflect(added)]
    pub offset: Vec2,
}

impl Default for Saves {
    fn default() -> Self {
        Self {
            places: 4,
            level: String::new(),
            played: 0.,
            saved: 0.,
            last: String::new(),
            sign: 0.,
            asks: None,
            place: Anchor::BottomRight,
            offset: Vec2::ZERO,
        }
    }
}

/// What the page sends. `Save`, `Load` and `Delete` do it at once, with the name of a place. A question comes before.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
pub enum Command {
    Save(String),
    Load(String),
    Delete(String),
    /// Open a question.
    Ask(Ask),
    /// Its two answers.
    Yes,
    No,
}

/// Something would be lost, in the place of this name or with the game that is played now.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
pub enum Ask {
    Overwrite(String),
    Load(String),
    Delete(String),
}

impl Saves {
    /// Counts the time. Call it in each tick in which the player plays, and not while a menu is open.
    pub fn step(&mut self, seconds: f64) {
        self.played += seconds;
        self.sign = (self.sign - seconds).max(0.);
    }

    /// Seconds that would be lost now.
    pub fn unsaved(&self) -> f64 {
        self.played - self.saved
    }

    /// Whether so much would be lost that the player should be asked.
    pub fn is_unsaved(&self) -> bool {
        self.unsaved() > LITTLE
    }

    /// Save by itself, such as at a flag, behind a door or before a hard fight. [`sign`](Self::show) tells the player.
    pub fn checkpoint<C>(&mut self, step: &mut Step<C>) {
        self.save(step, AUTO);
    }

    /// Save into a place, without a question.
    pub fn save<C>(&mut self, step: &mut Step<C>, name: &str) {
        (self.saved, self.sign, self.asks) = (self.played, SIGN, None);
        self.last = name.to_owned();
        step.save_with(name, json!({"level": self.level.clone(), "played": self.played}));
        step.log(json!({"saved": name, "level": self.level.clone()}));
    }

    /// Do what a command says. What comes back shall be loaded now: `step.load(&name)`, or cover the picture first.
    pub fn obey<C>(&mut self, command: &Command, step: &mut Step<C>) -> Option<String> {
        match command {
            Command::Save(name) => self.save(step, name),
            Command::Load(name) => {
                self.asks = None;
                return Some(name.clone());
            }
            Command::Delete(name) => {
                self.asks = None;
                step.delete_save(name);
            }
            Command::Ask(ask) => self.asks = Some(ask.clone()),
            Command::No => self.asks = None,
            Command::Yes => match self.asks.take()? {
                Ask::Overwrite(name) => self.save(step, &name),
                Ask::Delete(name) => step.delete_save(&name),
                Ask::Load(name) => return Some(name),
            },
        }
        None
    }

    /// All places, for the inside of a panel: to load from, or with `saving` to save into.
    pub fn page(&self, ui: &mut Ui, saving: bool) -> Option<Command> {
        self.page_in(ui, saving, &Words::default())
    }

    /// The same with texts of your own.
    pub fn page_in(&self, ui: &mut Ui, saving: bool, words: &Words) -> Option<Command> {
        let all = ui.saved();
        let mut chosen = None;
        if saving {
            // In the order of the places, so that everybody finds theirs again.
            for name in (1..=self.places).map(|place| place.to_string()) {
                let saved = all.iter().find(|saved| saved.name == name);
                chosen = self.row(ui, &name, saved, saving, words).or(chosen);
            }
        } else {
            for saved in &all {
                chosen = self.row(ui, &saved.name, Some(saved), saving, words).or(chosen);
            }
            if all.is_empty() {
                ui.color(Tone::Muted).paragraph(&words.none);
            }
        }
        self.question(ui, words).or(chosen)
    }

    /// One place: a large button with the picture and what is known, and a small one that deletes.
    fn row(&self, ui: &mut Ui, name: &str, saved: Option<&Saved>, saving: bool, words: &Words) -> Option<Command> {
        let mut chosen = None;
        let broken = saved.is_some_and(|saved| !saved.fault.is_empty());
        ui.id(name).gap(6).align(Align::Center).row(|ui| {
            // What is broken can be written over, and be deleted.
            ui.id("choose").width(Length::Grow(1.)).disabled(broken && !saving).padding(8);
            let pressed = ui.clickable(words.place(name), |ui| {
                picture(ui, saved, broken);
                ui.width(Length::Grow(1.)).gap(3).column(|ui| describe(ui, name, saved, words));
            });
            if pressed.clicked() {
                chosen = Some(match (saving, saved.is_some()) {
                    (true, true) => Command::Ask(Ask::Overwrite(name.into())),
                    (true, false) => Command::Save(name.into()),
                    (false, _) if self.is_unsaved() => Command::Ask(Ask::Load(name.into())),
                    (false, _) => Command::Load(name.into()),
                });
            }
            if saved.is_some() && ui.quiet().icon_button(Icon::Trash, &words.delete).clicked() {
                chosen = Some(Command::Ask(Ask::Delete(name.into())));
            }
        });
        chosen
    }

    /// The open question over everything, for a game that has a page of its own.
    pub fn question(&self, ui: &mut Ui, words: &Words) -> Option<Command> {
        let (title, text, yes) = match self.asks.as_ref()? {
            Ask::Overwrite(name) => {
                (&words.overwrite, words.overwritten.replace("{place}", &words.place(name)), &words.save)
            }
            Ask::Delete(name) => (&words.remove, words.removed.replace("{place}", &words.place(name)), &words.delete),
            Ask::Load(_) => (&words.leave, words.lost.replace("{time}", &words.lasts(self.unsaved())), &words.load),
        };
        ask(ui, title, &text, yes, &words.no).map(|yes| if yes { Command::Yes } else { Command::No })
    }

    /// The small sign in the corner that something was saved. Call it in `ui`, also when nothing was.
    pub fn show(&self, ui: &mut Ui) {
        if self.sign > 0. {
            self.show_in(ui, &Words::default());
        }
    }

    /// The same with texts of your own.
    pub fn show_in(&self, ui: &mut Ui, words: &Words) {
        if self.sign <= 0. {
            return;
        }
        let age = SIGN - self.sign;
        let seen = smooth(age / 0.25).min(smooth(self.sign / 0.5));
        if self.offset != Vec2::ZERO {
            ui.offset(self.offset.x, self.offset.y);
        }
        ui.anchor(self.place).id("saved-sign").hud(|ui| {
            ui.gap(8).align(Align::Center).background(Color::hex(0x0d1118ff).with_alpha(0.72 * seen)).radius(19);
            ui.padding_xy(12, 7).row(|ui| {
                ui.id("mark").canvas(22., 22., |canvas, size| mark(canvas, size, age, seen));
                ui.color(Color::WHITE.with_alpha(seen)).text_size(15).label(&words.saved);
            });
        });
    }
}

/// A ring that closes, and then a tick in it.
fn mark(canvas: &mut Canvas, size: Vec2, age: f64, seen: f64) {
    let (middle, ink) = (size * 0.5, Color::hex(0x8fe3a8ff).with_alpha(seen));
    let round = smooth(age / 0.6);
    const PARTS: usize = 32;
    let rim: Vec<Vec2> = (0..=PARTS)
        .map(|i| middle + Vec2::from_angle((i as f64 / PARTS as f64 * round - 0.25) * std::f64::consts::TAU) * 9.)
        .collect();
    canvas.draw_polyline(&rim, ink, 2.2, true);
    let tick = smooth((age - 0.45) / 0.25);
    if tick > 0. {
        let points = [Vec2::new(-4., 0.4), Vec2::new(-1.2, 3.2), Vec2::new(4.2, -2.8)].map(|at| middle + at * tick);
        canvas.draw_polyline(&points, ink, 2.2, true);
    }
}

/// Letters, quieter letters and marks on this ground. Those of a theme are for its panels, but its buttons can be dark on
/// a light one, and so can the page behind them.
pub fn inks(theme: &Theme, ground: Color) -> [Color; 3] {
    let colors = &theme.colors;
    if (light(colors.text) - light(ground)).abs() > 0.45 {
        let near = (light(colors.muted) - light(ground)).abs() < 0.5;
        return [colors.text, if near { colors.text.with_alpha(0.86) } else { colors.muted }, colors.accent];
    }
    let paper = if light(ground) > 0.6 { Color::hex(0x14181fff) } else { Color::WHITE };
    [paper, paper.with_alpha(0.8), if light(ground) > 0.6 { paper } else { Color::hex(0xffd766ff) }]
}
/// How bright a colour is to the eye, from 0 to 1.
pub fn light(color: Color) -> f32 {
    color.r * 0.3 + color.g * 0.6 + color.b * 0.1
}

/// From 0 to 1, slow at both ends.
fn smooth(part: f64) -> f64 {
    let part = part.clamp(0., 1.);
    part * part * (3. - 2. * part)
}

fn picture(ui: &mut Ui, saved: Option<&Saved>, broken: bool) {
    if let Some(saved) = saved.filter(|saved| !saved.picture.is_empty() && !broken) {
        ui.width(PICTURE.x).height(PICTURE.y).image(&Image::new(saved.picture.as_str(), 384, 216));
        return;
    }
    let (ground, ink) =
        (ui.theme().colors.sunken, if broken { ui.theme().colors.bad } else { ui.theme().colors.muted });
    let icon = match (saved, broken) {
        (_, true) => Icon::Warning,
        (Some(_), _) => Icon::Save,
        (None, _) => Icon::Plus,
    };
    ui.id("picture").canvas(PICTURE.x, PICTURE.y, |canvas, size| {
        let style = StyleBox { fill: ground, radius: [6.; 4], ..StyleBox::default() };
        canvas.draw_style_box(&style, Rect2::new(Vec2::ZERO, size));
        icon.draw(canvas, Rect2::new(size * 0.5 - Vec2::splat(14.), Vec2::splat(28.)), ink);
    });
}

fn describe(ui: &mut Ui, name: &str, saved: Option<&Saved>, words: &Words) {
    let place = words.place(name);
    let [ink, soft, _] = inks(ui.theme(), ui.theme().colors.raised);
    let Some(saved) = saved else {
        ui.color(soft).label(format!("{place}: {}", words.empty));
        return;
    };
    if !saved.fault.is_empty() {
        ui.color(ink).strong().label(&words.damaged);
        ui.color(soft).caption(&place);
        return;
    }
    let level = saved.about["level"].as_str().filter(|level| !level.is_empty()).unwrap_or(&place);
    let size = ui.theme().text.large - 1.;
    ui.color(ink).strong().text_size(size).label(level);
    let when = if saved.when > 0. { words.ago(saved.ago) } else { String::new() };
    ui.color(soft).caption(if when.is_empty() { place.clone() } else { format!("{place} · {when}") });
    if let Some(played) = saved.about["played"].as_f64().filter(|played| *played >= 1.) {
        ui.color(soft).caption(words.played.replace("{time}", &words.lasts(played)));
    }
}

/// The saved game with which a player goes on: the newest that can be loaded.
pub fn newest(ui: &mut Ui) -> Option<Saved> {
    ui.saved().into_iter().find(|saved| saved.fault.is_empty())
}

/// A question over everything. The focus is on the answer that loses nothing, and Escape gives it too. `None` as long as
/// the player thinks.
pub fn ask(ui: &mut Ui, title: &str, text: &str, yes: &str, no: &str) -> Option<bool> {
    let (mut open, mut answer) = (true, None);
    ui.id("question").modal(title, &mut open, |ui| {
        ui.max_width(420).paragraph(text);
        ui.space(6);
        ui.gap(10).row(|ui| {
            ui.id("no").width(Length::Grow(1.)).autofocus();
            if ui.button(no).clicked() {
                answer = Some(false);
            }
            ui.id("yes").width(Length::Grow(1.)).danger();
            if ui.button(yes).clicked() {
                answer = Some(true);
            }
        });
    });
    answer.or((!open).then_some(false))
}

/// The texts of the page. `{n}`, `{time}` and `{place}` are filled in.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Words {
    pub auto: String,
    pub place: String,
    pub empty: String,
    /// There is no saved game at all.
    pub none: String,
    pub damaged: String,
    pub played: String,
    /// On the sign.
    pub saved: String,
    pub save: String,
    pub load: String,
    pub delete: String,
    pub no: String,
    /// The three questions, and what they mean.
    pub overwrite: String,
    pub overwritten: String,
    pub remove: String,
    pub removed: String,
    pub leave: String,
    pub lost: String,
    /// How long ago.
    pub now: String,
    pub minute: String,
    pub minutes: String,
    pub hour: String,
    pub hours: String,
    pub day: String,
    pub days: String,
    /// How long: a second, below a minute, below an hour, and above. `{h}` are the hours.
    pub one: String,
    pub short: String,
    pub middle: String,
    pub long: String,
}

impl Default for Words {
    fn default() -> Self {
        let own = String::from;
        Self {
            auto: own("Autosave"),
            place: own("Place {n}"),
            empty: own("empty"),
            none: own("There is no saved game yet."),
            damaged: own("This saved game cannot be loaded"),
            played: own("{time} played"),
            saved: own("Saved"),
            save: own("Save"),
            load: own("Load"),
            delete: own("Delete"),
            no: own("Cancel"),
            overwrite: own("Save over it?"),
            overwritten: own("The game in {place} will be gone."),
            remove: own("Delete it?"),
            removed: own("The game in {place} will be gone for good."),
            leave: own("Load this game?"),
            lost: own("The last {time} are not saved and will be lost."),
            now: own("just now"),
            minute: own("a minute ago"),
            minutes: own("{n} minutes ago"),
            hour: own("an hour ago"),
            hours: own("{n} hours ago"),
            day: own("yesterday"),
            days: own("{n} days ago"),
            one: "1 second".into(),
            short: own("{n} seconds"),
            middle: own("{n} min"),
            long: own("{h} h {n} min"),
        }
    }
}

impl Words {
    /// What a place is called.
    pub fn place(&self, name: &str) -> String {
        match name {
            AUTO => self.auto.clone(),
            _ if name.parse::<u32>().is_ok() => self.place.replace("{n}", name),
            // A name that the game itself has given.
            _ => name.to_owned(),
        }
    }
    /// `12 minutes ago`.
    pub fn ago(&self, seconds: f64) -> String {
        let minutes = (seconds / 60.).round() as u64;
        let (one, many, count) = match minutes {
            0 => return self.now.clone(),
            1..60 => (&self.minute, &self.minutes, minutes),
            60..1440 => (&self.hour, &self.hours, (minutes + 30) / 60),
            _ => (&self.day, &self.days, (minutes + 720) / 1440),
        };
        if count == 1 { one.clone() } else { many.replace("{n}", &count.to_string()) }
    }
    /// `1 h 12 min`.
    pub fn lasts(&self, seconds: f64) -> String {
        let whole = seconds.max(0.) as u64;
        let (minutes, hours) = (whole / 60, whole / 3600);
        match whole {
            1 => self.one.clone(),
            0..60 => self.short.replace("{n}", &whole.to_string()),
            60..3600 => self.middle.replace("{n}", &minutes.to_string()),
            _ => self.long.replace("{h}", &hours.to_string()).replace("{n}", &(minutes % 60).to_string()),
        }
    }
}

/// What a player has reached for good, by the name of the level. It lies in the small file of the player, so an old saved
/// game closes no level: `step.kept::<Progress>(PROGRESS)`, and in the interface [`Progress::of`].
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Progress {
    pub levels: BTreeMap<String, Reached>,
}

/// The best of one level.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Reached {
    /// The player may choose it.
    pub open: bool,
    /// How often it was won.
    pub won: u32,
    /// The shortest time, in seconds.
    pub seconds: Option<f64>,
    pub score: Option<f64>,
    pub stars: u32,
}

/// What was better than ever before, for a sign beside it. Nothing is, the first time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(default)]
pub struct Record {
    pub seconds: bool,
    pub score: bool,
    pub stars: bool,
}

impl Progress {
    /// For a page: `Progress::of(ui)`.
    pub fn of(ui: &mut Ui) -> Self {
        ui.kept(PROGRESS).unwrap_or_default()
    }
    pub fn is_open(&self, level: &str) -> bool {
        self.levels.get(level).is_some_and(|reached| reached.open)
    }
    pub fn is_won(&self, level: &str) -> bool {
        self.levels.get(level).is_some_and(|reached| reached.won > 0)
    }
    pub fn stars(&self) -> u32 {
        self.levels.values().map(|reached| reached.stars).sum()
    }
}

/// The player may choose this level from now on.
pub fn open<C>(step: &mut Step<C>, level: &str) {
    let mut all: Progress = step.kept(PROGRESS).unwrap_or_default();
    let reached = all.levels.entry(level.to_owned()).or_default();
    if !reached.open {
        reached.open = true;
        step.keep(PROGRESS, all);
    }
}

/// The player has won a level like this. Only what is better than before is kept, and told.
pub fn won<C>(step: &mut Step<C>, level: &str, now: &Reached) -> Record {
    let mut all: Progress = step.kept(PROGRESS).unwrap_or_default();
    let best = all.levels.entry(level.to_owned()).or_default();
    let better = |old: Option<f64>, new: Option<f64>, less: bool| match (old, new) {
        (Some(old), Some(new)) => {
            (if less { new < old } else { new > old }, Some(if less { old.min(new) } else { old.max(new) }))
        }
        (old, new) => (false, new.or(old)),
    };
    let mut record = Record { stars: best.won > 0 && now.stars > best.stars, ..Record::default() };
    (record.seconds, best.seconds) = better(best.seconds, now.seconds, true);
    (record.score, best.score) = better(best.score, now.score, false);
    best.stars = best.stars.max(now.stars);
    best.open = true;
    best.won += 1;
    step.keep(PROGRESS, all);
    record
}
