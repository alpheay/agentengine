//! The numbers of `cards.toml`.
use agentengine_game::prelude::*;
use agentengine_game::ui::Icon;
use std::collections::BTreeMap;

pub static DATA: Tuning<Data> = Tuning::new("cards.toml", include_str!("../cards.toml"));

#[derive(Clone, Reflect)]
pub struct Data {
    pub rules: Rules,
    pub pieces: BTreeMap<String, Kind>,
    pub cards: BTreeMap<String, Card>,
    pub boards: Vec<Board>,
}

#[derive(Clone, Reflect)]
pub struct Rules {
    #[reflect(min = 1, max = 7)]
    pub hand: u32,
    #[reflect(min = 0)]
    pub move_cost: i32,
    #[reflect(min = 0)]
    pub burn: i32,
    #[reflect(min = 0)]
    pub crash: i32,
    #[reflect(min = 0)]
    pub cover: i32,
    pub night: u32,
}

#[derive(Clone, Reflect)]
pub struct Kind {
    pub name: String,
    pub letter: String,
    /// The prefab that shows it.
    pub art: String,
    #[reflect(default = 1.0)]
    pub size: f32,
    #[reflect(min = 1)]
    pub health: i32,
    #[reflect(min = 0, max = 20)]
    pub speed: i32,
    #[reflect(min = 0)]
    pub strength: i32,
    #[reflect(min = 1, max = 20)]
    pub reach: i32,
    pub about: String,
}

#[derive(Default, Clone, Copy, PartialEq, Debug, Reflect)]
pub enum Target {
    /// Somebody of the other side in reach, whom no wall hides.
    Enemy,
    /// One of the own side, wherever it stands.
    Friend,
    /// A cell in reach that is no rock.
    Cell,
    /// The same with nobody in it.
    Free,
    /// Where the piece can walk to.
    Walk,
    #[default]
    None,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
pub enum Ground {
    #[default]
    Plain,
    /// Two steps to walk into. No fire burns in it.
    Water,
    /// Nobody gets through, no arrow either.
    Rock,
    /// Like rock, but it falls down after a while.
    Wall,
    Fire,
    Thicket,
}

#[derive(Clone, Default, Reflect)]
#[reflect(default)]
pub struct Card {
    pub name: String,
    pub icon: Option<Icon>,
    #[reflect(min = 0)]
    pub cost: i32,
    pub target: Target,
    pub strength: bool,
    pub damage: i32,
    /// To everybody of the other side beside the target.
    pub splash: i32,
    pub push: i32,
    #[reflect(min = 0, max = 20)]
    pub reach: i32,
    pub shield: i32,
    pub heal: i32,
    pub walk: i32,
    pub draw: u32,
    pub ground: Option<Ground>,
    /// Rounds until the ground is as before. 0 is for ever.
    pub lasts: u32,
}
#[derive(Clone, Reflect)]
pub struct Board {
    pub name: String,
    pub about: String,
    /// The first row is the upper one.
    pub rows: Vec<String>,
    /// Of the light cells, the dark ones and their lower edge.
    pub colors: [Color; 3],
    #[reflect(default)]
    pub first: Vec<String>,
    pub you: Army,
    pub they: Army,
}

#[derive(Clone, Reflect)]
pub struct Army {
    #[reflect(min = 0)]
    pub energy: i32,
    /// How many ways to go on the computer keeps in mind.
    #[reflect(min = 1, max = 64, default = 4)]
    pub wits: usize,
    pub deck: BTreeMap<String, u32>,
}

impl Card {
    /// In words, from the numbers, so that the two never differ.
    pub fn text(&self, strength: Option<i32>) -> String {
        let mut parts = Vec::new();
        let far = if self.reach > 0 { format!(" up to {} cells away", self.reach) } else { " in reach".into() };
        if self.strength || self.damage > 0 {
            let hit = match strength {
                _ if !self.strength => self.damage.to_string(),
                Some(strength) => (strength + self.damage).to_string(),
                None if self.damage > 0 => format!("strength + {}", self.damage),
                None => "strength".into(),
            };
            parts.push(format!("Hit an enemy{far} for {hit}."));
        }
        if self.splash > 0 {
            parts.push(format!("{} to those beside it.", self.splash));
        }
        if self.push > 0 {
            parts.push(format!("Push it {} cells.", self.push));
        }
        if self.shield > 0 {
            parts.push(format!("A shield of {} until your next turn.", self.shield));
        }
        if self.heal > 0 {
            parts.push(format!("Heal {}.", self.heal));
        }
        if self.walk > 0 {
            parts.push(format!("Walk {} more cells.", self.walk));
        }
        if self.draw > 0 {
            parts.push(format!("Draw {} cards.", self.draw));
        }
        if let Some(ground) = self.ground {
            let what = match ground {
                Ground::Plain => "Clear a cell",
                Ground::Water => "Flood a cell",
                Ground::Rock => "Put a rock",
                Ground::Wall => "Raise a wall",
                Ground::Fire => "Set a cell on fire",
                Ground::Thicket => "Grow a thicket",
            };
            let time = if self.lasts > 0 { format!(" for {} rounds", self.lasts) } else { String::new() };
            parts.push(format!("{what}{far}{time}."));
        }
        parts.join(" ")
    }
}

impl Data {
    pub fn kind(&self, name: &str) -> &Kind {
        self.pieces.get(name).or_else(|| self.pieces.values().next()).expect("cards.toml has pieces")
    }
    pub fn card(&self, name: &str) -> &Card {
        self.cards.get(name).or_else(|| self.cards.values().next()).expect("cards.toml has cards")
    }
    pub fn board(&self, board: usize) -> &Board {
        self.boards.get(board).or(self.boards.last()).expect("cards.toml has boards")
    }
}
