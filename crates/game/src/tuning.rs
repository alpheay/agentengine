//! Numbers to try out while the game runs.
use agentengine_core::{Fault, Reload};
use agentengine_reflect::{Reader, Reflect, Shapes, Value};
use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Deref;
use std::sync::{OnceLock, RwLock};
use toml::Spanned;
use toml::de::{DeArray, DeTable, DeValue};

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

/// Values that count for the game of one thread only, by the address of their table.
type Apart = BTreeMap<usize, &'static (dyn Any + Send + Sync)>;
thread_local! {
    static APART: RefCell<Option<Apart>> = const { RefCell::new(None) };
}

/// What this thread reads from now on is not for the others. One program can test several games at the same time, and
/// each has its own file for a table that they share.
pub(crate) fn keep_apart() {
    APART.with_borrow_mut(|own| {
        own.get_or_insert_default();
    });
}
/// What a thread needs that goes on with the game of this one: call [`go_on_with`] there.
pub(crate) fn apart() -> Option<Apart> {
    APART.with_borrow(Clone::clone)
}
pub(crate) fn go_on_with(own: Option<Apart>) {
    APART.set(own);
}

pub(crate) fn read<T: Reflect>(path: &str, text: &str) -> Result<T, Vec<Fault>> {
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
                Fault::new(cause).fix(p.fix).at(path, line(text, &p.path, p.key.as_deref()))
            })
            .collect()),
    }
}

/// Where the last part of a path that the file has is written, with a key below it. 0 if it has none of them.
fn line(text: &str, path: &str, key: Option<&str>) -> u32 {
    let Ok(file) = DeTable::parse(text) else { return 0 };
    let (mut table, mut list) = (Some(file.get_ref()), None);
    let mut found = None;
    for step in path.split('/').chain(key).filter(|step| !step.is_empty()) {
        let next: Option<(usize, &Spanned<DeValue<'_>>)> = match (table, list) {
            (Some(table), _) => {
                table.iter().find(|(key, _)| key.get_ref() == step).map(|(key, value)| (key.span().start, value))
            }
            (_, Some(list)) => {
                let list: &DeArray<'_> = list;
                step.parse().ok().and_then(|i: usize| list.get(i)).map(|value| (value.span().start, value))
            }
            _ => None,
        };
        let Some((at, value)) = next else { break };
        found = Some(at);
        (table, list) = (value.get_ref().as_table(), value.get_ref().as_array());
    }
    found.map_or(0, |at| text[..at].matches('\n').count() as u32 + 1)
}

impl<T: Reflect> Tuning<T> {
    pub const fn new(path: &'static str, text: &'static str) -> Self {
        Self { path, text, first: OnceLock::new(), newer: RwLock::new(None) }
    }
    /// The present values. They stay the same for as long as you hold them.
    ///
    /// Panics if the text in the program is wrong, which every test of the game shows.
    pub fn get(&'static self) -> &'static T {
        if let Some(newer) = self.newer() {
            return newer;
        }
        self.first.get_or_init(|| {
            read(self.path, self.text).unwrap_or_else(|faults| {
                panic!("{}", faults.iter().map(Fault::to_string).collect::<Vec<_>>().join("\n"))
            })
        })
    }
    fn newer(&self) -> Option<&'static T> {
        let key = std::ptr::from_ref(self) as usize;
        let own = APART.try_with(|own| Some(*own.borrow().as_ref()?.get(&key)?)).ok().flatten();
        own.and_then(|own| own.downcast_ref()).or_else(|| self.newer.read().ok().and_then(|newer| *newer))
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
        if let Some(newer) = self.newer() {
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
        let key = std::ptr::from_ref(self) as usize;
        if APART.with_borrow_mut(|own| own.as_mut().map(|own| own.insert(key, next)).is_some()) {
            return Ok(());
        }
        if let Ok(mut newer) = self.newer.write() {
            *newer = Some(next);
        }
        Ok(())
    }
    /// A `(Shape, Shapes)`.
    fn shape(&self) -> Option<Box<dyn Any>> {
        let mut shapes = Shapes::default();
        Some(Box::new((T::describe(&mut shapes), shapes)))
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

    /// Two games of one program, each with its own file.
    #[test]
    fn a_thread_can_keep_its_values_apart() {
        static SHARED: Tuning<Tune> = Tuning::new("shared.toml", "speed = 1\nlives = []");
        SHARED.replace("speed = 2\nlives = []").unwrap();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                keep_apart();
                assert_eq!(SHARED.speed, 2.);
                SHARED.replace("speed = 3\nlives = []").unwrap();
                let own = apart();
                let other = scope.spawn(move || {
                    let before = SHARED.speed;
                    go_on_with(own);
                    (before, SHARED.speed)
                });
                assert_eq!((SHARED.speed, other.join().unwrap()), (3., (2., 3.)));
            });
        });
        assert_eq!(SHARED.speed, 2.);
    }

    /// Tables have the same names in them again and again.
    #[test]
    fn a_mistake_is_found_in_the_right_table() {
        #[derive(Reflect)]
        struct Card {
            cost: u32,
        }
        #[derive(Reflect)]
        struct Cards {
            cards: std::collections::BTreeMap<String, Card>,
            boards: Vec<Card>,
        }
        static CARDS: Tuning<Cards> = Tuning::new("cards.toml", "cards = {}\nboards = []");
        let text = "[cards.strike]\ncost = 1\n[cards.guard]\ncost = \"one\"\n\
                    [[boards]]\ncost = 1\n[[boards]]\ncost = 2\ncosts = 3\n[[boards]]\n";
        let faults = CARDS.replace(text).unwrap_err();
        let lines: Vec<u32> = faults.iter().map(|fault| fault.line).collect();
        assert_eq!(lines, [4, 9, 10], "{faults:?}");
        assert!(faults[0].cause.contains("cards/guard/cost: expected a whole number, found"), "{faults:?}");
    }
}
