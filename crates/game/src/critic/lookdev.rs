//! Whether a game looks as somebody wants it: a picture of it is measured against the limits in `assets/lookdev.toml`.
//!
//! What can be counted is counted here, and what a light would have to be is tried out. Whether it is beautiful is for
//! whoever looks at the sheet with the stills beside the game.
mod colors;
mod measure;
mod sheet;
mod solve;
#[cfg(test)]
mod tests;

use super::eye::{belongs, player};
use super::kind;
use crate::base::Base;
use crate::dye::Seen;
use crate::game::Game;
use crate::host::{Host, known};
use crate::picture::{Asked, Measured, Pixels, Shot};
use agentengine_core::table::{self, Problems};
use agentengine_core::{Fault, Result};
use agentengine_reflect::{Reader, Reflect, Value, closest, json};
use agentengine_world::{Entity, World};
use colors::Fit;
use measure::{Edge, Tones};
use std::collections::BTreeMap;
use std::fmt::{self, Display, Formatter};
use std::path::Path;

pub const FILE: &str = "assets/lookdev.toml";
/// What is played when nobody says anything else. Everything has fallen to its place by then.
const SCRIPT: &str = "step 60";
/// Rows of the picture that is measured. More cost only time.
const HIGH: u32 = 720;
/// With less difference than this somebody is hard to see, also when no file says so.
const FAINT: f64 = 0.1;
const NO_PALETTE: &str = "there is no palette, so everything would be another color";
/// Lines about what fails, so that an answer is never longer than 20.
const MOST: usize = 10;

/// How a game shall look, in numbers. Whatever is not written has no limit. Shares are parts of the picture without the
/// interface: 0.1 is a tenth.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Limits {
    /// Pictures that show how it shall look, as paths from the folder of the game. They are put beside the game for you.
    /// Below `assets` players would get them too.
    pub stills: Vec<String>,
    /// What is played before the picture is taken, as in `agentengine do`, or a file of the game with it, such as
    /// `tests/look.play`. `start --scene cave --seed 5` can stand first, and without it the game begins as always.
    /// Without a script 60 ticks pass.
    pub script: String,
    /// The least and the most mean brightness. 0 is black, 1 is white.
    pub brightness: Option<[f64; 2]>,
    /// The largest share that is only black, where nothing can be seen any more.
    pub clipped_dark: Option<f64>,
    /// The largest share that is only white.
    pub clipped_bright: Option<f64>,
    /// How many times as much light the bright places have as those in shadow, at least and at most. 2 is soft, 4 is
    /// usual, 8 and more is dramatic. A flat game has none.
    pub key_to_fill: Option<[f64; 2]>,
    /// How different the player is from what is behind, at least, along three quarters of the outline. 0.1 can just be
    /// seen, 0.2 is clear, 1 is black on white. 0 has no limit, for whoever sees with the eyes of the player.
    pub contrast: Option<f64>,
    /// The least and the largest share of each color, by its name or as `"#rrggbb"`. It counts in more or less light too.
    pub palette: BTreeMap<String, [f64; 2]>,
    /// The largest share of colors that are not in the palette. Black, grey and white are always allowed.
    pub others: Option<f64>,
    /// The same for one scene: `[scenes.cave]`. What stands there counts in place of what is above.
    pub scenes: BTreeMap<String, Limits>,
}

/// An example for `describe lookdev`.
pub const EXAMPLE: &str = "\
How the game shall look, in numbers: `assets/lookdev.toml`. `agentengine critic --look` measures it, says which light
would do, and puts the stills beside the game. `--from PICTURE.png` writes a first file from a picture that looks right.

    stills = [\"stills/cave.png\"]                          # From the folder of the game.
    script = \"start --scene cave; step 60\"                # What is played before it is measured.
    brightness = [0.25, 0.4]                              # Mean, from 0 to 1.
    clipped_dark = 0.05                                   # At most, as a part of the picture.
    clipped_bright = 0.01
    key_to_fill = [3, 8]                                  # Light against shadow. `sky.ambient` softens it.
    contrast = 0.12                                       # The player against what is behind, along the outline.
    others = 0.1                                          # Colors that are not in the palette.
    [palette]                                             # Least and largest part, in any light.
    teal = [0.3, 0.6]
    sand = [0.1, 0.3]
    red = [0.002, 0.03]                                   # An accent.
    [scenes.boss]                                         # In place of those above, in this scene.
    brightness = [0.15, 0.3]
";

/// The names that a palette can have, for `describe lookdev`.
pub fn names() -> String {
    colors::names().collect::<Vec<_>>().join(", ")
}

/// One limit, and what the game has.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    /// Its name in the file: `brightness`, `palette.teal`.
    pub limit: String,
    pub good: bool,
    /// `None` when it cannot be measured, and then `what` says why.
    pub value: Option<f64>,
    pub least: Option<f64>,
    pub most: Option<f64>,
    /// What is wrong, in some words. Empty when nothing is.
    pub what: String,
    /// What to change. Empty when nothing is wrong.
    pub fix: String,
}

