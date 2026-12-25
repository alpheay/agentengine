//! Music in layers: `assets/music/<name>.toml`, and what of it is heard at a moment.
use super::names::find;
use super::parts::{Change, Music};
use crate::library::Library;
use agentengine_core::table::{self, Problems};
use agentengine_core::{Fault, Result};
use agentengine_reflect::{Reader, Reflect, Value, closest};
use std::collections::BTreeMap;

/// Where the pieces are, below `assets`.
pub const FOLDER: &str = "music";
/// Quieter than what happens.
pub const VOLUME: f32 = 0.4;

/// A piece of music: files of the same length that run together to the sample, and which of them are heard.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Piece {
    /// Beats in a minute. Without it there are no bars, and changes come at once.
    #[reflect(min = 20, max = 400)]
    pub tempo: Option<f32>,
    /// In a bar.
    #[reflect(min = 1, max = 32)]
    pub beats: u32,
    /// Seconds in the files before the first beat.
    #[reflect(min = 0)]
    pub start: f32,
    #[reflect(min = 0, max = 4)]
    pub volume: f32,
    /// Seconds that a layer takes to come and to go.
    #[reflect(min = 0.02, max = 60)]
    pub fade: f32,
    /// How much it gives way to loud sounds and to speech, from 0 to 1. Speech always gets a little room.
    #[reflect(min = 0, max = 1)]
    pub duck: f32,
    pub layers: BTreeMap<String, Layer>,
    /// Short sounds on the next beat, for `step.stinger("found")`: `found = "found.ogg"`.
    pub stingers: BTreeMap<String, String>,
}

/// One file of a piece.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Layer {
    /// Beside the TOML file, or below `assets`.
    pub file: String,
    /// When it is heard: `[0.3, 0.6]` comes in from a heat of 0.3 on and is all there at 0.6. `[0, 0, 0.5, 0.8]` is there
    /// from the start and goes between 0.5 and 0.8. Without it the layer is always heard.
    pub heat: Vec<f32>,
    #[reflect(min = 0, max = 4)]
    pub volume: f32,
}

impl Default for Piece {
    fn default() -> Self {
        Self {
            tempo: None,
            beats: 4,
            start: 0.,
            volume: 1.,
            fade: 2.,
            duck: 0.,
            layers: BTreeMap::new(),
            stingers: BTreeMap::new(),
        }
    }
}
impl Default for Layer {
    fn default() -> Self {
        Self { file: String::new(), heat: Vec::new(), volume: 1. }
    }
}

impl Layer {
    /// How much of it is heard, from 0 to 1.
    pub fn at(&self, heat: f32) -> f32 {
        let rise = |from: f32, to: f32| {
            if to <= from { f32::from(u8::from(heat >= from)) } else { (heat - from) / (to - from) }
        };
        let part = match self.heat[..] {
            [from, full] => rise(from, full),
            [from, full, last, gone] => {
                rise(from, full).min(if gone <= last && heat <= last { 1. } else { 1. - rise(last, gone) })
            }
            _ => 1.,
        };
        part.clamp(0., 1.)
    }
}

/// What a tick or the scene wants to be played.
#[derive(Clone, Debug, PartialEq)]
pub struct Tune {
    pub name: String,
    pub heat: f32,
    pub volume: f32,
    pub change: Change,
}
impl Tune {
    pub fn new(name: String) -> Self {
        Self { name, heat: 0., volume: 1., change: Change::Bar }
    }
    pub fn of(music: &Music) -> Option<Self> {
        let tune = Self {
            name: music.name.clone(),
            heat: music.heat,
            volume: music.volume.clamp(0., 4.),
            change: music.change,
        };
        (!music.name.is_empty()).then_some(tune)
    }
}

/// What a name of a piece stands for.
#[derive(Clone, Debug, PartialEq)]
pub enum Score {
    /// One file, with nothing to know about it.
    File(String),
    Piece(Box<Piece>),
}

