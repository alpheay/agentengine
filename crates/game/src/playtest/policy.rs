//! What a bot does that knows nothing: it goes on in one direction for a while, tries keys, points and buttons, and
//! does not forget to wait now and then.
use super::HashMap;
use super::archive::Seen;
use super::moves::{Move, Name};
use crate::controls::Heard;
use agentengine_core::Vec2;
use agentengine_ui::{Act, Role};
use agentengine_world::Random;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A key or button that ends the program is no way on.
pub fn ends(name: &str) -> bool {
    ["quit", "exit", "leave_game", "leave-game", "exit-game"].contains(&name.rsplit('/').next().unwrap_or_default())
}

pub struct Policy {
    pub random: Random,
    last: Move,
    keys: Arc<Mutex<Keys>>,
}

/// What all bots together know about the keys.
pub struct Keys {
    all: HashMap<Name, Key>,
    began: Instant,
    /// How many bots there are.
    jobs: usize,
    /// The seconds that all of them have waited for ticks that took long.
    waited: f64,
    /// Nobody looks at a clock, so that the same bot does the same each time.
    pub timeless: bool,
}
#[derive(Clone, Copy, Default)]
struct Key {
    /// How often it was used, and how often that led to something new.
    tries: f64,
    good: f64,
    /// The longest tick of a usual move with it.
    seconds: f64,
}
impl Key {
    fn worth(&self) -> f64 {
        (self.good + 1.) / (self.tries + 2.)
    }
    fn is_slow(&self) -> bool {
        self.seconds > 0.02
    }
}
impl Keys {
    pub fn new(jobs: usize) -> Self {
        Self { all: HashMap::default(), began: Instant::now(), jobs, waited: 0., timeless: false }
    }
    pub fn is_slow(&self, name: &str) -> bool {
        self.all.get(name).is_some_and(Key::is_slow)
    }
    pub fn slow(&self) -> Vec<String> {
        self.all.iter().filter(|(_, key)| key.is_slow()).map(|(name, _)| name.to_string()).collect()
    }
    /// It was used, and that was its longest tick.
    pub fn took(&mut self, name: &Name, slowest: Duration) {
        let slowest = if self.timeless { Duration::ZERO } else { slowest };
        let key = self.all.entry(name.clone()).or_default();
        key.tries += 1.;
        key.seconds += (slowest.as_secs_f64() - key.seconds) / key.tries.min(10.);
        if key.is_slow() {
            self.waited += slowest.as_secs_f64();
        }
    }
    /// Where one key loads a level and takes as long as a thousand others, the bots would do nothing else.
    fn is_enough(&self) -> bool {
        self.waited > 0.25 * self.began.elapsed().as_secs_f64() * self.jobs as f64
    }
}

/// Whether nothing but the interface listens to the player.
pub fn is_menu(seen: &Seen) -> bool {
    !seen.widgets.is_empty() && seen.heard.axes.is_empty()
}

fn is_mouse(name: &str) -> bool {
    name.starts_with("mouse ")
}

impl Policy {
    pub fn new(random: Random, keys: Arc<Mutex<Keys>>) -> Self {
        Self { random, last: Move::default(), keys }
    }

    /// Whether the last move has led to something new, and how long its longest tick took.
    pub fn learn(&mut self, new: bool, slowest: Duration) {
        let Ok(mut keys) = self.keys.lock() else { return };
        let slowest = if keys.timeless { Duration::ZERO } else { slowest };
        for name in self.last.taps.iter().chain(&self.last.held) {
            let took = slowest.as_secs_f64();
            let key = keys.all.entry(name.clone()).or_default();
            let known = if key.is_slow() { key.seconds } else { 0. };
            key.good += f64::from(u8::from(new));
            key.seconds += (took - key.seconds) / key.tries.clamp(1., 10.);
            // What was worth it long ago counts less.
            if key.tries > 400. {
                (key.tries, key.good) = (key.tries * 0.5, key.good * 0.5);
            }
            // The rest was counted before.
            keys.waited += (if took > 0.02 { took } else { 0. }) - known;
        }
    }
    /// One of these keys, rather one that has led on.
    fn key(&mut self, keys: &[&String]) -> Option<Name> {
        let mut known = self.keys.lock().ok()?;
        let all: Vec<Key> = keys.iter().map(|key| known.all.get(key.as_str()).copied().unwrap_or_default()).collect();
        let enough = known.is_enough();
        // None is ever given up.
        let least = all.iter().map(Key::worth).fold(0., f64::max) * 0.06;
        let worth = |key: &Key| if enough && key.is_slow() { 0. } else { key.worth().max(least) };
        let all: Vec<f64> = all.iter().map(worth).collect();
        if all.iter().sum::<f64>() <= 0. {
            return None;
        }
        let mut at = self.random.range(0., all.iter().sum());
        let found = all.iter().position(|one| {
            at -= one;
            at <= 0.
        });
        let key: Name = keys.get(found.unwrap_or(0))?.as_str().into();
        // Right now, so that not all bots try the same at the same time.
        let one = known.all.entry(key.clone()).or_default();
        one.tries += 1.;
        let waits = if one.is_slow() { one.seconds } else { 0. };
        known.waited += waits;
        Some(key)
    }
    pub fn forget(&mut self) {
        self.last = Move::default();
    }