/// Another value for a field of the light. It was tried out: with all of them together the picture was measured again.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// `sky.exposure` or `sky.ambient`.
    pub field: String,
    pub now: f64,
    pub value: f64,
    /// The file and the line of it.
    pub place: String,
}

/// How a game looks against the limits in `assets/lookdev.toml`: what [`Play::lookdev`](crate::Play::lookdev) and
/// `agentengine critic --look` find. It prints as a short report.
///
/// ```no_run
/// # use agentengine_game::prelude::*;
/// # fn test<G: Game>() -> Result<()> {
/// let mut play = Play::<G>::scene(1, "cave")?;
/// play.step(60);
/// play.lookdev()?.check()?; // A fault with all that is not as it shall be.
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lookdev {
    /// Empty when the game has none.
    pub scene: String,
    pub tick: u64,
    pub checks: Vec<Check>,
    /// Another light, if one was found with which more is right.
    pub changes: Vec<Change>,
    /// What was measured with `changes`.
    pub tried: Vec<Check>,
    /// What the stills have: brightness, black and white, and then each color of the palette.
    stills: Vec<Still>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Still {
    name: String,
    tones: Tones,
    shares: Vec<(String, f64)>,
}

/// Whose a place in the picture is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Whose {
    One(Entity),
    /// Something is there, but it has bent so far that nobody can tell what: grass in the wind.
    Unknown,
    Nobody,
}

/// Everything that is measured in one picture of the game.
struct Look {
    picture: Pixels,
    tones: Tones,
    /// The colors in small squares, and whose each is.
    cells: Vec<(Seen, Whose)>,
    names: BTreeMap<Entity, String>,
    is_flat: bool,
    ratio: Option<f64>,
    player: Option<String>,
    edges: Vec<(Edge, Whose)>,
}

/// The limits of the game. `None` without a file, and all that is wrong with it at once.
pub(crate) fn read<G: Game>(base: &Base) -> Option<Result<Limits, Vec<Fault>>> {
    let text = match std::fs::read_to_string(base.folder.join(FILE)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => return Some(Err(vec![Fault::new(e.to_string()).at(FILE, 0)])),
    };
    let made = crate::tuning::read::<Limits>(FILE, &text);
    // A field that nobody knows does not hide what is wrong with the others.
    let rest = || Limits::from_value(&table::parse::<Value>(FILE, &text).ok()?, &mut Reader::strict());
    let mut problems = Problems::default();
    if let Some(limits) = made.as_ref().ok().cloned().or_else(rest) {
        if limits == Limits::default() && made.is_ok() {
            problems.at("", "it says nothing yet", "`agentengine describe lookdev` shows what can stand here");
        }
        limits.look(base, "", &mut problems);
        let scenes = base.names::<G>();
        for (name, own) in &limits.scenes {
            let at = format!("scenes.{name}");
            if !scenes.contains(name) {
                let fix = closest(name, scenes.iter().map(String::as_str));
                problems.at(&at, format!("there is no scene `{name}`"), fix);
            }
            if !own.scenes.is_empty() {
                problems.at(format!("{at}.scenes"), "a scene has no scenes", "write them all at the top");
            }
            own.look(base, &format!("{at}."), &mut problems);
            if own.others.is_some() && limits.of(name).palette.is_empty() {
                problems.at(format!("{at}.others"), NO_PALETTE, "add `[palette]`");
            }
        }
        // Those at the top count in every scene that has none of its own.
        let bare = scenes.iter().find(|name| limits.of(name).palette.is_empty());
        if limits.others.is_some() && limits.palette.is_empty() && (scenes.is_empty() || bare.is_some()) {
            let fix = match bare.filter(|_| limits.scenes.values().any(|own| !own.palette.is_empty())) {
                Some(scene) => format!("add `[palette]`, for `{scene}` has none, or write `others` where one is"),
                None => "add `[palette]`".into(),
            };
            problems.at("others", NO_PALETTE, fix);
        }
    }
    let mut faults = problems.faults(FILE, &text);
    Some(match made {
        Ok(limits) if faults.is_empty() => Ok(limits),
        made => {
            faults.extend(made.err().unwrap_or_default());
            faults.sort_by_key(|fault| fault.line);
            Err(faults)
        }
    })
}