impl Score {
    /// `forest` is `music/forest.toml`, and everything else a sound.
    pub fn read(name: &str, library: &Library) -> Result<Self, Vec<Fault>> {
        let texts = library.texts(FOLDER).map_err(|fault| vec![fault])?;
        let Some((_, path, text)) = texts.iter().find(|(own, ..)| own == name) else {
            return match find(name, library) {
                Ok(()) => Ok(Self::File(name.to_owned())),
                Err(_) if !name.contains('.') => {
                    let known = texts.iter().map(|(name, ..)| name.as_str());
                    let advice = closest(name, known);
                    let fix =
                        format!("write `assets/{FOLDER}/{name}.toml`, which `describe music` shows, or name a file");
                    let fix = if advice.is_empty() { fix } else { format!("{advice}; or {fix}") };
                    Err(vec![Fault::new(format!("there is no music `{name}`")).fix(fix)])
                }
                Err(fault) => Err(vec![fault]),
            };
        };
        read(path, text, library).map(|piece| Self::Piece(Box::new(piece)))
    }
    pub fn piece(&self) -> Piece {
        match self {
            Self::File(file) => {
                let only = Layer { file: file.clone(), ..Layer::default() };
                Piece { layers: BTreeMap::from([("all".into(), only)]), fade: 0.02, ..Piece::default() }
            }
            Self::Piece(piece) => (**piece).clone(),
        }
    }
}

/// Whether `step.music(name)` finds something.
pub fn has_music(name: &str, library: &Library) -> Result<(), Fault> {
    Score::read(name, library).map(drop).map_err(|mut faults| faults.swap_remove(0))
}
/// Whether `step.stinger(name)` finds something, in whatever music plays then.
pub fn has_stinger(name: &str, library: &Library) -> Result<(), Fault> {
    let Err(fault) = find(name, library) else { return Ok(()) };
    let files = library.texts(FOLDER)?;
    let pieces = files.iter().filter_map(|(_, path, text)| read(path, text, library).ok());
    let own: Vec<String> = pieces.flat_map(|piece| piece.stingers.into_keys()).collect();
    if own.iter().any(|own| own == name) {
        return Ok(());
    }
    let cause = format!("there is no sound `{name}`, and no music has it in its `[stingers]`");
    Err(Fault::new(cause).fix(match closest(name, own.iter().map(String::as_str)) {
        advice if advice.is_empty() => fault.fix,
        advice => advice,
    }))
}

/// The files of a piece, checked. `path` is that below `assets`.
pub fn read(path: &str, text: &str, library: &Library) -> Result<Piece, Vec<Fault>> {
    let name = format!("assets/{path}");
    let value: Value = table::parse(&name, text)?;
    let mut reader = Reader::strict();
    let piece = Piece::from_value(&value, &mut reader);
    let mut problems = Problems::default();
    for problem in reader.take_problems() {
        let mut key = problem.path.replace('/', ".");
        // A name that does not exist is not part of the path yet, but has a line of its own.
        if let Some((_, unknown)) = problem.cause.split_once(" has no `") {
            key = format!("{key}.{}", unknown.trim_end_matches('`')).trim_start_matches('.').to_owned();
        }
        problems.at(key, problem.cause, problem.fix);
    }
    let mut piece = piece.unwrap_or_default();
    let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut place = |key: String, file: &mut String| {
        if file.is_empty() {
            return problems.at(
                key,
                "there is no file",
                "write `file = \"calm.ogg\"`, beside this file or below `assets`",
            );
        }
        let beside = format!("{folder}/{file}");
        if library.is_sound(&beside) {
            *file = beside;
        } else if let Err(fault) = find(file, library) {
            problems.at(key, format!("`{file}`: {}", fault.cause), fault.fix);
        }
    };
    for (own, layer) in &mut piece.layers {
        place(format!("layers.{own}.file"), &mut layer.file);
    }
    for (own, file) in &mut piece.stingers {
        place(format!("stingers.{own}"), file);
    }
    for (own, layer) in &piece.layers {
        let rises = layer.heat.windows(2).all(|pair| pair[0] <= pair[1]);
        if ![0, 2, 4].contains(&layer.heat.len()) || !rises || !layer.heat.iter().all(|heat| (0. ..=1.).contains(heat))
        {
            problems.at(
                format!("layers.{own}.heat"),
                format!("{:?} is no range of heat", layer.heat),
                "write two numbers from 0 to 1 that rise, `[0.3, 0.6]`, or four, `[0, 0, 0.5, 0.8]`",
            );
        }
    }
    if piece.layers.is_empty() {
        problems.at("", "the piece has no layers", "add `[layers.all]` with `file = \"calm.ogg\"`");
    }
    let lengths =
        piece.layers.iter().filter_map(|(own, layer)| Some((own, library.sound(&layer.file).ok()?.seconds())));
    let lengths: Vec<_> = lengths.collect();
    if let Some((first, long)) = lengths.first() {
        for (own, other) in lengths.iter().filter(|(_, other)| (other - long).abs() > 0.002) {
            problems.at(
                format!("layers.{own}.file"),
                format!("it is {other:.3} s long and `{first}` {long:.3} s, so they would drift apart"),
                "export all layers of a piece with the same length",
            );
        }
    }
    let faults = problems.faults(&name, text);
    if faults.is_empty() { Ok(piece) } else { Err(faults) }
}

