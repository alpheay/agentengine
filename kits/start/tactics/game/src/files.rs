//! What the files in `assets` can say: who there is, the battles, how the board looks, and how hard it is.
use super::rules::{Battle, Goal, Side, Strike};
use crate::kit::icons;
use agentengine_game::prelude::*;
use agentengine_game::reflect::closest;
use std::collections::BTreeMap;

pub static LEVELS: Tuning<Levels> = Tuning::new("assets/levels.toml", include_str!("../assets/levels.toml"));
pub static LOOKS: Tuning<Looks> = Tuning::new("assets/board.toml", include_str!("../assets/board.toml"));

/// Somebody or something on a board: `assets/kinds/*.toml`. A new file is a new kind.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Kind {
    pub name: String,
    /// What is special about it, in one short sentence.
    pub about: String,
    /// Its letter in the `things` of a battle. Heroes have none: they begin at `1` to `6`.
    pub letter: String,
    /// One of these stands there.
    pub prefab: Vec<String>,
    pub side: Side,
    pub body: Body,
    pub strike: Strike,
    pub show: Show,
}

impl Kind {
    pub fn is_hero(&self) -> bool {
        self.side == Side::Us && self.letter.is_empty()
    }
}

/// The numbers of somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Body {
    /// Without any it cannot be broken.
    pub health: i32,
    /// Cells in a round.
    pub steps: i32,
    /// So much less from each blow.
    pub armour: i32,
    /// Nothing that comes from the front hurts it.
    pub shield: bool,
    /// Nobody can push it.
    pub heavy: bool,
    /// It walks through others.
    pub slips: bool,
    /// When it breaks, its strike happens.
    pub bursts: bool,
    /// Fire comes over to it from the next cell.
    pub burns: bool,
    /// So often it gets up again, with half of its hearts. What it was about to do is off then.
    pub again: i32,
}

/// How it looks when it does something. The rules do not know this.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Show {
    /// A picture of `flat/icons` for its strike.
    pub icon: String,
    /// The movement of its strike, by the name in its graph.
    pub clip: String,
    /// Seconds from its beginning until it hits, or lets go of what flies.
    pub after: f64,
    /// A prefab that flies to the target. Without one it hits at once.
    pub shot: String,
    /// Heard when it strikes.
    pub sound: String,
    /// Seen and heard where the strike lands. For a thing: when it breaks.
    pub effect: String,
    pub lands: String,
    /// `man`, `woman`, `brute` or `bones` of `sound/combat`. Without one it is silent.
    pub voice: String,
    /// How high its sign is, in metres.
    pub height: f32,
    /// It stands turned to any side, such as a rock.
    pub loose: bool,
    /// Changes to the prefab, as in a scene: `look.look.colors = { "#d93e43" = "#e0a030" }` is a yellow cape.
    pub look: Value,
}
impl Default for Show {
    fn default() -> Self {
        let none = String::new;
        let (icon, clip, shot, sound, effect, lands, voice) = (none(), none(), none(), none(), none(), none(), none());
        Self { icon, clip, after: 0.4, shot, sound, effect, lands, voice, height: 2., loose: false, look: json!({}) }
    }
}