/// What is wrong in the file, for `agentengine check`.
pub(crate) fn mistakes<G: Game>(base: &Base) -> Vec<Fault> {
    read::<G>(base).and_then(Result::err).unwrap_or_default()
}

/// Pictures in the same folder, for whoever has mistyped one.
fn beside(folder: &Path, file: &str) -> Vec<String> {
    let below = file.rsplit_once('/').map_or("", |(below, _)| below);
    let all = std::fs::read_dir(folder.join(below)).into_iter().flatten().flatten();
    let name = |item: std::fs::DirEntry| item.file_name().to_string_lossy().into_owned();
    all.map(name).map(|name| if below.is_empty() { name } else { format!("{below}/{name}") }).collect()
}

impl Limits {
    fn look(&self, base: &Base, at: &str, problems: &mut Problems) {
        for (i, still) in self.stills.iter().enumerate() {
            if !base.folder.join(still).is_file() {
                let near = beside(&base.folder, still);
                let fix = closest(still, near.iter().map(String::as_str));
                let fix = if fix.is_empty() { "give its path from the folder of the game".into() } else { fix };
                problems.at(format!("{at}stills.{i}"), format!("there is no picture `{still}`"), fix);
            }
        }
        let mut pair = |key: String, value: [f64; 2], [low, high]: [f64; 2]| {
            let [least, most] = value;
            if !(low..=high).contains(&least) || !(low..=high).contains(&most) {
                problems.at(key, format!("{value:?} is out of range"), format!("use numbers from {low} to {high}"));
            } else if least > most {
                problems.at(key, format!("{least} is more than {most}"), "write the least first");
            }
        };
        self.brightness.into_iter().for_each(|value| pair(format!("{at}brightness"), value, [0., 1.]));
        self.key_to_fill.into_iter().for_each(|value| pair(format!("{at}key_to_fill"), value, [1., 1000.]));
        for (name, value) in &self.palette {
            pair(format!("{at}palette.{name}"), *value, [0., 1.]);
        }
        let single = [
            ("clipped_dark", self.clipped_dark),
            ("clipped_bright", self.clipped_bright),
            ("contrast", self.contrast),
            ("others", self.others),
        ];
        for (key, value) in single.into_iter().filter_map(|(key, value)| Some((key, value?))) {
            problems.range(format!("{at}{key}"), value, 0. ..=1.);
        }
        for name in self.palette.keys().filter(|name| colors::parse(name).is_none()) {
            let fix = closest(name, colors::names());
            problems.at(
                format!("{at}palette.{name}"),
                format!("no color is called `{name}`"),
                format!("{fix}{} write it as \"#rrggbb\"", if fix.is_empty() { "" } else { " Or" }).trim_start(),
            );
        }
        let least: f64 = self.palette.values().map(|share| share[0]).sum();
        if least > 1. {
            problems.at(format!("{at}palette"), format!("the least shares are {} together", short(least)), "1 is all");
        }
    }

    /// Those that count in a scene.
    fn of(&self, scene: &str) -> Self {
        let mut all = Self { scenes: BTreeMap::new(), ..self.clone() };
        if let Some(own) = self.scenes.get(scene) {
            let own = own.clone();
            all.brightness = own.brightness.or(all.brightness);
            all.clipped_dark = own.clipped_dark.or(all.clipped_dark);
            all.clipped_bright = own.clipped_bright.or(all.clipped_bright);
            all.key_to_fill = own.key_to_fill.or(all.key_to_fill);
            all.contrast = own.contrast.or(all.contrast);
            all.others = own.others.or(all.others);
            if !own.stills.is_empty() {
                all.stills = own.stills;
            }
            if !own.script.is_empty() {
                all.script = own.script;
            }
            if !own.palette.is_empty() {
                all.palette = own.palette;
            }
        }
        all.contrast = all.contrast.filter(|least| *least > 0.);
        all
    }

    fn palette(&self) -> Vec<Seen> {
        self.palette.keys().filter_map(|name| colors::parse(name)).collect()
    }
}

/// With as many digits as somebody needs who compares it.
fn short(value: f64) -> String {
    let digits = if value.abs() >= 10. { 1 } else { 3 - usize::from(value.abs() >= 1.) };
    trimmed(format!("{value:.digits$}"))
}
fn trimmed(text: String) -> String {
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_owned() } else { text }
}