/// What is wrong in the files, also of those that nothing plays yet.
pub fn mistakes(library: &Library) -> Vec<Fault> {
    match library.texts(FOLDER) {
        Ok(files) => files.iter().filter_map(|(_, path, text)| read(path, text, library).err()).flatten().collect(),
        Err(fault) => vec![fault],
    }
}

impl Piece {
    fn every(&self, change: Change) -> Option<f64> {
        let beat = 60. / f64::from(self.tempo?);
        match change {
            Change::Now => None,
            Change::Beat => Some(beat),
            Change::Bar => Some(beat * f64::from(self.beats.max(1))),
        }
    }
    /// The next bar or beat, as seconds in files that are `long`. `None` is now.
    pub fn next(&self, change: Change, position: f64, long: f64) -> Option<f64> {
        /// What the way to the loudspeaker takes. A bar that is nearer is missed.
        const AHEAD: f64 = 0.06;
        let every = self.every(change)?;
        let start = f64::from(self.start);
        let next = start + ((position + AHEAD - start) / every).ceil().max(0.) * every;
        // The end is the beginning again.
        Some(if next >= long - 0.001 { (next - long).max(0.) } else { next })
    }
    /// How long the old piece fades under the new one.
    pub fn leaves(&self) -> f32 {
        self.tempo.map_or(1., |tempo| 120. / tempo)
    }
    /// Loudness of each layer, as it was recorded being 1.
    pub fn levels(&self, heat: f32) -> impl Iterator<Item = (&str, f32)> {
        self.layers.iter().map(move |(name, layer)| (name.as_str(), layer.at(heat) * layer.volume * self.volume))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heat_opens_and_closes_layers() {
        let layer = |heat: &[f32]| Layer { heat: heat.into(), ..Layer::default() };
        let at = |heat: &[f32], values: [f32; 4]| values.map(|now| (layer(heat).at(now) * 100.).round() / 100.);
        assert_eq!(at(&[], [0., 0.3, 0.6, 1.]), [1.; 4]);
        assert_eq!(at(&[0.3, 0.6], [0., 0.3, 0.45, 1.]), [0., 0., 0.5, 1.]);
        assert_eq!(at(&[0.5, 0.5], [0., 0.4, 0.5, 1.]), [0., 0., 1., 1.]);
        assert_eq!(at(&[0., 0., 0.5, 0.8], [0., 0.5, 0.65, 0.9]), [1., 1., 0.5, 0.]);
        assert_eq!(at(&[0., 0., 1., 1.], [0., 0.5, 0.9, 1.]), [1.; 4]);
    }

    #[test]
    fn changes_wait_for_the_bar() {
        let piece = Piece { tempo: Some(120.), ..Piece::default() };
        assert_eq!(piece.next(Change::Bar, 3.1, 16.), Some(4.));
        assert_eq!(piece.next(Change::Beat, 3.1, 16.), Some(3.5));
        // Too late for the one that comes now, and over the end to the beginning.
        assert_eq!(piece.next(Change::Bar, 3.97, 16.), Some(6.));
        assert_eq!(piece.next(Change::Bar, 14.5, 16.), Some(0.));
        assert_eq!((piece.next(Change::Now, 3., 16.), Piece::default().next(Change::Bar, 3., 16.)), (None, None));
    }
}
