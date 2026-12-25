//! The files of the duels: who sits across the table, with which cards, and over which island.
use super::rules::{self, CARDS, Mind};
use crate::kit::menus;
use agentengine_game::prelude::*;
use std::collections::BTreeMap;

/// How many of each card.
pub type Deck = BTreeMap<String, usize>;

/// `assets/duels/<number>-<name>.toml`. The first one says what everything is.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Foe {
    pub title: String,
    pub name: String,
    /// The card with its picture.
    pub face: String,
    pub about: String,
    pub rounds: u32,
    pub tide: Option<u32>,
    pub rows: String,
    pub deck: Deck,
    pub gifts: Vec<String>,
    /// Energy in each round, on top of the usual.
    pub more: i32,
    pub mind: Mind,
    pub tells: String,
    pub says: Says,
}
/// What the foe says at the beginning, when it takes somebody, when somebody is taken from it, and at the end.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Says {
    pub hello: String,
    pub takes: String,
    pub loses: String,
    pub won: String,
    pub lost: String,
}

/// `assets/tune.toml`.
#[derive(Clone, Debug, Reflect)]
pub struct Tune {
    pub deck: Deck,
    #[reflect(min = 0, max = 3)]
    pub climb: f64,
    pub seconds: Seconds,
    pub ease: Vec<Ease>,
}
#[derive(Clone, Debug, Reflect)]
pub struct Seconds {
    pub foe_card: f64,
    pub foe_known: f64,
    pub card: f64,
    pub lands: f64,
    pub takes: f64,
    pub land: f64,
    pub strength: f64,
    pub draws: f64,
    pub counts: f64,
    pub round: f64,
}
#[derive(Clone, Debug, Reflect)]
pub struct Ease {
    pub name: String,
    pub about: String,
    pub errs: f64,
    pub more: i32,
}
pub static TUNE: Tuning<Tune> = Tuning::new("assets/tune.toml", include_str!("../assets/tune.toml"));

pub fn types(types: &mut Types) {
    types.files::<Foe>("duels").check_files("duels", check).scenes_in("duels");
}

/// What only the files together show.
fn check(world: &World) -> Vec<Fault> {
    let mut faults = Vec::new();
    for (file, foe) in world.files::<Foe>().iter() {
        let mut tell = |cause: String, fix: &str| {
            faults.push(Fault::new(cause).fix(fix).at(format!("assets/duels/{file}.toml"), 1));
        };
        for name in foe.deck.keys().chain(&foe.gifts).chain([&foe.face]) {
            if !CARDS.contains_key(name) {
                let known = agentengine_game::reflect::closest(name, CARDS.keys().map(String::as_str));
                tell(format!("there is no card `{name}`"), &known);
            }
        }
        for home in ['Y', 'F'] {
            if foe.rows.matches(home).count() != 1 {
                tell(format!("the island needs one `{home}`"), "`Y` is your home, and `F` that of the foe");
            }
        }
        if let Some(letter) = foe.rows.chars().find(|letter| !"YFgfhwds. \n".contains(*letter)) {
            tell(format!("there is no land `{letter}`"), "use g f h w d s, Y and F, or a dot for nothing");
        }
        if foe.gifts.len() < 3 || foe.rounds == 0 {
            tell("it needs `rounds` and three `gifts` or more".into(), "see `assets/duels/1-mim.toml`");
        }
    }
    faults
}

/// All duels in their order.
pub fn all(world: &World) -> Vec<(String, Foe)> {
    world.files::<Foe>().iter().map(|(name, foe)| (name.clone(), foe.clone())).collect()
}
/// The same for `system/menus`, which knows them by their titles.
pub fn list(world: &World) -> Vec<menus::Level> {
    let level = |(_, foe): (String, Foe)| menus::Level {
        tip: format!("{}. {}", foe.name, foe.about),
        name: foe.title,
        ..menus::Level::default()
    };
    all(world).into_iter().map(level).collect()
}
/// The cards of a deck, one by one.
pub fn cards(deck: &Deck) -> Vec<String> {
    let known = deck.iter().filter(|(name, _)| rules::card(name).strength.is_some() || CARDS.contains_key(*name));
    known.flat_map(|(name, count)| vec![name.clone(); *count]).collect()
}