impl Check {
    fn new(limit: impl Into<String>, value: Option<f64>, [least, most]: [Option<f64>; 2]) -> Self {
        let is_good = |value: f64| least.is_none_or(|least| value >= least) && most.is_none_or(|most| value <= most);
        let good = value.is_some_and(is_good);
        Self { limit: limit.into(), good, value, least, most, what: String::new(), fix: String::new() }
    }
    fn is_low(&self) -> bool {
        self.value.zip(self.least).is_some_and(|(value, least)| value < least)
    }
    /// Never as if it were good when it is not: 0.2996 is no 0.3.
    fn number(&self) -> String {
        let Some(value) = self.value else { return "cannot be measured".into() };
        let text = short(value);
        let same = Self::new("", text.parse().ok(), [self.least, self.most]).good == self.good;
        if same { text } else { trimmed(format!("{value:.6}")) }
    }
    fn wanted(&self) -> String {
        match (self.least, self.most) {
            (Some(least), Some(most)) => format!("{} to {}", short(least), short(most)),
            (Some(least), None) => format!("at least {}", short(least)),
            (None, most) => format!("at most {}", short(most.unwrap_or(1.))),
        }
    }
    fn to_value(&self) -> Value {
        let mut value =
            json!({"limit": self.limit, "good": self.good, "value": self.value.map(|v| crate::inspect::round(v, 5))});
        for (key, limit) in [("least", self.least), ("most", self.most)] {
            if let Some(limit) = limit {
                value[key] = limit.into();
            }
        }
        for (key, text) in [("what", &self.what), ("fix", &self.fix)] {
            if !text.is_empty() {
                value[key] = text.as_str().into();
            }
        }
        value
    }
    /// Whether the light can help.
    fn is_light(&self) -> bool {
        self.value.is_some()
            && ["brightness", "clipped_dark", "clipped_bright", "key_to_fill"].contains(&self.limit.as_str())
    }
}

/// The largest first, with their parts of the whole.
fn largest<K: Ord + Clone>(all: impl IntoIterator<Item = K>, whole: usize) -> Vec<(K, f64)> {
    let mut counts: BTreeMap<K, usize> = BTreeMap::new();
    all.into_iter().for_each(|one| *counts.entry(one).or_default() += 1);
    let mut list: Vec<(K, f64)> =
        counts.into_iter().map(|(one, count)| (one, count as f64 / whole.max(1) as f64)).collect();
    list.sort_by(|a, b| b.1.total_cmp(&a.1));
    list
}

fn called(color: Seen) -> String {
    format!("{} {}", colors::name(color), colors::code(color))
}

fn mean(colors: impl Iterator<Item = Seen>) -> Seen {
    let (mut sum, mut count) = ([0.; 3], 0.);
    for color in colors {
        (0..3).for_each(|i| sum[i] += color[i]);
        count += 1.;
    }
    sum.map(|v| v / f64::max(count, 1.))
}

impl Look {
    fn name(&self, whose: Whose) -> String {
        match whose {
            Whose::One(entity) => format!("`{}`", self.names.get(&entity).map_or("?", String::as_str)),
            Whose::Unknown => "something that sways".into(),
            Whose::Nobody if self.is_flat => "the background".into(),
            Whose::Nobody => "the sky".into(),
        }
    }

    /// Everything that the limits ask for, in the order of the file.
    fn judge(&self, limits: &Limits) -> Vec<Check> {
        let mut all = Vec::new();
        let Tones { brightness, dark, bright } = self.tones;
        if let Some([least, most]) = limits.brightness {
            let mut check = Check::new("brightness", Some(brightness), [Some(least), Some(most)]);
            check.what = if check.is_low() { "too dark" } else { "too bright" }.into();
            all.push(check);
        }
        for (limit, value, most, what) in [
            ("clipped_dark", dark, limits.clipped_dark, "only black"),
            ("clipped_bright", bright, limits.clipped_bright, "only white"),
        ] {
            let check = most.map(|most| Check::new(limit, Some(value), [None, Some(most)]));
            all.extend(check.map(|check| Check { what: what.into(), ..check }));
        }
        if let Some([least, most]) = limits.key_to_fill {
            let mut check = Check::new("key_to_fill", self.ratio, [Some(least), Some(most)]);
            check.what = match self.ratio {
                None if self.is_flat => "a flat game has no light on surfaces",
                None => "hardly anything in the picture takes light",
                _ if check.is_low() => "the light is flat",
                _ => "the shadows are deep",
            }
            .into();
            check.fix = "leave `key_to_fill` out".into();
            all.push(check);
        }
        all.extend(limits.contrast.map(|least| self.stands_out(least)));
        self.colors(limits, &mut all);
        for check in all.iter_mut().filter(|check| check.good) {
            (check.what, check.fix) = (String::new(), String::new());
        }
        all
    }

