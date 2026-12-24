//! Numbers to try out while the game runs.
use agentengine_core::{Fault, Reload};
use agentengine_reflect::{Reader, Reflect, Value};
use std::ops::Deref;
use std::sync::{OnceLock, RwLock};

/// Values from a TOML file that can change while the game runs, without a new build.
///
/// ```
/// # use agentengine_game::{Settings, Tuning};
/// # use agentengine_reflect::Reflect;
/// #[derive(Reflect)]
/// struct Tune {
///     /// In metres per second.
///     #[reflect(min = 0)]
///     speed: f32,
/// }
/// static TUNE: Tuning<Tune> = Tuning::new("tune.toml", "speed = 6.5"); // include_str!("../tune.toml")
///
/// fn settings(settings: &mut Settings) {
///     settings.tables.push(&TUNE);
/// }
/// assert_eq!(TUNE.speed, 6.5);
/// ```
///
/// The text is part of the program, so tests and players need no file. The path counts from the folder of the
/// game. A mistake in the file is told, and the old values stay. A recording does not hold these values: played
/// with others it leads somewhere else. For what belongs to the state use a field of the state.
pub struct Tuning<T: 'static> {
    path: &'static str,
    text: &'static str,
    first: OnceLock<T>,
    /// Each change leaks the old values, so that a reference to them stays good. They are few and small.
    newer: RwLock<Option<&'static T>>,
}

fn read<T: Reflect>(path: &str, text: &str) -> Result<T, Vec<Fault>> {
    let table: toml::Table = toml::from_str(text).map_err(|e| {
        let line = e.span().map_or(0, |span| text[..span.start.min(text.len())].lines().count().max(1) as u32);
        vec![Fault::new(e.message().to_owned()).at(path, line)]
    })?;
    let value = serde_json::to_value(table).map_err(|e| vec![Fault::new(e.to_string()).at(path, 0)])?;
    let mut reader = Reader::strict();
    let made = T::from_value(&value, &mut reader);
    let problems = reader.take_problems();
    match made {
        Some(made) if problems.is_empty() => Ok(made),
        _ => Err(problems
            .into_iter()
            .map(|p| {
                let cause = if p.path.is_empty() { p.cause } else { format!("{}: {}", p.path, p.cause) };
                Fault::new(cause).fix(p.fix).at(path, line(text, &p.path))
            })
            .collect()),
    }
}

/// Where the last name of a path is written, or 0.
fn line(text: &str, path: &str) -> u32 {
    let Some(name) = path.rsplit('/').find(|key| key.parse::<usize>().is_err()) else { return 0 };
    let is = |line: &str| line.trim_start().strip_prefix(name).is_some_and(|rest| rest.trim_start().starts_with('='));
    text.lines().position(is).map_or(0, |i| i as u32 + 1)
}

impl<T: Reflect> Tuning<T> {
    pub const fn new(path: &'static str, text: &'static str) -> Self {
        Self { path, text, first: OnceLock::new(), newer: RwLock::new(None) }
    }
    /// The present values. They stay the same for as long as you hold them.
    ///
    /// Panics if the text in the program is wrong, which every test of the game shows.
    pub fn get(&'static self) -> &'static T {
        if let Some(newer) = self.newer.read().ok().and_then(|newer| *newer) {
            return newer;
        }
        self.first.get_or_init(|| {
            read(self.path, self.text).unwrap_or_else(|faults| {
                panic!("{}", faults.iter().map(Fault::to_string).collect::<Vec<_>>().join("\n"))
            })
        })
    }
    /// For [`inspect`](Reflect::to_value) by an agent.
    pub fn to_value(&'static self) -> Value {
        self.get().to_value()
    }
}

/// `TUNE.speed`, for a `static`.
impl<T: Reflect> Deref for Tuning<T>
where
    Self: 'static,
{
    type Target = T;
    fn deref(&self) -> &T {
        if let Some(newer) = self.newer.read().ok().and_then(|newer| *newer) {
            return newer;
        }
        self.first.get_or_init(|| {
            read(self.path, self.text).unwrap_or_else(|faults| {
                panic!("{}", faults.iter().map(Fault::to_string).collect::<Vec<_>>().join("\n"))
            })
        })
    }
}

impl<T: Reflect> Reload for Tuning<T> {
    fn path(&self) -> &'static str {
        self.path
    }
    fn check(&self) -> Vec<Fault> {
        read::<T>(self.path, self.text).err().unwrap_or_default()
    }
    fn replace(&self, text: &str) -> Result<(), Vec<Fault>> {
        let next: &'static T = Box::leak(Box::new(read(self.path, text)?));
        if let Ok(mut newer) = self.newer.write() {
            *newer = Some(next);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Reflect)]
    struct Tune {
        #[reflect(min = 0, max = 10)]
        speed: f32,
        lives: Vec<u32>,
    }
    static TUNE: Tuning<Tune> = Tuning::new("tune.toml", "speed = 2.5\nlives = [1, 2]");

    #[test]
    fn values_change_and_mistakes_keep_the_old_ones() {
        assert_eq!((TUNE.speed, &TUNE.lives[..]), (2.5, &[1, 2][..]));
        let before = TUNE.get();
        TUNE.replace("speed = 3\nlives = []").unwrap();
        assert_eq!((TUNE.speed, before.speed), (3., 2.5));
        let faults = TUNE.replace("lives = [1]\nspeed = 11").unwrap_err();
        assert_eq!((faults[0].file.as_str(), faults[0].line), ("tune.toml", 2), "{faults:?}");
        assert!(TUNE.replace("sped = 1\nlives = []").unwrap_err()[0].fix.contains("`speed`"));
        assert_eq!(TUNE.replace("speed = 1\nlives = [").unwrap_err()[0].line, 2);
        assert_eq!(TUNE.speed, 3.);
    }
}