/// One battle: `assets/battles/*.toml`. A new file is a new battle.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Field {
    pub name: String,
    /// What it is about, in one or two sentences.
    pub text: String,
    /// The kinds that stand at `1` to `6`. Without any it is every hero that there is.
    pub team: Vec<String>,
    /// A light such as `light-golden`, and what is far below: `sea`, or `clouds`.
    pub light: String,
    pub below: String,
    /// `fight`, `fight-dark` .., and a loop of `sound/ambience`, such as `ambience-meadow`.
    pub music: String,
    pub sounds: String,
    pub goal: Goal,
    /// The battle ends after so many rounds.
    pub rounds: i32,
    /// Three maps of the same size, the row that is furthest away first.
    pub ground: String,
    pub heights: String,
    pub things: String,
    /// More of them come up out of the ground.
    pub arrive: Vec<Arrive>,
    /// What is said when it begins.
    pub says: Vec<Say>,
    /// Sentences for somebody who has never played, one after the other.
    pub hints: Vec<Hint>,
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Arrive {
    pub round: i32,
    /// A letter from `A` to `H` in `things`.
    pub at: String,
    /// The name of a kind.
    pub who: String,
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Say {
    /// The name of a kind.
    pub who: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Hint {
    /// One or two lines, with keys in braces such as `{choose}`.
    pub text: String,
    /// It goes away when the player has done this.
    pub until: Until,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Until {
    Choose,
    Walk,
    Strike,
    #[default]
    End,
}

/// `assets/board.toml`: what makes a board a piece of a world. The cells themselves are the prefabs in `ground`.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Looks {
    /// How often something small lies on a cell, from 0 to 1, and what, by the name of the ground.
    #[reflect(min = 0, max = 1)]
    pub often: f64,
    pub small: BTreeMap<String, Vec<String>>,
    /// Hangs upside down under the board.
    pub under: Vec<String>,
    /// The camera: metres away for each cell, how far it looks down and to which side, and how much nearer it comes
    /// for a blow.
    pub far: f32,
    pub pitch: f32,
    pub yaw: f32,
    pub lean: f32,
    /// How much of the picture a wide page takes at the bottom, in parts of its height. The camera makes room for it.
    #[reflect(min = 0, max = 0.6)]
    pub bottom: f32,
    /// Seconds that somebody walks from one cell to the next.
    #[reflect(min = 0.1, max = 1)]
    pub walk: f64,
    /// Seconds of rest after something has happened, before the next one acts.
    #[reflect(min = 0, max = 2)]
    pub rest: f64,
    /// How much faster all of it goes while the key for it is held, or after a click.
    #[reflect(min = 1, max = 8)]
    pub fast: f64,
    /// The board behind the title: ours to the left of the menu, and theirs to the right.
    pub title: Field,
}

/// `assets/levels.toml`: how hard it is.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Levels {
    pub levels: Vec<Level>,
}
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Level {
    pub name: String,
    pub about: String,
    /// More health for the heroes, for the dead, and for the lanterns.
    pub ours: i32,
    pub theirs: i32,
    pub lanterns: i32,
    /// How often the dead do the best that they can think of, from 0 to 1.
    #[reflect(min = 0, max = 1)]
    pub clever: f64,
    /// How often in a battle a whole round can be taken back after a strike. A walk always can.
    pub rewinds: u32,
}

/// These kinds by their names, or all heroes if there is no name.
pub fn company(world: &World, team: &[String]) -> Vec<(String, Kind)> {
    let kinds = kinds(world);
    if team.is_empty() {
        return kinds.into_iter().filter(|(_, kind)| kind.is_hero()).collect();
    }
    team.iter().filter_map(|name| Some((name.clone(), kinds.get(name)?.clone()))).collect()
}

/// All kinds, by their names.
pub fn kinds(world: &World) -> BTreeMap<String, Kind> {
    world.files::<Kind>().iter().map(|(name, kind)| (name.to_string(), kind.clone())).collect()
}

/// Mistakes that no file shows alone: maps that do not fit, and names of what is not there.
pub fn check(world: &World) -> Vec<Fault> {
    let (kinds, battles) = (kinds(world), world.files::<Field>());
    let mut faults = Vec::new();
    let mut tell = |file: String, fault: Fault| faults.push(fault.at(file, 0));
    let nobody = |name: &str| {
        Fault::new(format!("there is no kind `{name}`")).fix(closest(name, kinds.keys().map(String::as_str)))
    };
    let team: Vec<(String, Kind)> =
        kinds.iter().filter(|(_, kind)| kind.is_hero()).map(|(a, b)| (a.clone(), b.clone())).collect();
    for (name, kind) in kinds.iter().filter(|(_, kind)| !kind.show.icon.is_empty()) {
        if !icons::NAMES.contains(&kind.show.icon.as_str()) {
            let fix = closest(&kind.show.icon, icons::NAMES.into_iter());
            tell(
                format!("assets/kinds/{name}.toml"),
                Fault::new(format!("there is no icon `{}`", kind.show.icon)).fix(fix),
            );
        }
    }
    for (name, field) in battles.iter() {
        let file = format!("assets/battles/{name}.toml");
        if let Err(fault) = Battle::new(field, &team, &kinds, &Level::default()) {
            tell(file.clone(), fault);
        }
        let named = field.says.iter().map(|say| &say.who).chain(&field.team);
        for who in named.filter(|who| !kinds.contains_key(*who)) {
            tell(file.clone(), nobody(who));
        }
        if let Goal::Fell(who) | Goal::Protect(who) | Goal::Escort(who) = &field.goal
            && !kinds.contains_key(who)
        {
            tell(file, nobody(who));
        }
    }
    if let Err(fault) = Battle::new(&LOOKS.title, &team, &kinds, &Level::default()) {
        tell("assets/board.toml".into(), fault);
    }
    faults
}