    fn stands_out(&self, least: f64) -> Check {
        let edges: Vec<Edge> = self.edges.iter().map(|(edge, _)| *edge).collect();
        let mut check = Check::new("contrast", measure::contrast(&edges), [Some(least), None]);
        let Some(who) = &self.player else {
            check.what = "nobody knows who the player is".into();
            check.fix = "let the camera follow them, or call them `player`".into();
            return check;
        };
        if check.value.is_none() {
            check.what = format!("`{who}` is not in the picture, or very small");
            check.fix = "let the script begin when they are there, or write `contrast = 0`".into();
            return check;
        }
        let weak: Vec<&(Edge, Whose)> = self.edges.iter().filter(|(edge, _)| edge.contrast() < least).collect();
        let behind = largest(weak.iter().map(|(_, entity)| self.name(*entity)), weak.len());
        let part = weak.len() * 100 / edges.len().max(1);
        let most = behind.first().map_or("", |(name, _)| name);
        check.what = format!("{part} % of the outline of `{who}` is lost, most of it before {most}");
        let (inside, outside) =
            (mean(weak.iter().map(|(edge, _)| edge.inside)), mean(weak.iter().map(|(edge, _)| edge.outside)));
        // To where there is more room.
        let darker = if inside[0] < outside[0] { outside[0] > 0.35 } else { inside[0] > 0.75 };
        check.fix = format!(
            "make `{who}` {} there: it is {} before {}. Or change what is behind, or put a light behind them",
            if darker { "darker" } else { "lighter" },
            called(inside),
            called(outside),
        );
        check
    }

    /// The palette: which colors are missing, which are too many, and what is none of them.
    fn colors(&self, limits: &Limits, all: &mut Vec<Check>) {
        if limits.palette.is_empty() {
            return;
        }
        let palette = limits.palette();
        let whole = self.cells.len();
        let mut own: Vec<Vec<Whose>> = vec![Vec::new(); palette.len()];
        let mut others: Vec<(Seen, Whose)> = Vec::new();
        for (color, entity) in &self.cells {
            match colors::fit(&palette, *color) {
                Fit::Own(i) => own[i].push(*entity),
                Fit::Other => others.push((*color, *entity)),
                Fit::Plain => {}
            }
        }
        let who = |all: &[Whose]| {
            let all = largest(all.iter().map(|entity| self.name(*entity)), whole).into_iter().take(2);
            all.map(|(name, share)| format!("{name} {}", short(share))).collect::<Vec<_>>().join(", ")
        };
        // Whose colors are none of the palette, with the one that each has most of.
        let strangers = largest(others.iter().map(|(_, entity)| self.name(*entity)), whole);
        let strangers = strangers.into_iter().take(3).map(|(name, share)| {
            let of = others.iter().filter(|(_, entity)| self.name(*entity) == name).map(|(color, _)| *color);
            let of: Vec<Seen> = of.collect();
            let first = largest(of.iter().map(|color| colors::name(*color)), of.len()).first().map(|(name, _)| *name);
            let color = mean(of.iter().filter(|color| Some(colors::name(**color)) == first).copied());
            format!("{name} {} ({})", short(share), called(color))
        });
        let strangers = strangers.collect::<Vec<_>>().join(", ");
        for ((name, [least, most]), own) in limits.palette.iter().zip(&own) {
            let value = own.len() as f64 / whole.max(1) as f64;
            let mut check = Check::new(format!("palette.{name}"), Some(value), [Some(*least), Some(*most)]);
            let color = match colors::parse(name).filter(|_| name.starts_with('#')) {
                Some(color) => format!("{} {name}", colors::name(color)),
                None => name.clone(),
            };
            if check.is_low() {
                check.what = format!("{} {color}", if value < least * 0.1 { "no" } else { "too little" });
                check.fix = match strangers.is_empty() {
                    true => format!("give {color} to something larger"),
                    false => format!("give {color} to something that has no color of the palette: {strangers}"),
                };
            } else {
                check.what = format!("too much {color}: {}", who(own));
                check.fix = "give some of it another color of the palette, or show less of it".into();
            }
            all.push(check);
        }
        if let Some(most) = limits.others {
            let value = others.len() as f64 / whole.max(1) as f64;
            let mut check = Check::new("others", Some(value), [None, Some(most)]);
            check.what = format!("not in the palette: {strangers}");
            check.fix = "give them colors of the palette, or add theirs to it".into();
            all.push(check);
        }
    }
}