    /// `moves` says whether keys move somebody here, and `spots` are pixels at which something is.
    pub fn choose(&mut self, seen: &Seen, moves: bool, size: [u32; 2], spots: &[Vec2], pointer: Vec2) -> Move {
        let random = &mut self.random;
        let heard: &Heard = &seen.heard;
        let use_widget = if moves && !heard.axes.is_empty() { 0.12 } else { 0.7 };
        if !seen.widgets.is_empty() && random.chance(use_widget) {
            let one = random.pick(&seen.widgets).cloned();
            if let Some(widget) = one.filter(|widget| !ends(&widget.path)) {
                let act = match widget.role {
                    Role::TextField | Role::TextArea => Act::Type("a1".into()),
                    _ => Act::Click,
                };
                self.last = Move::default();
                let ticks = *random.pick(&[1, 2, 6, 30]).unwrap_or(&1);
                return Move { act: Some((widget.path, act)), ..Move::wait(ticks) };
            }
        }
        if !seen.widgets.is_empty() && random.chance(0.1) {
            let key = *random.pick(&["escape", "enter", "down", "up", "tab"]).unwrap_or(&"escape");
            self.last = Move::default();
            return Move { taps: vec![key.into()], ..Move::wait(2) };
        }
        if random.chance(0.03) {
            self.last = Move::default();
            return Move::wait(*random.pick(&[20, 60, 180]).unwrap_or(&60));
        }
        let mut one = Move::wait(*random.pick(&[4, 6, 8, 12, 12, 20, 20, 32, 48]).unwrap_or(&12));
        if random.chance(0.55) {
            one.axes.clone_from(&self.last.axes);
        }
        one.axes.retain(|(name, _)| heard.axes.contains(&**name));
        if one.axes.is_empty() && !heard.axes.is_empty() {
            for axis in &heard.axes {
                // With one axis hardly ever still, and with two in all directions.
                let still = if heard.axes.len() == 1 { 0.12 } else { 0.35 };
                if !random.chance(still) {
                    let side = if random.chance(0.5) { 1. } else { -1. };
                    one.axes.push((axis.as_str().into(), side));
                }
            }
        }
        let keys: Vec<&String> = heard.actions.iter().filter(|name| !ends(name)).collect();
        if !keys.is_empty() {
            let many = if keys.len() > 1 && random.chance(0.25) { 2 } else { 1 };
            for _ in 0..many {
                if self.random.chance(0.55)
                    && let Some(key) = self.key(&keys)
                {
                    if self.random.chance(0.35) {
                        one.held.push(key);
                    } else {
                        one.taps.push(key);
                    }
                }
            }
            one.held.sort();
            one.held.dedup();
            one.taps.retain(|name| !one.held.contains(name));
            one.taps.dedup();
        }
        let random = &mut self.random;
        let points = heard.pointer || one.taps.iter().chain(&one.held).any(|name| is_mouse(name));
        if points && random.chance(0.8) {
            let at = random.pick(spots).copied().filter(|_| random.chance(0.75));
            let any = Vec2::new(
                random.range(0., f64::from(size[0])).round() as f32,
                random.range(0., f64::from(size[1])).round() as f32,
            );
            one.point = Some(at.unwrap_or(any));
        } else if heard.motion && random.chance(0.4) {
            // Only how far it goes counts.
            let turn = Vec2::new(random.range(-500., 500.).round() as f32, random.range(-90., 90.).round() as f32);
            one.point = Some(pointer + turn);
        }
        self.last = one.clone();
        one
    }
}
