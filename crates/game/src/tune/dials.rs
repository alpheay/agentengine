//! `dials.toml`: the few values that are worth trying out, chosen by whoever knows the game.
use super::rows::Limits;
use super::{Spot, changed};
use agentengine_core::Fault;
use agentengine_reflect::Reflect;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::SystemTime;

pub const FILE: &str = "dials.toml";

/// What `dials.toml` has.
#[derive(Clone, Debug, Default, Reflect)]
#[reflect(default)]
struct File {
    /// What to try out, and what for. The panel shows it above the sliders.
    ask: String,
    dial: Vec<Dial>,
}

/// One value with a name that means something to a player.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Dial {
    /// "Jump height".
    pub name: String,
    /// `hero/jumper/height`, `tune.toml/jump`, or a prefab in place of an entity for all that are made from it.
    pub path: String,
    /// Where the slider begins and ends. Without them it finds a range around the present value.
    #[reflect(default)]
    pub min: Option<f64>,
    #[reflect(default)]
    pub max: Option<f64>,
    #[reflect(default)]
    pub step: Option<f64>,
    /// Behind the number, such as " m".
    #[reflect(default)]
    pub unit: String,
    /// What to look for while trying it out.
    #[reflect(default)]
    pub hint: String,
    /// Dials with the same group stand together.
    #[reflect(default)]
    pub group: String,
}

impl Dial {
    pub fn limit(&self, limits: &mut Limits) {
        limits.min = self.min.or(limits.min);
        limits.max = self.max.or(limits.max);
    }
}

#[derive(Default)]
pub struct Dials {
    pub ask: String,
    pub all: Vec<Dial>,
    pub faults: Vec<Fault>,
    /// Where the values are, by path, and whether all of a prefab are meant. To look for them costs more than a frame has.
    pub places: BTreeMap<String, (Spot, bool)>,
    seen: Option<SystemTime>,
}

impl Dials {
    /// Read the file again if it has changed.
    pub fn look(&mut self, folder: &Path) {
        let file = folder.join(FILE);
        let now = changed(&file);
        if now == self.seen {
            return;
        }
        self.seen = now;
        self.faults.clear();
        self.places.clear();
        let Ok(text) = std::fs::read_to_string(&file) else {
            self.ask.clear();
            return self.all.clear();
        };
        match crate::tuning::read::<File>(FILE, &text) {
            Ok(file) => (self.ask, self.all) = (file.ask, file.dial),
            // The old ones stay, as with every file.
            Err(faults) => self.faults = faults,
        }
    }
}