impl Lookdev {
    /// Whether every limit is kept.
    pub fn is_good(&self) -> bool {
        self.checks.iter().all(|check| check.good)
    }
    /// A fault that tells all that is not as it shall be, for a test.
    pub fn check(&self) -> Result<()> {
        let fix = "`agentengine critic --look` shows it beside the stills";
        if self.is_good() { Ok(()) } else { Err(Fault::new(self.to_string().trim_end()).fix(fix)) }
    }
    /// All of it as JSON, as `agentengine critic --look --json` prints it.
    pub fn to_value(&self) -> Value {
        let round = |value: f64| crate::inspect::round(value, 4);
        let checks = |all: &[Check]| all.iter().map(Check::to_value).collect::<Vec<_>>();
        let changes = self.changes.iter().map(
            |change| json!({"field": change.field, "now": round(change.now), "value": round(change.value), "place": change.place}),
        );
        let still = |still: &Still| {
            let colors: agentengine_reflect::Map<String, Value> =
                still.shares.iter().map(|(name, share)| (name.clone(), round(*share).into())).collect();
            let Tones { brightness, dark, bright } = still.tones;
            json!({"file": still.name, "brightness": round(brightness), "clipped_dark": round(dark), "clipped_bright": round(bright), "palette": colors})
        };
        json!({
            "good": self.is_good(),
            "scene": self.scene,
            "tick": self.tick,
            "checks": checks(&self.checks),
            "changes": changes.collect::<Vec<_>>(),
            "tried": checks(&self.tried),
            "stills": self.stills.iter().map(still).collect::<Vec<_>>(),
        })
    }
}

impl Display for Lookdev {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let (bad, good): (Vec<&Check>, Vec<&Check>) = self.checks.iter().partition(|check| !check.good);
        let scene = if self.scene.is_empty() { String::new() } else { format!("`{}` at ", self.scene) };
        let place = format!("{scene}tick {}", self.tick);
        if bad.is_empty() {
            return match good.len() {
                0 => writeln!(f, "{place}: {FILE} has no limits, so only the stills tell something"),
                count => writeln!(f, "ok: {place} is within all {count} limits of {FILE}"),
            };
        }
        writeln!(f, "{place}: {} of {} limits of {FILE} are broken", bad.len(), self.checks.len())?;
        let mut fixes: Vec<&str> = Vec::new();
        for (i, check) in bad.iter().enumerate().take(MOST) {
            writeln!(f, "FAIL {} {}, wanted {}: {}", check.limit, check.number(), check.wanted(), check.what)?;
            // Those of the light have one answer together, and it comes after the last of them.
            let again = bad.get(i + 1).is_some_and(|next| next.fix == check.fix);
            if !again && !check.fix.is_empty() && !fixes.contains(&check.fix.as_str()) && fixes.len() < 5 {
                writeln!(f, "     fix: {}", check.fix)?;
                fixes.push(&check.fix);
            }
        }
        if bad.len() > MOST {
            writeln!(f, "and {} more, see --json", bad.len() - MOST)?;
        }
        if !good.is_empty() {
            let good: Vec<String> = good.iter().map(|check| format!("{} {}", check.limit, check.number())).collect();
            writeln!(f, "ok   {}", good.join(", "))?;
        }
        Ok(())
    }
}

impl<G: Game> Host<G> {
    /// `critic` with one of these: `limits` reads the file, `look` measures the game against it, and `from` writes a
    /// first one from a still.
    pub(super) fn lookdev_verb(&mut self, args: &Value) -> Result<Value> {
        known(args, "critic", &["limits", "look", "sheet", "from", "still", "script"])?;
        let text = |key: &str| args[key].as_str();
        if let Some(still) = text("from") {
            let (name, script) = (text("still").unwrap_or(still), text("script").unwrap_or_default());
            return Ok(json!({"text": self.lookdev_from(Path::new(still), name, script)?}));
        }
        if args["limits"] == true {
            let limits = read::<G>(self.session.base());
            let scene = self.session.seen().unwrap_or_default();
            return Ok(match limits {
                None => json!({"file": false}),
                Some(Err(faults)) => json!({"file": true, "errors": faults}),
                Some(Ok(limits)) => {
                    let script = limits.of(&scene).script;
                    json!({"file": true, "script": if script.is_empty() { SCRIPT } else { &script }})
                }
            });
        }
        let look = self.lookdev(text("sheet").map(Path::new))?;
        let mut value = look.to_value();
        value["text"] = look.to_string().into();
        Ok(value)
    }

