//! The first build of a game compiles the engine and takes minutes. Whoever calls meanwhile hears soon how far it is, and
//! what can be done until then. After an edit nobody is told this way: there one call brings the answer.
use crate::kept;
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

/// So long a call waits before it says how far the first build is.
pub const SOON: Duration = Duration::from_secs(12);
/// When less than this is left, in seconds, the answer itself comes soon enough.
const NEAR: f64 = 20.;
/// How much of its time a first build has spent when this part of the crates is done, both in percent. The large ones
/// come last, among them the game: the middle of builds with the pieces of `--start action` on a busy computer.
const CURVE: [(f64, f64); 10] = [
    (0., 0.),
    (30., 8.),
    (50., 14.),
    (70., 25.),
    (90., 40.),
    (95., 48.),
    (98., 67.),
    (99.4, 73.),
    (99.7, 85.),
    (100., 100.),
];
/// Before this part of the time, in percent, nobody can tell from the crates how long it takes.
const EARLY: f64 = 15.;

/// How far cargo is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    pub text: String,
    /// No program of this game was ever built here.
    pub first: bool,
    /// Crates: those that are done, those that were done at once because they were there, and all.
    pub crates: Option<[u32; 3]>,
    pub seconds: f64,
}

impl Progress {
    /// Whether it is a first build that somebody better does not wait for. One that begins with an engine that was kept
    /// has most of its crates, and is none.
    pub fn is_long(&self) -> bool {
        let most = self.crates.is_some_and(|[_, from, all]| from < all / 2);
        self.first && most && self.left().is_none_or(|left| left > NEAR)
    }

    /// How many seconds are left, as far as it can be told.
    fn left(&self) -> Option<f64> {
        let [done, from, all] = self.crates.map(|crates| crates.map(f64::from))?;
        let spent = |crates: f64| {
            let share = 100. * crates / all.max(1.);
            let pair = CURVE.windows(2).find(|pair| share <= pair[1].0)?;
            let ((a, from), (b, to)) = (pair[0], pair[1]);
            Some(from + (to - from) * (share - a) / (b - a))
        };
        let (begun, now) = (spent(from)?, spent(done)?);
        (now - begun > EARLY).then(|| self.seconds * (100. - now) / (now - begun))
    }

    /// `212 of 326 crates are built, and about 80 s are left`
    pub fn told(&self) -> String {
        let left = match self.left() {
            None if self.is_long() => {
                return format!("{}. All of it takes 1 to 3 minutes, and up to 10 beside other builds", self.text);
            }
            None => return self.text.clone(),
            Some(..10.) => "some seconds are".into(),
            Some(left @ ..100.) => format!("about {:.0} s are", (left / 10.).round() * 10.),
            Some(left) => format!("about {:.0} minutes are", (left / 60.).round().max(2.)),
        };
        format!("{}, and {left} left", self.text)
    }

    pub fn to_value(&self) -> Value {
        json!({"text": self.text, "first": self.first, "crates": self.crates, "seconds": self.seconds})
    }
    pub fn from_value(value: &Value) -> Self {
        let crate_count = |at: usize| value["crates"][at].as_u64().and_then(|count| u32::try_from(count).ok());
        Self {
            text: value["text"].as_str().unwrap_or_default().to_owned(),
            first: value["first"] == true,
            crates: crate_count(0).zip(crate_count(1)).zip(crate_count(2)).map(|((done, from), all)| [done, from, all]),
            seconds: value["seconds"].as_f64().unwrap_or_default(),
        }
    }
}

/// What somebody can do who waits for the first build of the game in this folder.
pub fn meanwhile(folder: &Path) -> String {
    let root = kept::root(folder).unwrap_or_else(|| folder.to_owned());
    let files: Vec<&str> = ["AGENTS.md", "src/state.rs"].into_iter().filter(|file| root.join(file).is_file()).collect();
    let read = if files.is_empty() { String::new() } else { format!("read {}, and ", files.join(" and ")) };
    format!(
        "Meanwhile {read}begin to change the game: its own code is compiled last. `kits`, `recipes` and `describe` answer too"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_build_is_long_until_its_end_is_near() {
        let build = |crates: [u32; 3], seconds: f64| Progress {
            text: format!("{} of {} crates are built", crates[0], crates[2]),
            first: true,
            crates: Some(crates),
            seconds,
        };
        assert_eq!(build([180, 0, 300], 12.).told(), "180 of 300 crates are built, and about 50 s are left");
        assert_eq!(build([180, 0, 300], 60.).told(), "180 of 300 crates are built, and about 4 minutes are left");
        // Too early to tell for how long.
        assert!(
            build([40, 0, 300], 12.)
                .told()
                .ends_with("built. All of it takes 1 to 3 minutes, and up to 10 beside other builds")
        );
        assert!(build([4, 0, 300], 1.).is_long() && build([180, 0, 300], 12.).is_long());
        assert!(!build([299, 0, 300], 60.).is_long());
        // The engine was there, and only the game is compiled.
        assert!(!build([297, 297, 300], 12.).is_long() && !build([298, 297, 300], 12.).is_long());
        // After an edit, or before cargo has said anything.
        assert!(!Progress { first: false, ..build([4, 0, 300], 12.) }.is_long());
        assert!(!Progress { first: true, ..Progress::default() }.is_long());
        let build = build([180, 2, 300], 12.);
        assert_eq!(Progress::from_value(&build.to_value()), build);
    }
}