    /// Measure the game as it is now, and draw it beside the stills.
    pub(crate) fn lookdev(&mut self, file: Option<&Path>) -> Result<Lookdev> {
        let limits = read::<G>(self.session.base()).ok_or_else(|| {
            Fault::new(format!("there is no {FILE}"))
                .fix("`agentengine critic --look --from PICTURE.png` writes one from a picture that looks right")
        })?;
        let limits = limits.map_err(|faults| {
            Fault::new(faults.iter().map(Fault::to_string).collect::<Vec<_>>().join("\n")).at(FILE, 0)
        })?;
        let scene = self.session.seen().unwrap_or_default();
        let limits = limits.of(&scene);
        let mut stills = Vec::new();
        for name in &limits.stills {
            stills.push((name.clone(), still(&self.session.base().folder.join(name), name)?));
        }
        let look = self.look_at()?;
        let mut all = Lookdev { scene, tick: self.session.tick.0, checks: look.judge(&limits), ..Lookdev::default() };
        if all.checks.iter().any(|check| check.is_light() && !check.good) {
            self.brighten(&limits, &mut all)?;
        }
        let palette = limits.palette();
        for (name, picture) in &stills {
            let cells: Vec<Seen> = measure::cells(picture).into_iter().map(|(color, _)| color).collect();
            let share = |i: usize| cells.iter().filter(|color| colors::fit(&palette, **color) == Fit::Own(i)).count();
            let shares = limits.palette.keys().enumerate();
            let shares = shares.map(|(i, name)| (name.clone(), share(i) as f64 / cells.len().max(1) as f64)).collect();
            all.stills.push(Still { name: name.clone(), tones: measure::tones(picture), shares });
        }
        if let Some(file) = file {
            let stills: Vec<Pixels> = stills.into_iter().map(|(_, picture)| picture).collect();
            sheet::draw(&all, &limits, &look, &stills, self.composer.fonts()?)?.write_png(file)?;
        }
        Ok(all)
    }

    /// The scene without its interface.
    fn look_shot(&self) -> Shot {
        let size = match self.size {
            [w, h] if h > HIGH => [(w * HIGH / h).max(1), HIGH],
            size => size.map(|side| side.max(1)),
        };
        Shot { bare: true, grain: false, ..Shot::new(size) }
    }

    /// The light in such a picture, and what each pixel is, without which nobody knows whether light falls on it.
    fn lit(&mut self, shot: &Shot) -> Result<Measured> {
        self.values(shot, Asked { light: true, surface: true, ..Asked::default() })
    }

    /// Everything that is in such a picture, and whose each part of it is.
    fn look_at(&mut self) -> Result<Look> {
        let shot = self.look_shot();
        let picture = self.take(&shot)?;
        let composed = self.compose(&shot)?;
        let is_flat = composed.eye.is_none();
        let (mut whose, mut distance, mut ratio) = (Vec::new(), Vec::new(), None);
        if is_flat {
            let art = self.composer.library.art();
            whose = composed
                .plane(self.session.live(), &art)
                .map(|shot| agentengine_sprite::owners(&shot))
                .unwrap_or_default();
        } else {
            let seen = self.lit(&shot)?;
            whose.extend((0..seen.values.distance.len()).map(|pixel| seen.entity(pixel)));
            ratio = measure::key_to_fill(&seen.values);
            distance = seen.values.distance;
        }
        let owner = |pixel: usize| match (whose.get(pixel).copied().flatten(), distance.get(pixel)) {
            (Some(entity), _) => Whose::One(entity),
            (None, Some(distance)) if distance.is_finite() => Whose::Unknown,
            (None, _) => Whose::Nobody,
        };
        let mut look = Look {
            tones: measure::tones(&picture),
            cells: measure::cells(&picture).into_iter().map(|(color, middle)| (color, owner(middle))).collect(),
            names: BTreeMap::new(),
            is_flat,
            ratio,
            player: None,
            edges: Vec::new(),
            picture,
        };
        if let Some(world) = self.session.world() {
            let all: std::collections::BTreeSet<Entity> = whose.iter().copied().flatten().collect();
            look.names = all.iter().map(|entity| (*entity, name(world, *entity))).collect();
            if let Some(player) = player(world) {
                let own: BTreeMap<Entity, bool> =
                    all.iter().map(|entity| (*entity, belongs(world, *entity, player))).collect();
                let own: Vec<bool> = whose.iter().map(|one| one.is_some_and(|one| own[&one])).collect();
                let edges = measure::outline(&look.picture, &own, &distance);
                look.edges = edges.into_iter().map(|edge| (edge, owner(edge.at))).collect();
                look.player = Some(world.label(player));
            }
        }
        Ok(look)
    }

    /// A first file from a picture that looks right, as text.
    fn lookdev_from(&mut self, file: &Path, name: &str, script: &str) -> Result<String> {
        let picture = still(file, &file.display().to_string())?;
        let cells: Vec<Seen> = measure::cells(&picture).into_iter().map(|(color, _)| color).collect();
        if cells.is_empty() {
            return Err(Fault::new("the picture is transparent").at(file.display().to_string(), 0));
        }
        let (tones, look) = (measure::tones(&picture), self.look_at()?);
        let hundredth = |value: f64, up: bool| {
            let value = value * 100.;
            trimmed(format!("{:.2}", (if up { value.ceil() } else { value.floor() } / 100.).clamp(0., 1.)))
        };
        let around =
            |value: f64, by: f64| format!("[{}, {}]", hundredth(value - by, false), hundredth(value + by, true));
        let quoted = |text: &str| Value::from(text).to_string();
        let mut out = format!(
            "# How the game shall look. `agentengine critic --look` measures it, `agentengine describe lookdev` tells more.\n\
             # The numbers are those of the still with some room around them. Change them to what you want.\n\
             stills = [{}]\n",
            quoted(name)
        );
        if !script.trim().is_empty() {
            out += &format!("script = {}\n", quoted(script.trim()));
        }
        out += &format!(
            "\n# Mean brightness, from 0 to 1. The still has {}, the game {}.\nbrightness = {}\n\
             # The largest part that is only black, and only white.\nclipped_dark = {}\nclipped_bright = {}\n",
            short(tones.brightness),
            short(look.tones.brightness),
            around(tones.brightness, (tones.brightness * 0.15).max(0.03)),
            hundredth(tones.dark * 1.3 + 0.01, true),
            hundredth(tones.bright * 1.3 + 0.01, true),
        );
        if let Some(ratio) = look.ratio {
            out += &format!(
                "# Light against shadow. A still does not tell it, the game has {}. 2 is soft, 4 usual, 8 dramatic.\n\
                 # key_to_fill = [{}, {}]\n",
                short(ratio),
                short((ratio * 0.7).max(1.)),
                short((ratio * 1.4).max(1.5)),
            );
        }
        let edges: Vec<Edge> = look.edges.iter().map(|(edge, _)| *edge).collect();
        if let (Some(who), Some(contrast)) = (&look.player, measure::contrast(&edges)) {
            out += &format!(
                "# `{who}` against what is behind, along the outline. 0.1 can just be seen. The game has {}.\n\
                 contrast = {FAINT}\n",
                short(contrast)
            );
        }
        let found = colors::find(&cells);
        if !found.is_empty() {
            let palette: Vec<Seen> =
                found.iter().filter_map(|(color, _)| colors::parse(&colors::code(*color))).collect();
            let other = cells.iter().filter(|color| colors::fit(&palette, **color) == Fit::Other).count();
            out += &format!(
                "# The largest part of colors that are not in the palette. Black, grey and white are always allowed.\n\
                 others = {}\n\n\
                 # The least and the largest part of each color, by a name or a code. More or less light changes nothing.\n\
                 [palette]\n",
                hundredth(other as f64 / cells.len() as f64 * 1.3 + 0.03, true)
            );
            for (color, share) in found {
                let least = trimmed(format!("{:.3}", share * 0.5));
                let most = hundredth(share * 1.5 + 0.01, true);
                out += &format!("\"{}\" = [{least}, {most}] # {}\n", colors::code(color), colors::name(color));
            }
        }
        Ok(out)
    }
}

/// What the critic calls an entity: a part without a name is the thing that it belongs to, and `wall-3` a `wall`.
fn name(world: &World, entity: Entity) -> String {
    let mut all = std::iter::successors(Some(entity), |one| world.parent(*one));
    let named = all.find(|one| world.name(*one).is_some()).unwrap_or(entity);
    kind(&world.label(named)).to_owned()
}

fn still(file: &Path, name: &str) -> Result<Pixels> {
    let bytes = std::fs::read(file).map_err(|e| Fault::from(e).at(name, 0))?;
    let (width, height, rgba) = agentengine_assets::picture(name, &bytes).map_err(|fault| fault.at(name, 0))?;
    Ok(Pixels { width, height, rgba })
}
