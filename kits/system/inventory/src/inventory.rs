//! Things as files, and a bag for anybody: the hero, a chest, a merchant. What fits, what is worn and what is used are
//! plain functions of [`Bag`] that need no page. [`step`] does the rest of it in a world, [`ui`] is the page, and
//! [`bar`] what one sees of it in play.
use super::health::{self, Blow, Guard, Health};
use super::moves;
use super::pickup::{self, By, Pickup, Usable};
use agentengine_game::animation::{Animator, Attached};
use agentengine_game::canvas::{Canvas, Image};
use agentengine_game::prelude::*;
use agentengine_game::reflect::{Reader, find};
use agentengine_game::ui::{Align, Device, Justify, Key, Length, Pad, Response, Tone};
use agentengine_game::world::Files;
use agentengine_game::{Hidden, Spot};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

// ---------------------------------------------------------------------------------------------------- what a thing is

/// One kind of thing, from `assets/items/NAME.toml`. `prop/items` has 56 of them.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Item {
    /// What the player reads.
    pub name: String,
    /// One sentence about it.
    pub text: String,
    /// `weapon`, `ammunition`, `shield`, `wear`, `tool`, `potion`, `food`, `treasure`, `key`, `book`, or one of the game.
    /// The bag sorts by it.
    pub kind: String,
    /// How rare it is, from 0 to 4. It gives the colour of its name and place.
    #[reflect(max = 4)]
    pub rank: u32,
    /// The picture with its icon.
    pub icon: String,
    /// Column and row of the icon in that picture, in cells of 128 pixels. Without it the whole picture is the icon.
    pub cell: Option<[u32; 2]>,
    /// So many lie in one place.
    #[reflect(min = 1)]
    pub stack: u32,
    /// What a merchant asks for it, before his own prices.
    pub worth: u32,
    #[reflect(min = 0)]
    pub weight: f32,
    /// It is money or the like: the player has it in the purse, and it takes no place.
    pub purse: bool,
    /// What lies on the ground and hangs on whoever wears it. A prefab for a hand says itself on which bone, with
    /// `attached`.
    pub prefab: String,
    /// Another prefab for the hand, such as `arms/bow` with its `gun`, for games that have it.
    pub held: String,
    /// How the prefab lies in a hand of the ground, and in its icon.
    pub lies: Lies,

    /// Where it is worn: `hand`, `other`, `head`, `neck`, `back`, `feet`, `ring`, or a place of the game.
    pub place: String,
    /// It needs both hands.
    pub both: bool,
    /// The movements of whoever holds it, such as `fighter`, `archer`, `brute`. Empty leaves them their own.
    pub graph: String,
    /// Worn, it can be seen. Rings and boots are too small, or go through the feet.
    pub shows: bool,
    /// Points of one blow or shot.
    #[reflect(min = 0)]
    pub harm: f32,
    /// What it shoots, by the name of the file: `arrows`. Only as many as are in the bag.
    pub ammo: String,
    /// Fields of components of what is held: `with.blade = { thick = 0.2 }`.
    pub with: BTreeMap<String, Value>,
    /// Worn, it adds to numbers: `adds = { armour = 4 }`. Names: `armour`, `health`, `heals`, `guard`, `harm`, `speed`,
    /// `jump`, `places`, `carries`, or the path of any number, such as `player/luck`.
    pub adds: BTreeMap<String, f32>,
    /// Worn, it multiplies them: `times = { speed = 1.15 }`.
    pub times: BTreeMap<String, f32>,

    /// What happens when somebody uses it.
    pub used: Option<Used>,
    /// It opens bags and doors with this lock.
    pub opens: String,
    /// It is there again after it was used: a book, a flute, a master key.
    pub stays: bool,
    /// What the game wants to know besides.
    pub own: BTreeMap<String, Value>,
}

/// How a prefab lies.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Lies {
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: f32,
}
impl Default for Lies {
    fn default() -> Self {
        Self { position: Vec3::ZERO, rotation: Quat::IDENTITY, scale: 1. }
    }
}

/// What a thing does when it is used.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Used {
    /// The movement, such as `drink`. A figure without it only waits.
    pub play: String,
    pub sound: String,
    /// Of `assets/effects`, around whoever uses it.
    pub effect: String,
    /// How long it takes, in seconds. A bit after the middle it works.
    #[reflect(min = 0)]
    pub seconds: f32,
    /// Points of health that it gives, or takes.
    pub heal: f32,
    #[reflect(min = 0)]
    pub harm: f32,
    /// What it cures, such as `poison`.
    pub cures: Vec<String>,
    /// For so many seconds it changes numbers, as something worn does.
    #[reflect(min = 0)]
    pub lasts: f32,
    pub adds: BTreeMap<String, f32>,
    pub times: BTreeMap<String, f32>,
    /// It goes to [`Bag::knows`]: a spell, a recipe.
    pub teaches: String,
    /// A text to read.
    pub tells: String,
}

impl Default for Item {
    fn default() -> Self {
        Self {
            name: String::new(),
            text: String::new(),
            kind: String::new(),
            rank: 0,
            icon: ICONS.into(),
            cell: None,
            stack: 1,
            worth: 0,
            weight: 0.,
            purse: false,
            prefab: String::new(),
            held: String::new(),
            lies: Lies::default(),
            place: String::new(),
            both: false,
            graph: String::new(),
            shows: true,
            harm: 0.,
            ammo: String::new(),
            with: BTreeMap::new(),
            adds: BTreeMap::new(),
            times: BTreeMap::new(),
            used: None,
            opens: String::new(),
            stays: false,
            own: BTreeMap::new(),
        }
    }
}
impl Default for Used {
    fn default() -> Self {
        Self {
            play: String::new(),
            sound: String::new(),
            effect: String::new(),
            seconds: 0.8,
            heal: 0.,
            harm: 0.,
            cures: Vec::new(),
            lasts: 0.,
            adds: BTreeMap::new(),
            times: BTreeMap::new(),
            teaches: String::new(),
            tells: String::new(),
        }
    }
}

/// The picture with the icons of `prop/items`.
const ICONS: &str = "sprites/items.webp";
/// The names of the ranks, and their colours.
pub const RANKS: [(&str, u32); 5] =
    [("", 0x8f8474ff), ("Fine", 0x5d9e45ff), ("Rare", 0x3a86d6ff), ("Precious", 0xa055d8ff), ("Legendary", 0xe08a1fff)];
/// The kinds in the order in which a bag is sorted.
const KINDS: [&str; 10] =
    ["weapon", "ammunition", "shield", "wear", "tool", "potion", "food", "treasure", "key", "book"];

/// All files of `assets/items`: `inventory::items(&world).get("sword")`.
pub type Items = Files<Item>;
pub fn items(world: &World) -> Items {
    world.files()
}
/// What the file says, or a plain thing with nothing but its name.
pub fn item<'a>(items: &'a Items, name: &str) -> &'a Item {
    static PLAIN: LazyLock<Item> = LazyLock::new(Item::default);
    items.get(name).unwrap_or(&PLAIN)
}
/// `Healing Potion`. A file without a name has that of the file.
pub fn name(items: &Items, of: &str) -> String {
    let own = &item(items, of).name;
    if !own.is_empty() {
        return own.clone();
    }
    let mut words = of.replace(['-', '_'], " ");
    if let Some(first) = words.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    words
}

/// So many of one kind, in one place of a bag. In a file `"sword"` is enough for one.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default, text = "item")]
pub struct Thing {
    /// The name of its file. Empty is an empty place.
    pub item: String,
    pub count: u32,
    /// What only this one has, such as how worn it is. Such things do not lie on others.
    pub own: BTreeMap<String, Value>,
}
impl Default for Thing {
    fn default() -> Self {
        Self { item: String::new(), count: 1, own: BTreeMap::new() }
    }
}
impl Thing {
    pub fn new(item: impl Into<String>, count: u32) -> Self {
        Self { item: item.into(), count, own: BTreeMap::new() }
    }
    pub fn is_empty(&self) -> bool {
        self.item.is_empty() || self.count == 0
    }
    /// Both can lie in one place.
    fn is_like(&self, other: &Self) -> bool {
        self.item == other.item && self.own == other.own
    }
}

// ----------------------------------------------------------------------------------------------------------- the bag

/// Things in places, for anybody. The hero: `bag = { player = true, things = ["bread"], worn = { hand = "sword" } }`. A
/// chest: `bag = { title = "Old chest", places = 12, things = [{ item = "coin", count = 30 }, "ruby-ring"] }` and
/// `usable = { text = "Open" }`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Bag {
    /// The keys and the page belong to this one.
    pub player: bool,
    /// What the page calls it.
    pub title: String,
    /// One after the other, and `""` is an empty place.
    pub things: Vec<Thing>,
    /// How many places there are.
    pub places: u32,
    /// So much it carries, with what is worn. 0 is any weight.
    #[reflect(min = 0)]
    pub most_weight: f32,
    /// Only these go in, by name or kind: `["arrows", "potion"]`. Empty takes everything.
    pub only: Vec<String>,
    /// The places where something can be worn. `ring-2` takes what fits `ring`.
    pub wears: Vec<String>,
    /// What is worn, by place.
    pub worn: BTreeMap<String, Thing>,
    /// Money. Only the player has a purse, and whoever has something in it from the start.
    pub purse: BTreeMap<String, u32>,
    /// What the keys 1 to 9 use, by name.
    pub quick: Vec<String>,
    /// The quick place that the gamepad has chosen, from 0.
    pub chosen: u32,
    /// Something new goes on by itself where nothing is worn, and to an empty quick place.
    pub helps: bool,
    /// What was learned from things.
    pub knows: BTreeSet<String>,
    /// It only opens for whoever has a thing that `opens` this. Then it is open for good.
    pub lock: String,
    /// A part that is only seen while something is in the bag, such as the `gold` of a chest.
    pub heap: String,
    /// The world stands still while the page is open: see [`is_paused`].
    pub pauses: bool,

    /// What the page shows.
    #[reflect(live)]
    pub open: Open,
    /// The kinds of things that it shows, from 0 for all.
    #[reflect(live)]
    pub tab: u32,
    /// What this one wants. [`step`] does it.
    #[reflect(live)]
    pub wishes: Vec<Wish>,
    /// What came in, and what was refused, for a moment.
    #[reflect(live)]
    pub told: Vec<Told>,
    /// What is used right now.
    #[reflect(live)]
    pub doing: Option<Doing>,
    /// What was used and still works.
    #[reflect(live)]
    pub lasting: Vec<Lasting>,
    /// How far the figure on the page is turned to its left, in degrees. The mouse turns it.
    #[reflect(live, added)]
    pub turned: f64,
    #[reflect(memory)]
    pub now: Now,
}

impl Default for Bag {
    fn default() -> Self {
        Self {
            player: false,
            title: String::new(),
            things: Vec::new(),
            places: 24,
            most_weight: 0.,
            only: Vec::new(),
            wears: ["head", "neck", "back", "feet", "hand", "other", "ring", "ring-2"].map(str::to_owned).to_vec(),
            worn: BTreeMap::new(),
            purse: BTreeMap::new(),
            quick: Vec::new(),
            chosen: 0,
            helps: true,
            knows: BTreeSet::new(),
            lock: String::new(),
            heap: "gold".into(),
            pauses: false,
            open: Open::Shut,
            tab: 0,
            wishes: Vec::new(),
            told: Vec::new(),
            doing: None,
            lasting: Vec::new(),
            // What is in the right hand points out of the picture otherwise.
            turned: 28.,
            now: Now::default(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub enum Open {
    #[default]
    Shut,
    /// Only what one has.
    Own,
    /// Beside the bag of somebody or something else.
    With(Entity),
    /// The text of this thing.
    Reads(String),
}

/// Something that came in, or did not.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Told {
    pub item: String,
    pub count: u32,
    pub no: Option<No>,
    /// Ticks since then.
    pub ticks: u32,
}

#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Doing {
    pub item: String,
    pub ticks: u32,
    pub works: bool,
    /// What is seen in the hand meanwhile.
    pub shown: Option<Entity>,
}

#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Lasting {
    pub item: String,
    /// Seconds.
    pub left: f32,
}

/// What a [`Bag`] keeps in mind.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Now {
    /// What hangs on the figure, by place.
    held: BTreeMap<String, Held>,
    /// Numbers that things have changed.
    changed: Vec<Changed>,
    /// The movements of the figure without a weapon.
    graph: Option<String>,
    /// The height of the ground.
    floor: f32,
    /// Whether the names of all things were looked up.
    known: bool,
    /// What was wanted too early, and for how many ticks after that it still counts.
    later: Option<(String, u32)>,
    /// Where the mouse holds the picture of the figure, from 0 at its left to 1.
    #[reflect(added)]
    grip: Option<f64>,
}
#[derive(Clone, Debug, PartialEq, Reflect)]
struct Held {
    item: String,
    entity: Option<Entity>,
    /// Shots besides those in the magazine, as the gun has them, and ticks since the last one.
    spare: u32,
    calm: u32,
}
#[derive(Clone, Debug, PartialEq, Reflect)]
struct Changed {
    entity: Entity,
    path: String,
    /// Without all things.
    base: f64,
    wrote: f64,
    /// The component was not there before.
    made: bool,
}

/// Why something was not possible. [`No::text`] says it to the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum No {
    /// There is no place left.
    Room,
    /// It would be too much to carry.
    Heavy,
    /// This bag does not take such things.
    Kind,
    /// It cannot be worn there.
    Fits,
    /// Nothing can be done with it.
    Useless,
    /// It would do nothing now, such as to heal whoever is well.
    Needless,
    /// There is none of it.
    Nothing,
    /// The hands do something else.
    Busy,
    Locked,
    /// Not enough money.
    Money,
    /// It has to be taken up first.
    Empty,
}
impl No {
    pub fn text(self) -> &'static str {
        match self {
            Self::Room => "No room left",
            Self::Heavy => "Too heavy",
            Self::Kind => "That does not go in here",
            Self::Fits => "That does not go there",
            Self::Useless => "Nothing to do with it",
            Self::Needless => "Not needed now",
            Self::Nothing => "None left",
            Self::Busy => "Not now",
            Self::Locked => "Locked",
            Self::Money => "Not enough gold",
            Self::Empty => "Take something up first, or drag it here",
        }
    }
}

/// Where a thing is, seen from the player.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
pub enum At {
    /// A place in the own bag, from 0.
    Bag(u32),
    /// A place in the bag beside it.
    Other(u32),
    Worn(String),
    /// A quick place, from 0. It only names a thing.
    Quick(u32),
}

impl Bag {
    /// How many there are, without what is worn.
    pub fn count(&self, item: &str) -> u32 {
        let lie = self.things.iter().filter(|thing| thing.item == item).map(|thing| thing.count).sum::<u32>();
        lie + self.purse.get(item).copied().unwrap_or(0)
    }
    /// How many there are of each, by name, with money and without what is worn: for a task or a recipe.
    pub fn counts(&self) -> BTreeMap<String, u32> {
        let mut all = self.purse.clone();
        self.things.iter().for_each(|thing| *all.entry(thing.item.clone()).or_default() += thing.count);
        all.retain(|item, count| !item.is_empty() && *count > 0);
        all
    }
    /// The place where a thing is worn.
    pub fn wears_at(&self, item: &str) -> Option<&str> {
        self.worn.iter().find(|(_, thing)| thing.item == item).map(|(place, _)| place.as_str())
    }
    pub fn weight(&self, items: &Items) -> f32 {
        let all = self.things.iter().chain(self.worn.values()).filter(|thing| !thing.is_empty());
        all.map(|thing| item(items, &thing.item).weight * thing.count as f32).sum()
    }
    /// The thing in a place. [`At::Other`] is not here.
    pub fn at(&self, at: &At) -> Option<&Thing> {
        let found = match at {
            At::Bag(place) => self.things.get(*place as usize),
            At::Worn(place) => self.worn.get(place),
            At::Quick(place) => self.find(self.quick.get(*place as usize)?).and_then(|at| self.things.get(at as usize)),
            At::Other(_) => None,
        };
        found.filter(|thing| !thing.is_empty())
    }
    /// The first place with such a thing.
    pub fn find(&self, item: &str) -> Option<u32> {
        self.things.iter().position(|thing| thing.item == item && !thing.is_empty()).map(|place| place as u32)
    }
    /// Whether there are none at all.
    pub fn is_empty(&self) -> bool {
        self.things.iter().all(Thing::is_empty) && self.purse.values().all(|count| *count == 0)
    }

    /// Whether such a thing goes to the purse.
    fn is_money(&self, items: &Items, name: &str) -> bool {
        item(items, name).purse && (self.player || self.purse.contains_key(name))
    }
    fn takes_kind(&self, items: &Items, name: &str) -> bool {
        self.only.is_empty() || self.only.iter().any(|only| only == name || *only == item(items, name).kind)
    }
    /// How many more its weight allows.
    fn strength(&self, items: &Items, name: &str) -> u32 {
        let weight = item(items, name).weight;
        if self.most_weight <= 0. || weight <= 0. {
            return u32::MAX;
        }
        ((self.most_weight - self.weight(items) + 1e-3) / weight).max(0.) as u32
    }
    /// How many of a thing still fit in.
    pub fn room(&self, items: &Items, thing: &Thing) -> u32 {
        if !self.takes_kind(items, &thing.item) {
            return 0;
        }
        if self.is_money(items, &thing.item) {
            return u32::MAX;
        }
        let stack = item(items, &thing.item).stack.max(1);
        let free = (0..self.places as usize).map(|place| match self.things.get(place) {
            Some(own) if own.is_empty() => stack,
            Some(own) if own.is_like(thing) => stack.saturating_sub(own.count),
            Some(_) => 0,
            None => stack,
        });
        free.fold(0u32, u32::saturating_add).min(self.strength(items, &thing.item))
    }
    /// Why no more of it fit in.
    pub fn why_not(&self, items: &Items, thing: &Thing) -> No {
        match () {
            () if !self.takes_kind(items, &thing.item) => No::Kind,
            () if self.strength(items, &thing.item) == 0 => No::Heavy,
            () => No::Room,
        }
    }
    /// Put something in, first to others like it. Returns how many did not fit.
    pub fn put(&mut self, items: &Items, thing: Thing) -> u32 {
        if thing.is_empty() {
            return 0;
        }
        let mut left = thing.count.min(self.room(items, &thing));
        let rest = thing.count - left;
        if self.is_money(items, &thing.item) {
            *self.purse.entry(thing.item).or_default() += left;
            return rest;
        }
        let stack = item(items, &thing.item).stack.max(1);
        for own in self.things.iter_mut().filter(|own| !own.is_empty() && own.is_like(&thing)) {
            let more = left.min(stack.saturating_sub(own.count));
            (own.count, left) = (own.count + more, left - more);
        }
        for place in 0..self.places as usize {
            if left == 0 {
                break;
            }
            if self.things.get(place).is_none_or(Thing::is_empty) {
                let count = left.min(stack);
                *self.place(place) = Thing { count, ..thing.clone() };
                left -= count;
            }
        }
        rest + left
    }
    /// Take so many out, wherever they lie, or none of them.
    pub fn take(&mut self, item: &str, count: u32) -> Result<(), No> {
        if self.count(item) < count {
            return Err(No::Nothing);
        }
        let mut left = count;
        if let Some(own) = self.purse.get_mut(item) {
            let some = left.min(*own);
            (*own, left) = (*own - some, left - some);
        }
        for own in self.things.iter_mut().rev().filter(|own| own.item == item) {
            let some = left.min(own.count);
            (own.count, left) = (own.count - some, left - some);
        }
        self.tidy();
        Ok(())
    }
    /// Take so many out of one place. 0 is all of them.
    pub fn lift(&mut self, place: u32, count: u32) -> Result<Thing, No> {
        let own = self.things.get_mut(place as usize).filter(|own| !own.is_empty()).ok_or(No::Nothing)?;
        let count = if count == 0 { own.count } else { count.min(own.count) };
        let some = Thing { count, ..own.clone() };
        own.count -= count;
        self.tidy();
        Ok(some)
    }
    fn place(&mut self, place: usize) -> &mut Thing {
        if self.things.len() <= place {
            self.things.resize_with(place + 1, || Thing::new("", 0));
        }
        &mut self.things[place]
    }
    /// Empty places have no name, and there are none at the end.
    fn tidy(&mut self) {
        for own in self.things.iter_mut().filter(|own| own.is_empty()) {
            *own = Thing::new("", 0);
        }
        while self.things.last().is_some_and(Thing::is_empty) {
            self.things.pop();
        }
    }

    /// Move something to another place: into an empty one, onto others like it, or both change places.
    pub fn shift(&mut self, items: &Items, from: u32, to: u32, count: u32) -> Result<(), No> {
        if to >= self.places {
            return Err(No::Room);
        }
        if from == to {
            return Ok(());
        }
        let all = self.things.get(from as usize).map_or(0, |own| own.count);
        let some = self.lift(from, count)?;
        let stack = item(items, &some.item).stack.max(1);
        let there = self.place(to as usize);
        if there.is_empty() {
            *there = some;
        } else if there.is_like(&some) && there.count < stack {
            let more = some.count.min(stack - there.count);
            there.count += more;
            self.back(from, Thing { count: some.count - more, ..some });
        } else if some.count == all {
            let other = std::mem::replace(there, some);
            self.back(from, other);
        } else {
            self.back(from, some);
            return Err(No::Room);
        }
        self.tidy();
        Ok(())
    }
    /// Put something back where it was.
    fn back(&mut self, place: u32, thing: Thing) {
        let own = self.place(place as usize);
        if own.is_empty() {
            *own = thing;
        } else {
            own.count += thing.count;
        }
        self.tidy();
    }
    /// Half of them go to the first empty place.
    pub fn split(&mut self, place: u32) -> Result<(), No> {
        let half = self.things.get(place as usize).map_or(0, |own| own.count) / 2;
        if half == 0 {
            return Err(No::Nothing);
        }
        let free = (0..self.places as usize).find(|i| self.things.get(*i).is_none_or(Thing::is_empty));
        let free = free.ok_or(No::Room)?;
        *self.place(free) = self.lift(place, half)?;
        Ok(())
    }
    /// Like things lie together, and the best ones of each kind come first.
    pub fn sort(&mut self, items: &Items) {
        let mut all: Vec<Thing> = Vec::new();
        for thing in std::mem::take(&mut self.things).into_iter().filter(|thing| !thing.is_empty()) {
            match all.iter_mut().find(|own| own.is_like(&thing)) {
                Some(own) => own.count += thing.count,
                None => all.push(thing),
            }
        }
        let order = |thing: &Thing| {
            let own = item(items, &thing.item);
            let kind = KINDS.iter().position(|kind| *kind == own.kind).unwrap_or(KINDS.len());
            (kind, own.place.clone(), std::cmp::Reverse((own.rank, own.worth)), thing.item.clone())
        };
        all.sort_by_key(order);
        for thing in all {
            let stack = item(items, &thing.item).stack.max(1);
            let mut left = thing.count;
            while left > 0 {
                let count = left.min(stack);
                self.things.push(Thing { count, ..thing.clone() });
                left -= count;
            }
        }
    }

    /// Whether this can be worn in a place. `ring-2` is another place for a `ring`.
    pub fn fits(&self, items: &Items, name: &str, place: &str) -> bool {
        let own = &item(items, name).place;
        let kind = place.split_once('-').map_or(place, |(kind, _)| kind);
        !own.is_empty() && (own == place || own == kind) && self.wears.iter().any(|known| known == place)
    }
    /// Where it would be worn: in an empty place if there is one.
    pub fn place_for(&self, items: &Items, name: &str) -> Option<&str> {
        let all = || self.wears.iter().map(String::as_str).filter(|place| self.fits(items, name, place));
        all().find(|place| !self.worn.contains_key(*place)).or_else(|| all().next())
    }
    /// What is worn where this would go.
    pub fn rival(&self, items: &Items, name: &str) -> Option<&Thing> {
        self.worn.get(self.place_for(items, name)?)
    }
    /// Wear something from the bag. What was worn there comes into its place, and what needs both hands leaves the
    /// other one empty. Returns where it is worn.
    pub fn wear(&mut self, items: &Items, from: u32, to: Option<&str>) -> Result<String, No> {
        let name = self.at(&At::Bag(from)).ok_or(No::Nothing)?.item.clone();
        let place = match to {
            Some(place) => self.fits(items, &name, place).then_some(place),
            None => self.place_for(items, &name),
        };
        let place = place.ok_or(No::Fits)?.to_owned();
        let mut next = self.clone();
        let one = next.lift(from, 1)?;
        let mut off = vec![next.worn.remove(&place)];
        let hands = |thing: Option<&Thing>| thing.is_some_and(|thing| item(items, &thing.item).both);
        if place == "hand" && item(items, &name).both {
            off.push(next.worn.remove("other"));
        }
        if place == "other" && hands(next.worn.get("hand")) {
            off.push(next.worn.remove("hand"));
        }
        next.worn.insert(place.clone(), one);
        next.shrink(items, self)?;
        for thing in off.into_iter().flatten() {
            if next.things.get(from as usize).is_none_or(Thing::is_empty) && from < next.places {
                *next.place(from as usize) = thing;
            } else if next.put(items, thing) > 0 {
                return Err(No::Room);
            }
        }
        next.places = self.places;
        *self = next;
        Ok(place)
    }
    /// Take off what is worn, into this place or the first one.
    pub fn take_off(&mut self, items: &Items, place: &str, to: Option<u32>) -> Result<(), No> {
        let mut next = self.clone();
        let thing = next.worn.remove(place).ok_or(No::Nothing)?;
        next.shrink(items, self)?;
        let free = to.filter(|to| *to < next.places && next.things.get(*to as usize).is_none_or(Thing::is_empty));
        if let Some(to) = free {
            *next.place(to as usize) = thing;
        } else if next.put(items, thing) > 0 {
            return Err(No::Room);
        }
        next.places = self.places;
        *self = next;
        Ok(())
    }
    /// Without the backpack there are fewer places, and all things have to find one. The number itself follows in
    /// [`step`].
    fn shrink(&mut self, items: &Items, before: &Self) -> Result<(), No> {
        let more = |bag: &Self| -> f32 {
            bag.worn.values().filter_map(|thing| item(items, &thing.item).adds.get("places")).sum()
        };
        let places = (self.places as f32 + (more(self) - more(before)).min(0.)).max(0.) as u32;
        if places >= self.places {
            return Ok(());
        }
        self.places = places;
        let over = self.things.split_off((places as usize).min(self.things.len()));
        for thing in over {
            if self.put(items, thing) > 0 {
                return Err(No::Room);
            }
        }
        Ok(())
    }

    /// Numbers that worn things and effects add and multiply, by their names.
    fn effects(&self, items: &Items) -> BTreeMap<String, [f32; 2]> {
        let worn = self.worn.values().map(|thing| item(items, &thing.item)).map(|own| (&own.adds, &own.times));
        let lasting = self.lasting.iter().filter_map(|one| item(items, &one.item).used.as_ref());
        let mut all: BTreeMap<String, [f32; 2]> = BTreeMap::new();
        for (adds, times) in worn.chain(lasting.map(|used| (&used.adds, &used.times))) {
            for (name, by) in adds {
                all.entry(name.clone()).or_insert([0., 1.])[0] += by;
            }
            for (name, by) in times {
                all.entry(name.clone()).or_insert([0., 1.])[1] *= by;
            }
        }
        all
    }
    fn tell(&mut self, item: &str, count: u32, no: Option<No>) {
        // Ten coins one after the other are one line.
        match self.told.iter_mut().find(|told| told.item == item && told.no == no && told.ticks < 120) {
            Some(told) if no.is_none() => (told.count, told.ticks) = (told.count + count, told.ticks.min(12)),
            Some(told) => told.ticks = 0,
            None => self.told.push(Told { item: item.into(), count, no, ticks: 0 }),
        }
        if self.told.len() > 5 {
            self.told.remove(0);
        }
    }
}

/// Move something from one bag to another: `count` of what lies in a place, 0 for all. Without `to` it goes where there
/// is room. Into a place with something else both change places. Returns how many went over.
pub fn pass(from: &mut Bag, to: &mut Bag, items: &Items, place: u32, into: Option<u32>, count: u32) -> Result<u32, No> {
    let own = from.at(&At::Bag(place)).ok_or(No::Nothing)?.clone();
    let count = if count == 0 { own.count } else { count.min(own.count) };
    let some = Thing { count, ..own.clone() };
    let there = into.filter(|_| !to.is_money(items, &own.item));
    let there = there.and_then(|into| Some((into, to.at(&At::Bag(into))?.clone())));
    if let Some((into, there)) = there.filter(|(_, there)| !there.is_like(&some)) {
        if count < own.count || !to.takes_kind(items, &own.item) || !from.takes_kind(items, &there.item) {
            return Err(if count < own.count { No::Room } else { No::Kind });
        }
        let (mut a, mut b) = (from.clone(), to.clone());
        a.lift(place, 0)?;
        b.lift(into, 0)?;
        if b.strength(items, &own.item) < own.count || a.strength(items, &there.item) < there.count {
            return Err(No::Heavy);
        }
        if a.is_money(items, &there.item) {
            a.put(items, there);
        } else {
            *a.place(place as usize) = there;
        }
        *b.place(into as usize) = own;
        (*from, *to) = (a, b);
        return Ok(count);
    }
    let fits = to.room(items, &some).min(count);
    if fits == 0 {
        return Err(to.why_not(items, &some));
    }
    let free = into.filter(|into| *into < to.places && to.at(&At::Bag(*into)).is_none());
    match free.filter(|_| !to.is_money(items, &own.item)) {
        Some(into) => *to.place(into as usize) = Thing { count: fits, ..some },
        None => {
            to.put(items, Thing { count: fits, ..some });
        }
    }
    from.lift(place, fits)?;
    Ok(fits)
}

// -------------------------------------------------------------------------------------------------------- the wishes

/// What somebody does with a bag. The page, the keys, an agent and a test all send the same.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Wish {
    /// Open the own bag, or shut whatever is open.
    Open,
    Shut,
    /// Look into this bag, such as a chest.
    Into(Entity),
    /// Wear it, take it off, eat it, read it: what this thing is for.
    Use(At),
    /// The same with a quick place, from 0.
    Quick(u32),
    /// The gamepad goes so many quick places on.
    Choose(i32),
    /// Drag something: `count` of it, 0 for all.
    Move {
        from: At,
        to: At,
        count: u32,
    },
    /// Half of them to an empty place.
    Split(u32),
    /// Onto the ground.
    Drop {
        from: At,
        count: u32,
    },
    /// The button for that, with nothing in the hand.
    DropNothing,
    /// The quick way: to the bag beside it, or back from there.
    Send(At),
    /// Everything that is in the bag beside it.
    TakeAll,
    Sort,
    /// Show only things of some kinds: all, gear, supplies, other.
    Tab(u32),
    /// Turn the figure on the page: the mouse holds it here, from 0 at the left of its picture to 1, or lets it go.
    Turn(Option<f64>),
}

impl Wish {
    /// Adds the keys that the game does not have yet: `bag` with Tab or I, 1 to 9, and the cross of a gamepad for the
    /// quick places.
    pub fn keys(bindings: &mut Bindings) {
        if !bindings.actions().contains_key("quick-left") {
            // The quick places need the cross. Whoever walks with it too keeps the stick.
            for way in ["pad left", "pad up"] {
                bindings.free(way);
            }
        }
        // The journal of `system/quest` has the button of the bag, in a game without one.
        let is_its = |keys: &Vec<String>| keys.iter().any(|key| key == "pad select");
        if bindings.actions().get("journal").is_some_and(is_its) && bindings.free("pad down") {
            bindings.action("journal", ["j", "pad down"]);
        }
        let mut add = |name: &str, sources: &[&str], label: &str| {
            if bindings.actions().contains_key(name) {
                return;
            }
            match sources {
                [one, two, three] => bindings.action(name, [one, two, three]),
                [one, ..] => bindings.action(name, [one]),
                [] => return,
            };
            bindings.label(name, label);
        };
        add("bag", &["tab", "i", "pad select"], "Bag");
        for number in 1..=9 {
            add(&format!("quick-{number}"), &[&number.to_string()], &format!("Quick place {number}"));
        }
        add("quick-left", &["pad left"], "Quick place to the left");
        add("quick-right", &["pad right"], "Quick place to the right");
        add("quick-use", &["pad up"], "Use the quick place");
    }
    /// What the player presses in play. The page sends its own wishes.
    pub fn read(world: &World, input: &Controls) -> Vec<Self> {
        let Some((_, bag)) = player(world) else { return Vec::new() };
        let mut all = Vec::new();
        if input.pressed("bag") {
            all.push(Self::Open);
        }
        if bag.open == Open::Shut {
            let numbers = (0..9).filter(|number| input.pressed(&format!("quick-{}", number + 1)));
            all.extend(numbers.map(Self::Quick));
            for (name, way) in [("quick-left", -1), ("quick-right", 1)] {
                if input.pressed(name) {
                    all.push(Self::Choose(way));
                }
            }
            if input.pressed("quick-use") {
                all.push(Self::Quick(bag.chosen));
            }
        }
        all
    }
    /// To the bag of the player. For anybody else: `bag.wishes.push(wish)`.
    pub fn give(&self, world: &mut World) {
        let who = player(world).map(|(who, _)| who);
        if let Some(bag) = who.and_then(|who| world.get_mut::<Bag>(who)) {
            bag.wishes.push(self.clone());
        }
    }
}

/// Whoever has the bag of the player.
pub fn player(world: &World) -> Option<(Entity, &Bag)> {
    world.all::<Bag>().find(|(_, bag)| bag.player)
}
/// Whether a page is open. The mouse is for the page then, and the hero stands still.
pub fn is_open(world: &World) -> bool {
    player(world).is_some_and(|(_, bag)| bag.open != Open::Shut)
}
/// Whether the world waits meanwhile: `if inventory::is_paused(&self.world) { inventory::step(..); return; }`.
pub fn is_paused(world: &World) -> bool {
    player(world).is_some_and(|(_, bag)| bag.open != Open::Shut && bag.pauses)
}

/// Something happened with a thing.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Done {
    pub who: Entity,
    pub what: Deed,
    /// The name of its file, or empty.
    pub item: String,
    pub count: u32,
    /// The other bag.
    pub with: Option<Entity>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Deed {
    /// It came from the ground or out of another bag.
    Got,
    /// It went into another bag.
    Gave,
    Dropped,
    Wore,
    TookOff,
    /// It worked: whoever drank it is healed now.
    Used,
    /// What it did for a while is over.
    Ended,
    Opened,
    Shut,
    Refused(No),
}

pub fn types(types: &mut Types) {
    types.files::<Item>("items").add::<Bag>();
}

// ---------------------------------------------------------------------------------------------------------- the step

/// Once in each step, after `step.physics`. It is `pickup::step` too, so leave that out. Tells what has happened.
pub fn step<C>(world: &mut World, step: &mut Step<C>) -> Vec<Done> {
    let mut work = Work { items: items(world), paused: is_paused(world), step, done: Vec::new() };
    work.dress(world);
    if !work.paused {
        for taken in pickup::step(world, work.step) {
            work.get(world, &taken);
        }
    }
    let all: Vec<Entity> = world.all::<Bag>().map(|(who, _)| who).collect();
    for &it in &all {
        // A merchant answers with his wares.
        if world.has::<Usable>(it)
            && world.component(it, "shop").is_none()
            && let Some(who) = pickup::answer(world, it)
            && let Some(bag) = world.get_mut::<Bag>(who)
        {
            bag.wishes.push(Wish::Into(it));
        }
    }
    for &who in &all {
        for wish in std::mem::take(&mut world.get_mut::<Bag>(who).unwrap().wishes) {
            work.grant(world, who, &wish);
        }
    }
    let waits = work.paused || work.step.is_frozen(world);
    for &who in &all {
        heap(world, who);
        work.go_on(world, who, waits);
        work.hold(world, who);
        work.numbers(world, who);
        if !waits {
            work.load(world, who);
        }
    }
    work.done
}

/// Give somebody a thing, for a reward or a talk. What there is no room for lies before them on the ground.
pub fn give<C>(world: &mut World, step: &mut Step<C>, who: Entity, item: &str, count: u32) -> u32 {
    let items = items(world);
    let Some(mut bag) = world.get::<Bag>(who).cloned() else { return 0 };
    let rest = bag.put(&items, Thing::new(item, count));
    bag.tell(item, count, None);
    if bag.helps {
        help(&mut bag, &items, item);
    }
    *world.get_mut::<Bag>(who).unwrap() = bag;
    if rest > 0 {
        throw(world, step, who, &Thing::new(item, rest));
    }
    count - rest
}

/// All that somebody has jumps out of the bag and lies around: for a chest that breaks, or an enemy who fell.
pub fn spill<C>(world: &mut World, step: &mut Step<C>, who: Entity) -> Vec<Entity> {
    let Some(bag) = world.get_mut::<Bag>(who) else { return Vec::new() };
    let money = std::mem::take(&mut bag.purse).into_iter();
    let things = std::mem::take(&mut bag.things).into_iter().chain(std::mem::take(&mut bag.worn).into_values());
    let all: Vec<(String, u32)> = things.map(|thing| (thing.item, thing.count)).chain(money).collect();
    let all: Vec<(String, u32)> = all.into_iter().filter(|(item, count)| !item.is_empty() && *count > 0).collect();
    let from = spot(world, who, 0.);
    pickup::scatter(world, step, &all, from, step.tick.0)
}

/// An empty chest looks empty.
fn heap(world: &mut World, who: Entity) {
    let bag = world.get::<Bag>(who).unwrap();
    if bag.player || bag.heap.is_empty() {
        return;
    }
    let is_there = |part: &Entity| world.name(*part).is_some_and(|own| own.rsplit('.').next() == Some(&bag.heap));
    let Some(part) = world.children(who).iter().copied().find(is_there) else { return };
    match (bag.is_empty(), world.has::<Hidden>(part)) {
        (true, false) => drop(world.insert(part, Hidden)),
        (false, true) => drop(world.remove::<Hidden>(part)),
        _ => {}
    }
}

/// Where somebody stands, and so many metres before them.
fn spot(world: &World, who: Entity, ahead: f64) -> Spot {
    if let Some(place) = world.get::<Transform2>(who) {
        return Spot::Flat(place.position + Vec2::new(ahead as f32, 0.));
    }
    let place = world.global(who);
    let floor = world.get::<Bag>(who).map_or(place.origin.y, |bag| bag.now.floor);
    let at = place.origin - place.basis.z().normalized() * ahead;
    // Whoever jumps lets it fall to where they jumped from.
    let y = if (floor - at.y).abs() < 2.5 { floor.min(at.y) } else { at.y };
    Spot::Space(Vec3::new(at.x, y, at.z))
}
fn throw<C>(world: &mut World, step: &mut Step<C>, who: Entity, thing: &Thing) {
    let hand = match spot(world, who, 0.25) {
        Spot::Space(at) => Spot::Space(at + Vec3::UP),
        flat => flat,
    };
    let there = spot(world, who, 0.95);
    let lies = pickup::throw(world, step, &thing.item, thing.count, [hand, there], Some(who));
    if let Some(own) = lies.and_then(|lies| world.get_mut::<Pickup>(lies)) {
        own.own.clone_from(&thing.own);
    }
}

/// Whether it is eaten, drunk or read, and not worn.
fn item_is_used(items: &Items, name: &str) -> bool {
    let own = item(items, name);
    own.used.is_some() && own.place.is_empty()
}

/// Wear something new where nothing is, and lay it to a key.
fn help(bag: &mut Bag, items: &Items, name: &str) {
    let own = item(items, name);
    let free = bag.place_for(items, name).filter(|place| !bag.worn.contains_key(*place)).map(str::to_owned);
    let hands = |place: &str| bag.worn.get(place).is_some_and(|thing| item(items, &thing.item).both);
    let disturbs = own.both && bag.worn.contains_key("other") || own.place == "other" && hands("hand");
    if let (Some(place), false, Some(from)) = (free, disturbs, bag.find(name)) {
        let _ = bag.wear(items, from, Some(&place));
    }
    let is_quick = matches!(own.place.as_str(), "hand" | "other") && own.kind != "shield"
        || own.used.as_ref().is_some_and(|used| used.tells.is_empty() && used.teaches.is_empty());
    if is_quick
        && !bag.quick.iter().any(|known| known == name)
        && let Some(free) = (0..9).find(|i| bag.quick.get(*i).is_none_or(String::is_empty))
    {
        pin(bag, name, free);
    }
}
fn pin(bag: &mut Bag, name: &str, to: usize) {
    if to >= 9 {
        return;
    }
    if bag.quick.len() <= to {
        bag.quick.resize(to + 1, String::new());
    }
    // Two of the same change places.
    let there = std::mem::take(&mut bag.quick[to]);
    if let Some(before) = bag.quick.iter().position(|known| known == name && !name.is_empty()) {
        bag.quick[before] = there;
    }
    bag.quick[to] = name.into();
}

struct Work<'a, 'b, C> {
    items: Items,
    paused: bool,
    step: &'a mut Step<'b, C>,
    done: Vec<Done>,
}

impl<C> Work<'_, '_, C> {
    fn tell(&mut self, who: Entity, what: Deed, item: &str, count: u32, with: Option<Entity>) {
        self.done.push(Done { who, what, item: item.into(), count, with });
    }
    fn sound(&mut self, world: &World, who: Entity, name: &str) {
        match world.get::<Transform2>(who) {
            _ if name.is_empty() => {}
            Some(place) => drop(self.step.sound(name, place.position)),
            None => drop(self.step.sound(name, world.global(who).origin)),
        }
    }

    /// Things on the ground look like their files say.
    fn dress(&mut self, world: &mut World) {
        let new = world.all::<Pickup>().filter(|(_, own)| own.rest.is_none() && own.look.is_empty());
        let new: Vec<(Entity, String)> = new.map(|(thing, own)| (thing, own.what.clone())).collect();
        for (thing, what) in new {
            let Some(own) = self.items.get(&what) else { continue };
            let has_look = pickup::shown(world, thing) != thing;
            let rank = Color::hex(RANKS[own.rank.min(4) as usize].1);
            for part in world.children(thing).to_vec() {
                if let Some(shine) = world.get_mut::<Emitter>(part)
                    && shine.tint == Color::WHITE
                {
                    shine.tint = if own.rank == 0 { Color::hex(0xffe9b8ff) } else { rank.lerp(Color::WHITE, 0.25) };
                }
            }
            if let Some(usable) = world.get_mut::<Usable>(thing)
                && usable.name.is_empty()
            {
                usable.name = name(&self.items, &what);
            } else if world.get::<Pickup>(thing).unwrap().by == By::Hand && !world.has::<Usable>(thing) {
                let at = Vec3::new(0., world.get::<Pickup>(thing).unwrap().height, 0.);
                let name = name(&self.items, &what);
                world.insert(thing, Usable { text: "Take".into(), name, reach: 1.5, at, ..Usable::default() });
            }
            let flat = world.has::<Transform2>(thing);
            if flat && !has_look && own.icon == ICONS {
                let label = world.name(thing).map_or("thing".into(), |own| format!("{own}.thing"));
                let seen = world.spawn(&label);
                let sprite = Sprite {
                    image: ICONS.into(),
                    frame: agentengine_game::sprite::Frame::Name(what.clone()),
                    ..Sprite::default()
                };
                world.with(seen, Transform2::default()).with(seen, sprite);
                let _ = world.attach(seen, Some(thing));
            }
            let pickup = world.get_mut::<Pickup>(thing).unwrap();
            if !flat && !has_look {
                let Lies { position, rotation, scale } = own.lies;
                (pickup.look, pickup.lies) =
                    (own.prefab.clone(), Transform { position, rotation, scale: Vec3::splat(scale) });
            }
            if pickup.sound == "pick-up" {
                let sound = if own.purse { "coin" } else { ["", "gem"][usize::from(own.kind == "treasure")] };
                if !sound.is_empty() {
                    pickup.sound = sound.into();
                }
            }
        }
    }

    /// Something was taken from the ground.
    fn get(&mut self, world: &mut World, taken: &pickup::Taken) {
        let Some(mut bag) = world.get::<Bag>(taken.who).cloned() else {
            return self.tell(taken.who, Deed::Got, &taken.what, taken.count, None);
        };
        let thing = Thing { item: taken.what.clone(), count: taken.count, own: taken.own.clone() };
        let no = bag.why_not(&self.items, &thing);
        let rest = bag.put(&self.items, thing);
        if rest < taken.count {
            bag.tell(&taken.what, taken.count - rest, None);
            self.tell(taken.who, Deed::Got, &taken.what, taken.count - rest, None);
            if bag.helps {
                help(&mut bag, &self.items, &taken.what);
            }
        }
        if rest > 0 {
            bag.tell(&taken.what, rest, Some(no));
            self.tell(taken.who, Deed::Refused(no), &taken.what, rest, None);
            pickup::refuse(world, taken, rest);
        }
        *world.get_mut::<Bag>(taken.who).unwrap() = bag;
    }

    /// Do what somebody wants, or tell why not.
    fn grant(&mut self, world: &mut World, who: Entity, wish: &Wish) {
        let Some(mut bag) = world.get::<Bag>(who).cloned() else { return };
        let before = bag.clone();
        let item = match wish {
            Wish::Use(at) | Wish::Move { from: at, .. } | Wish::Drop { from: at, .. } | Wish::Send(at) => {
                self.other(world, &bag, at).map_or(String::new(), |thing| thing.item)
            }
            Wish::Quick(number) => bag.quick.get(*number as usize).cloned().unwrap_or_default(),
            _ => String::new(),
        };
        if let Err(no) = self.wish(world, who, &mut bag, wish, &item) {
            bag = before;
            let waits = matches!(wish, Wish::Use(_) | Wish::Quick(_)) && item_is_used(&self.items, &item);
            if no == No::Busy && waits && !self.paused {
                world.get_mut::<Bag>(who).unwrap().now.later = Some((item, 40));
                return;
            }
            self.refuse(who, &mut bag, &item, no);
        }
        if let Some(own) = world.get_mut::<Bag>(who) {
            *own = bag;
        }
    }
    fn refuse(&mut self, who: Entity, bag: &mut Bag, item: &str, no: No) {
        bag.tell(item, 0, Some(no));
        self.tell(who, Deed::Refused(no), item, 0, None);
        if bag.player {
            self.step.sound(if no == No::Locked { "door-locked" } else { "refuse" }, ());
        }
    }
    /// The thing that a wish means, also in the other bag.
    fn other(&self, world: &World, bag: &Bag, at: &At) -> Option<Thing> {
        match (at, &bag.open) {
            (At::Other(place), Open::With(other)) => world.get::<Bag>(*other)?.at(&At::Bag(*place)).cloned(),
            _ => bag.at(at).cloned(),
        }
    }

    fn wish(&mut self, world: &mut World, who: Entity, bag: &mut Bag, wish: &Wish, name: &str) -> Result<(), No> {
        let items = self.items.clone();
        match wish {
            Wish::Open if bag.open == Open::Shut => {
                bag.open = Open::Own;
                self.tell(who, Deed::Opened, "", 0, None);
                self.quietly(bag, "open");
            }
            Wish::Open | Wish::Shut => self.shut(world, who, bag),
            Wish::Into(it) => self.look_into(world, who, bag, *it)?,
            Wish::Quick(number) => {
                bag.chosen = (*number).min(8);
                if let Some(place) = bag.wears_at(name).map(str::to_owned) {
                    return self.wish(world, who, bag, &Wish::Use(At::Worn(place)), name);
                }
                let place = bag.find(name).ok_or(No::Nothing)?;
                self.wish(world, who, bag, &Wish::Use(At::Bag(place)), name)?;
            }
            Wish::Choose(way) => bag.chosen = (bag.chosen as i32 + way).rem_euclid(9) as u32,
            Wish::Use(At::Quick(number)) => return self.wish(world, who, bag, &Wish::Quick(*number), name),
            Wish::Use(At::Other(place)) => return self.wish(world, who, bag, &Wish::Send(At::Other(*place)), name),
            Wish::Use(At::Worn(place)) => {
                self.keep_shots(world, bag, place);
                bag.take_off(&items, place, None)?;
                self.tell(who, Deed::TookOff, name, 1, None);
                self.quietly(bag, "put-down");
            }
            Wish::Use(At::Bag(place)) => {
                let own = item(&items, name);
                if own.name.is_empty() && own.kind.is_empty() && !items.contains_key(name) {
                    return Err(No::Useless);
                }
                if bag.place_for(&items, name).is_some() {
                    self.wear(world, who, bag, *place, None)?;
                } else {
                    self.use_up(world, who, bag, name)?;
                }
            }
            Wish::Move { from, to, count } => self.drag(world, who, bag, (from, to, *count), name)?,
            Wish::Split(place) => {
                bag.split(*place)?;
                self.quietly(bag, "put-down");
            }
            Wish::Drop { from, count } => {
                let thing = match from {
                    At::Bag(place) => bag.lift(*place, *count)?,
                    At::Worn(place) => {
                        self.keep_shots(world, bag, place);
                        let mut next = bag.clone();
                        let thing = next.worn.remove(place).ok_or(No::Nothing)?;
                        next.shrink(&items, bag)?;
                        next.places = bag.places;
                        *bag = next;
                        thing
                    }
                    At::Quick(place) => {
                        pin(bag, "", *place as usize);
                        return Ok(());
                    }
                    At::Other(_) => return Err(No::Nothing),
                };
                throw(world, self.step, who, &thing);
                self.sound(world, who, "put-down");
                self.tell(who, Deed::Dropped, &thing.item, thing.count, None);
            }
            Wish::DropNothing => return Err(No::Empty),
            Wish::Send(at) => match (at, bag.open.clone()) {
                (At::Bag(place), Open::With(other)) => self.pass(world, who, bag, other, (true, *place, None, 0))?,
                (At::Other(place), Open::With(other)) => self.pass(world, who, bag, other, (false, *place, None, 0))?,
                _ => self.wish(world, who, bag, &Wish::Use(at.clone()), name)?,
            },
            Wish::TakeAll => self.take_all(world, who, bag)?,
            Wish::Tab(tab) => bag.tab = *tab,
            Wish::Turn(at) => {
                let way = at.zip(bag.now.grip).map_or(0., |(at, was)| at - was);
                bag.turned = (bag.turned + way * 240. + 180.).rem_euclid(360.) - 180.;
                bag.now.grip = *at;
            }
            Wish::Sort => {
                bag.sort(&items);
                self.quietly(bag, "tick");
            }
        }
        Ok(())
    }
    /// A sound of the page, for the player alone.
    fn quietly(&mut self, bag: &Bag, name: &str) {
        if bag.player {
            self.step.sound(name, ()).volume = 0.7;
        }
    }

    fn wear(&mut self, world: &World, who: Entity, bag: &mut Bag, from: u32, to: Option<&str>) -> Result<(), No> {
        if bag.doing.is_some() {
            return Err(No::Busy);
        }
        let name = bag.at(&At::Bag(from)).ok_or(No::Nothing)?.item.clone();
        self.keep_shots(world, bag, "hand");
        let place = bag.wear(&self.items, from, to)?;
        self.tell(who, Deed::Wore, &name, 1, None);
        self.quietly(bag, if matches!(place.as_str(), "ring" | "ring-2" | "neck") { "keys" } else { "pick-up" });
        Ok(())
    }

    fn drag(
        &mut self,
        world: &mut World,
        who: Entity,
        bag: &mut Bag,
        (from, to, count): (&At, &At, u32),
        name: &str,
    ) -> Result<(), No> {
        let items = self.items.clone();
        let with = if let Open::With(other) = bag.open { Some(other) } else { None };
        match (from, to) {
            (At::Bag(from), At::Bag(to)) => bag.shift(&items, *from, *to, count)?,
            (At::Bag(from), At::Worn(to)) => return self.wear(world, who, bag, *from, Some(to)),
            (At::Worn(from), At::Bag(to)) => {
                self.keep_shots(world, bag, from);
                let there = bag.at(&At::Bag(*to)).map(|thing| thing.item.clone());
                if there.is_some_and(|there| bag.fits(&items, &there, from)) {
                    return self.wear(world, who, bag, *to, Some(from));
                }
                bag.take_off(&items, from, Some(*to))?;
                self.tell(who, Deed::TookOff, name, 1, None);
            }
            (At::Worn(from), At::Worn(to)) => {
                let there = bag.worn.get(to).map(|thing| thing.item.clone());
                if !bag.fits(&items, name, to) || there.is_some_and(|there| !bag.fits(&items, &there, from)) {
                    return Err(No::Fits);
                }
                let one = bag.worn.remove(from).ok_or(No::Nothing)?;
                if let Some(other) = bag.worn.insert(to.clone(), one) {
                    bag.worn.insert(from.clone(), other);
                }
            }
            (At::Quick(from), At::Quick(to)) => {
                let name = bag.quick.get(*from as usize).cloned().unwrap_or_default();
                pin(bag, &name, *to as usize);
            }
            (_, At::Quick(to)) if !name.is_empty() => pin(bag, name, *to as usize),
            (At::Quick(from), _) => pin(bag, "", *from as usize),
            (At::Bag(place), At::Other(to)) => {
                let other = with.ok_or(No::Nothing)?;
                return self.pass(world, who, bag, other, (true, *place, Some(*to), count));
            }
            (At::Other(place), At::Bag(to)) => {
                let other = with.ok_or(No::Nothing)?;
                return self.pass(world, who, bag, other, (false, *place, Some(*to), count));
            }
            (At::Worn(from), At::Other(to)) => {
                self.keep_shots(world, bag, from);
                bag.take_off(&items, from, None)?;
                let place = bag.find(name).ok_or(No::Nothing)?;
                return self.pass(world, who, bag, with.ok_or(No::Nothing)?, (true, place, Some(*to), 0));
            }
            (At::Other(place), At::Worn(to)) => {
                if !bag.fits(&items, name, to) {
                    return Err(No::Fits);
                }
                let other = with.ok_or(No::Nothing)?;
                let (before, told) = (world.get::<Bag>(other).cloned(), self.done.len());
                self.pass(world, who, bag, other, (false, *place, None, 1))?;
                if bag.worn.get(to).is_some_and(|worn| worn.item == name) {
                    return Ok(());
                }
                let from = bag.find(name).ok_or(No::Nothing)?;
                let worn = self.wear(world, who, bag, from, Some(to));
                if let (Err(_), Some(before)) = (worn, before) {
                    self.done.truncate(told);
                    *world.get_mut::<Bag>(other).unwrap() = before;
                }
                return worn;
            }
            (At::Other(from), At::Other(to)) => {
                let other = with.and_then(|other| world.get_mut::<Bag>(other)).ok_or(No::Nothing)?;
                other.shift(&items, *from, *to, count)?;
            }
            _ => return Err(No::Fits),
        }
        self.quietly(bag, "put-down");
        Ok(())
    }

    /// Between the bag of the player and the one beside it: whether the thing leaves, from where, to where, how many.
    fn pass(
        &mut self,
        world: &mut World,
        who: Entity,
        bag: &mut Bag,
        other: Entity,
        (leaves, place, into, count): (bool, u32, Option<u32>, u32),
    ) -> Result<(), No> {
        let there = world.get_mut::<Bag>(other).ok_or(No::Nothing)?;
        let own = if leaves { bag.at(&At::Bag(place)) } else { there.at(&At::Bag(place)) };
        let name = own.ok_or(No::Nothing)?.item.clone();
        let (from, to) = if leaves { (&mut *bag, there) } else { (there, &mut *bag) };
        let went = pass(from, to, &self.items, place, into, count)?;
        if !leaves && bag.helps {
            help(bag, &self.items, &name);
        }
        self.tell(who, if leaves { Deed::Gave } else { Deed::Got }, &name, went, Some(other));
        let is_money = item(&self.items, &name).purse;
        self.quietly(bag, if is_money { "coins" } else { "put-down" });
        Ok(())
    }
    fn take_all(&mut self, world: &mut World, who: Entity, bag: &mut Bag) -> Result<(), No> {
        let Open::With(other) = bag.open else { return Err(No::Nothing) };
        let there = world.get_mut::<Bag>(other).ok_or(No::Nothing)?;
        let mut came = Vec::new();
        let mut why = No::Nothing;
        for (item, count) in std::mem::take(&mut there.purse) {
            let rest = bag.put(&self.items, Thing::new(item.clone(), count));
            there.purse.insert(item.clone(), rest);
            came.push((item, count - rest));
        }
        for place in 0..there.things.len() as u32 {
            let Some(name) = there.at(&At::Bag(place)).map(|thing| thing.item.clone()) else { continue };
            match pass(there, bag, &self.items, place, None, 0) {
                Ok(count) => came.push((name, count)),
                Err(no) => why = no,
            }
        }
        let is_empty = there.is_empty();
        came.retain(|(_, count)| *count > 0);
        if came.is_empty() {
            return Err(why);
        }
        for (name, count) in came {
            self.tell(who, Deed::Got, &name, count, Some(other));
            bag.tell(&name, count, None);
            if bag.helps {
                help(bag, &self.items, &name);
            }
        }
        self.quietly(bag, "coins");
        if is_empty {
            self.shut(world, who, bag);
        }
        Ok(())
    }

    fn look_into(&mut self, world: &mut World, who: Entity, bag: &mut Bag, it: Entity) -> Result<(), No> {
        let there = world.get::<Bag>(it).ok_or(No::Nothing)?;
        if !there.lock.is_empty() {
            let opens = |thing: &&Thing| item(&self.items, &thing.item).opens == there.lock;
            let key = bag.things.iter().find(opens).map(|thing| thing.item.clone()).ok_or(No::Locked)?;
            if !item(&self.items, &key).stays {
                bag.take(&key, 1)?;
            }
            self.tell(who, Deed::Used, &key, 1, Some(it));
            self.sound(world, it, "door-unlock");
            world.get_mut::<Bag>(it).unwrap().lock.clear();
        }
        self.shut(world, who, bag);
        bag.open = Open::With(it);
        self.tell(who, Deed::Opened, "", 0, Some(it));
        self.lid(world, it, "open");
        Ok(())
    }
    fn shut(&mut self, world: &mut World, who: Entity, bag: &mut Bag) {
        match std::mem::take(&mut bag.open) {
            Open::Shut => {}
            Open::With(it) => {
                self.lid(world, it, "close");
                self.tell(who, Deed::Shut, "", 0, Some(it));
            }
            _ => {
                self.tell(who, Deed::Shut, "", 0, None);
                self.quietly(bag, "close");
            }
        }
    }
    /// A chest with such movements opens and closes.
    fn lid(&mut self, world: &mut World, it: Entity, name: &str) {
        if moves::find(world, self.step, it, name).is_some()
            && let Some(animator) = world.get_mut::<Animator>(it)
        {
            animator.play(name, 0.05);
            self.sound(world, it, if name == "open" { "chest-open" } else { "chest-close" });
        } else {
            self.step.sound(name, ()).volume = 0.7;
        }
    }

    /// Begin to eat, drink or read it.
    fn use_up(&mut self, world: &mut World, who: Entity, bag: &mut Bag, name: &str) -> Result<(), No> {
        let items = self.items.clone();
        let own = item(&items, name);
        let used = own.used.as_ref().ok_or(No::Useless)?;
        let health = world.get::<Health>(who);
        if bag.doing.is_some() || health.is_some_and(Health::is_down) || moves::is_busy(world, who) {
            return Err(No::Busy);
        }
        let helps = used.heal > 0. && health.is_some_and(|health| health.lost > 0.)
            || used.heal < 0.
            || used.harm > 0.
            || used.lasts > 0.
            || used.cures.iter().any(|kind| health.is_some_and(|health| health.ails(kind)))
            || !used.teaches.is_empty() && !bag.knows.contains(&used.teaches)
            || !used.tells.is_empty();
        let does = used.heal != 0. || used.lasts > 0. || !used.cures.is_empty() || !used.teaches.is_empty();
        if does && !helps {
            return Err(No::Needless);
        }
        if used.play.is_empty() && used.seconds <= 0. || self.paused || !used.tells.is_empty() {
            self.sound(world, who, &used.sound);
            return self.works(world, who, bag, name);
        }
        let shown = self.show(world, who, own);
        if shown.is_some()
            && let Some(weapon) = bag.now.held.get("hand").and_then(|held| held.entity)
        {
            world.insert(weapon, Hidden);
        }
        moves::play(world, self.step, who, &[&used.play, "interact"], 0.12);
        self.sound(world, who, &used.sound);
        bag.doing = Some(Doing { item: name.into(), ticks: 0, works: false, shown });
        Ok(())
    }
    /// A thing in the hand while it is used.
    fn show(&mut self, world: &mut World, who: Entity, own: &Item) -> Option<Entity> {
        let figure = moves::figure(world, who)?;
        if own.prefab.is_empty() {
            return None;
        }
        let shown = self.step.spawn(world, &own.prefab, "", Transform::default())?;
        if !world.has::<Attached>(shown) {
            world.insert(shown, Attached { bone: "handslot.r".into(), ..Attached::default() });
        }
        world.attach(shown, Some(figure)).ok()?;
        Some(shown)
    }
    /// Now it does what it is for, and there is one less.
    fn works(&mut self, world: &mut World, who: Entity, bag: &mut Bag, name: &str) -> Result<(), No> {
        let items = self.items.clone();
        let own = item(&items, name);
        let used = own.used.as_ref().ok_or(No::Useless)?;
        if !own.stays {
            bag.take(name, 1)?;
        }
        if let Some(health) = world.get_mut::<Health>(who) {
            if used.heal > 0. {
                health.heal(used.heal);
            }
            for kind in &used.cures {
                health.cure(kind);
            }
        }
        if used.harm > 0. {
            health::hurt(world, Blow { to: Some(who), harm: used.harm, kind: own.kind.clone(), ..Blow::default() });
        }
        if used.lasts > 0. {
            // The same twice does not add up. It only begins again.
            bag.lasting.retain(|one| one.item != name);
            bag.lasting.push(Lasting { item: name.into(), left: used.lasts });
        }
        if !used.teaches.is_empty() {
            bag.knows.insert(used.teaches.clone());
        }
        if !used.tells.is_empty() {
            bag.open = Open::Reads(name.into());
        }
        if !used.effect.is_empty() {
            match world.get::<Transform2>(who).map(|place| place.position) {
                Some(at) => drop(self.step.effect(world, &used.effect, at)),
                None => {
                    // It stays around whoever walks on.
                    let at = world.global(who).origin;
                    let effect = self.step.effect(world, &used.effect, at);
                    if world.attach(effect, Some(who)).is_ok() {
                        world.insert(effect, Transform::default());
                    }
                }
            }
        }
        self.tell(who, Deed::Used, name, 1, None);
        Ok(())
    }

    /// Let time pass for one bag.
    fn go_on(&mut self, world: &mut World, who: Entity, waits: bool) {
        let Some(mut bag) = world.get::<Bag>(who).cloned() else { return };
        if !std::mem::replace(&mut bag.now.known, true) {
            for thing in bag.things.iter().chain(bag.worn.values()).filter(|thing| !thing.item.is_empty()) {
                if let Err(fault) = self.items.find(&thing.item) {
                    self.step.log(json!({"bag": world.label(who), "in assets/items": fault.to_string()}));
                }
            }
        }
        bag.told.iter_mut().for_each(|told| told.ticks += 1);
        bag.told.retain(|told| told.ticks < 200);
        // Whoever walks away from a chest shuts it, and what is gone is shut too.
        if let Open::With(it) = bag.open {
            let place = |one: Entity| match world.get::<Transform2>(one) {
                Some(own) => Vec3::new(own.position.x, own.position.y, 0.),
                None => world.global(one).origin,
            };
            let reach = world.get::<Usable>(it).map_or(3., |own| f64::from(own.reach) + 1.2);
            if !world.contains(it) || (place(it) - place(who)).length() > reach {
                self.shut(world, who, &mut bag);
            }
        }
        if world.component(who, "character").and_then(|own| number_in(own, "on_ground")).is_none_or(|on| on > 0.) {
            bag.now.floor = world.global(who).origin.y;
        }
        if !waits {
            for one in &mut bag.lasting {
                one.left -= self.step.seconds as f32;
            }
            for one in bag.lasting.iter().filter(|one| one.left <= 0.) {
                self.done.push(Done { who, what: Deed::Ended, item: one.item.clone(), count: 1, with: None });
            }
            bag.lasting.retain(|one| one.left > 0.);
            self.act(world, who, &mut bag);
            // Whoever presses a bit too early does not press in vain.
            if let Some((name, left)) = bag.now.later.take() {
                match self.use_up(world, who, &mut bag, &name) {
                    Err(No::Busy) if left > 0 => {
                        bag.now.later = Some((name, left - u32::from(bag.doing.is_none())));
                    }
                    Err(no) => self.refuse(who, &mut bag, &name, no),
                    Ok(()) => {}
                }
            }
        }
        if let Some(own) = world.get_mut::<Bag>(who) {
            *own = bag;
        }
    }
    /// Go on eating.
    fn act(&mut self, world: &mut World, who: Entity, bag: &mut Bag) {
        let Some(mut doing) = bag.doing.take() else { return };
        doing.ticks += 1;
        let long = item(&self.items, &doing.item).used.as_ref().map_or(0., |used| used.seconds);
        let time = f64::from(doing.ticks) * self.step.seconds;
        let health = world.get::<Health>(who);
        // Whoever is hit before it works drops nothing, and has to begin again.
        let is_hit = health.is_some_and(|health| health.is_down() || !doing.works && health.calm < doing.ticks.min(2));
        if !is_hit && !doing.works && time >= f64::from(long) * 0.6 {
            doing.works = true;
            let name = doing.item.clone();
            let _ = self.works(world, who, bag, &name);
        }
        if !is_hit && time < f64::from(long) {
            bag.doing = Some(doing);
            return;
        }
        if let Some(shown) = doing.shown {
            world.despawn(shown);
        }
        if let Some(weapon) = bag.now.held.get("hand").and_then(|held| held.entity) {
            world.remove::<Hidden>(weapon);
        }
    }

    // ----------------------------------------------------------------------------- what things do to whoever has them

    /// What is worn hangs on the figure.
    fn hold(&mut self, world: &mut World, who: Entity) {
        let bag = world.get::<Bag>(who).unwrap();
        let item_of = |place: &String| bag.worn.get(place).map(|thing| thing.item.as_str());
        let same = bag.worn.len() == bag.now.held.len()
            && bag.now.held.iter().all(|(place, held)| item_of(place) == Some(held.item.as_str()));
        if same {
            return;
        }
        let Some(figure) = moves::figure(world, who) else { return };
        let mut bag = bag.clone();
        let (items, worn) = (self.items.clone(), bag.worn.clone());
        let old = |place: &String, held: &Held| worn.get(place).is_none_or(|thing| thing.item != held.item);
        let gone: Vec<String> =
            bag.now.held.iter().filter(|(place, held)| old(place, held)).map(|(p, _)| p.clone()).collect();
        for place in gone {
            let held = bag.now.held.remove(&place).unwrap();
            if let Some(entity) = held.entity {
                world.despawn(entity);
            }
            if place == "head" {
                self.uncover(world, figure, true);
            }
        }
        for (place, thing) in &worn {
            if bag.now.held.contains_key(place) {
                continue;
            }
            let own = item(&items, &thing.item);
            let entity = if own.shows { self.put_on(world, (who, figure), &bag, place, thing) } else { None };
            bag.now.held.insert(place.clone(), Held { item: thing.item.clone(), entity, spare: 0, calm: u32::MAX });
        }
        self.pose(world, figure, &mut bag);
        world.get_mut::<Bag>(who).unwrap().now = bag.now;
    }
    /// The movements that belong to what is in the hand.
    fn pose(&mut self, world: &mut World, figure: Entity, bag: &mut Bag) {
        let hand = bag.worn.get("hand").map(|thing| item(&self.items, &thing.item).graph.clone()).unwrap_or_default();
        let Some(animator) = world.get::<Animator>(figure) else { return };
        let usual = bag.now.graph.get_or_insert_with(|| animator.graph.clone()).clone();
        let wanted = if hand.is_empty() { usual } else { hand };
        let is_there = self.step.start(0, None).read(&format!("assets/animations/{wanted}.toml")).is_ok();
        if animator.graph != wanted && is_there {
            let animator = world.get_mut::<Animator>(figure).unwrap();
            animator.graph = wanted;
            animator.layers.clear();
        }
    }
    /// The hats that a figure came with, while it wears one of the bag.
    fn uncover(&self, world: &mut World, figure: Entity, seen: bool) {
        let hats = ["helmet", "visor", "hat", "hood", "cap", "crown"];
        for part in world.children(figure).to_vec() {
            let name = world.name(part).and_then(|name| name.rsplit('.').next().map(str::to_owned)).unwrap_or_default();
            if hats.contains(&name.as_str()) {
                if seen {
                    world.remove::<Hidden>(part);
                } else {
                    world.insert(part, Hidden);
                }
            }
        }
    }
    fn put_on(
        &mut self,
        world: &mut World,
        (who, figure): (Entity, Entity),
        bag: &Bag,
        place: &str,
        thing: &Thing,
    ) -> Option<Entity> {
        let items = self.items.clone();
        let own = item(&items, &thing.item);
        let has = |prefab: &str| self.step.start(0, None).files().prefabs().any(|known| known == prefab);
        let prefab = [&own.held, &own.prefab].into_iter().find(|name| !name.is_empty() && has(name))?.clone();
        let name = world.name(figure).map_or(place.to_owned(), |figure| format!("{figure}.{place}"));
        let new = self.step.spawn(world, &prefab, &name, Transform::default())?;
        if !world.has::<Attached>(new) {
            let bone = match place {
                "head" => "head",
                "neck" | "back" => "chest",
                "other" => "handslot.l",
                _ => "handslot.r",
            };
            world.insert(new, Attached { bone: bone.into(), ..Attached::default() });
        }
        // A torch is made for the right hand. The left one holds it as in a mirror.
        if let Some(on) = world.get_mut::<Attached>(new).filter(|on| place == "other" && on.bone == "handslot.r") {
            on.bone = "handslot.l".into();
            on.position.x = -on.position.x;
            (on.rotation.y, on.rotation.z) = (-on.rotation.y, -on.rotation.z);
        }
        for (component, fields) in &own.with {
            for (field, value) in fields.as_object().into_iter().flatten() {
                write(world, new, &format!("{component}/{field}"), value);
            }
        }
        // What the figure came with in this hand goes away for good.
        let bone = world.get::<Attached>(new).unwrap().bone.clone();
        let mine = |one: Entity| bag.now.held.values().any(|held| held.entity == Some(one));
        let hides = |one: &Entity| {
            let on = world.get::<Attached>(*one).map(|on| on.bone.as_str());
            let hands = own.both && on.is_some_and(|on| on.starts_with("handslot"));
            on.is_some() && on.is_some_and(|on| on.starts_with("handslot") && on == bone || hands) && !mine(*one)
        };
        for one in world.children(figure).iter().copied().filter(hides).collect::<Vec<_>>() {
            world.despawn(one);
        }
        if place == "head" {
            self.uncover(world, figure, false);
        }
        world.attach(new, Some(figure)).ok()?;
        if world.component(new, "gun").is_some() {
            let eyes = ["third_person", "first_person"].iter().any(|name| world.component(who, name).is_some());
            write(world, new, "gun/player", &json!(bag.player));
            if bag.player && eyes {
                write(world, new, "gun/at", &json!("camera"));
            }
            if let Some(shots) = thing.own.get("shots") {
                write(world, new, "gun/shots", shots);
            }
        }
        for path in ["blade/harm", "gun/harm"] {
            if own.harm > 0. && number(world, new, path).is_some() {
                write(world, new, path, &json!(own.harm));
            }
        }
        Some(new)
    }

    /// Numbers of the hero follow what is worn and what still works.
    fn numbers(&mut self, world: &mut World, who: Entity) {
        let bag = world.get::<Bag>(who).unwrap();
        let effects = bag.effects(&self.items);
        if effects.is_empty() && bag.now.changed.is_empty() {
            return;
        }
        let weapon = bag.now.held.get("hand").and_then(|held| held.entity);
        let mut before = bag.now.changed.clone();
        let mut after: Vec<Changed> = Vec::new();
        for (name, [adds, times]) in effects {
            for (entity, path) in paths(world, who, weapon, &name) {
                if name == "guard" && !world.has::<Guard>(entity) && adds > 0. {
                    world.insert(entity, Guard { most: 0., ..Guard::default() });
                    after.push(Changed { entity, path: path.clone(), base: 0., wrote: 0., made: true });
                }
                let Some(now) = number(world, entity, &path) else { continue };
                // The same number can have two names.
                let known = after.iter().position(|one| one.entity == entity && one.path == path);
                let mut one = match known.map(|i| after.remove(i)) {
                    Some(one) => one,
                    None => match before.iter().position(|one| one.entity == entity && one.path == path) {
                        Some(i) => {
                            let mut one = before.remove(i);
                            // The game has changed it meanwhile.
                            one.base += (now - one.wrote) / f64::from(times.max(1e-3));
                            one.wrote = one.base;
                            one
                        }
                        None => Changed { entity, path: path.clone(), base: now, wrote: now, made: false },
                    },
                };
                one.wrote = (one.wrote + f64::from(adds)) * f64::from(times);
                after.push(one);
            }
        }
        for one in &after {
            if number(world, one.entity, &one.path).is_some_and(|now| (now - one.wrote).abs() > 1e-6) {
                set(world, one.entity, &one.path, one.wrote);
                one.wrote_again(world);
            }
        }
        for one in before {
            if one.made {
                world.remove::<Guard>(one.entity);
            } else if let Some(now) = number(world, one.entity, &one.path) {
                set(world, one.entity, &one.path, one.base + now - one.wrote);
                one.wrote_again(world);
            }
        }
        // A number that is kept with fewer digits is no change of the game.
        for one in &mut after {
            one.wrote = number(world, one.entity, &one.path).unwrap_or(one.wrote);
        }
        world.get_mut::<Bag>(who).unwrap().now.changed = after;
    }

    /// Shots come out of the bag.
    fn load(&mut self, world: &mut World, who: Entity) {
        let bag = world.get::<Bag>(who).unwrap();
        let (Some(thing), Some(held)) = (bag.worn.get("hand"), bag.now.held.get("hand")) else { return };
        let ammo = &item(&self.items, &thing.item).ammo;
        let Some(gun) = held.entity.filter(|_| !ammo.is_empty()) else { return };
        let Some(own) = world.component(gun, "gun") else { return };
        let read = |path: &str| number_in(own, path).unwrap_or(0.) as u32;
        let (magazine, calm, spare) = (read("magazine"), read("now/calm"), read("spare"));
        let is_new = held.calm == u32::MAX;
        // A bow has no magazine: each shot takes an arrow. Everything else takes them when it is loaded.
        let bow = magazine == 0 || held.spare == u32::MAX;
        let went = match () {
            () if is_new => 0,
            () if bow => u32::from(calm < held.calm),
            () => held.spare.saturating_sub(spare),
        };
        let ammo = ammo.clone();
        let bag = world.get_mut::<Bag>(who).unwrap();
        let _ = bag.take(&ammo, went.min(bag.count(&ammo)));
        let left = bag.count(&ammo);
        let held = bag.now.held.get_mut("hand").unwrap();
        (held.calm, held.spare) = (calm, if bow { u32::MAX } else { left });
        if bow {
            // With an empty magazine that nothing fills it only clicks.
            let (magazine, shots) = if left == 0 { (1, 0) } else { (0, 1) };
            write(world, gun, "gun/magazine", &json!(magazine));
            write(world, gun, "gun/shots", &json!(shots));
            write(world, gun, "gun/spare", &json!(0));
        } else {
            write(world, gun, "gun/spare", &json!(left));
        }
    }
    /// What is in the magazine stays in it while the gun is in the bag.
    fn keep_shots(&self, world: &World, bag: &mut Bag, place: &str) {
        let gun = bag.now.held.get(place).filter(|held| held.spare != u32::MAX).and_then(|held| held.entity);
        let shots = gun.and_then(|gun| number(world, gun, "gun/shots"));
        if let (Some(shots), Some(thing)) = (shots, bag.worn.get_mut(place)) {
            thing.own.insert("shots".into(), json!(shots as u32));
        }
    }
}

impl Changed {
    /// Nobody dies of taking off a ring.
    fn wrote_again(&self, world: &mut World) {
        if self.path == "health/most"
            && let Some(health) = world.get_mut::<Health>(self.entity)
            && health.lost >= health.most
            && health.most > 1.
        {
            health.lost = health.most - 1.;
        }
    }
}

/// Where the numbers with short names are.
fn paths(world: &World, who: Entity, weapon: Option<Entity>, name: &str) -> Vec<(Entity, String)> {
    let legs = |fields: &[&str]| {
        let walkers = ["third_person", "first_person", "top_down"];
        let all = walkers.iter().flat_map(|walker| fields.iter().map(move |field| format!("{walker}/legs/{field}")));
        all.collect::<Vec<_>>()
    };
    let all = match name {
        "armour" => vec!["health/armour".into()],
        "health" => vec!["health/most".into()],
        "heals" => vec!["health/heals".into()],
        "guard" => vec!["guard/most".into()],
        "places" => vec!["bag/places".into()],
        "carries" => vec!["bag/most_weight".into()],
        "speed" => {
            [legs(&["walk", "run", "sprint"]), vec!["player/speed".into(), "flat_top_down/speed".into()]].concat()
        }
        "jump" => [legs(&["height"]), vec!["player/jump".into()]].concat(),
        "harm" => {
            // The weapon, or the fists.
            let own = weapon.and_then(|weapon| {
                let path = ["blade/harm", "gun/harm"].into_iter().find(|path| number(world, weapon, path).is_some())?;
                Some((weapon, path.to_owned()))
            });
            return vec![own.unwrap_or((who, "fighter/harm".into()))];
        }
        path => vec![path.into()],
    };
    all.into_iter()
        .filter(|path| path == "guard/most" || number(world, who, path).is_some())
        .map(|path| (who, path))
        .collect()
}
fn number_in(component: &dyn Reflect, path: &str) -> Option<f64> {
    match find(component, path).ok()?.first()?.1 {
        Value::Bool(on) => Some(f64::from(u8::from(on))),
        ref value => value.as_f64(),
    }
}
/// A number by its path, such as `health/most`.
fn number(world: &World, entity: Entity, path: &str) -> Option<f64> {
    let (component, path) = path.split_once('/')?;
    number_in(world.component(entity, component)?, path)
}
fn set(world: &mut World, entity: Entity, path: &str, value: f64) {
    let whole = path.split_once('/').and_then(|(component, rest)| {
        let own = find(world.component(entity, component)?, rest).ok()?;
        Some(own.first()?.1.is_u64())
    });
    let value = if whole == Some(true) { json!(value.round().max(0.) as u64) } else { json!(value) };
    write(world, entity, path, &value);
}
/// Write fields of a component that this game may have. What it does not know is left out.
fn write(world: &mut World, entity: Entity, path: &str, value: &Value) {
    let (component, path) = path.split_once('/').unwrap_or((path, ""));
    if !world.types().contains(component) {
        return;
    }
    let path: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let mut reader = Reader::tolerant();
    if world.component(entity, component).is_none() {
        let whole = path.iter().rev().fold(value.clone(), |inner, part| json!({ *part: inner }));
        world.set_component(entity, component, &[], &whole, &mut reader);
        return;
    }
    world.set_component(entity, component, &path, value, &mut reader);
}

// ---------------------------------------------------------------------------------------------------------- the page

/// The numbers of slots tell where a dragged thing comes from.
const PLACES: u64 = 1000;
/// The kinds behind each tab.
const TABS: [(&str, &[&str]); 4] = [
    ("All", &[]),
    ("Gear", &["weapon", "ammunition", "shield", "wear"]),
    ("Supplies", &["potion", "food", "tool"]),
    ("Other", &["treasure", "key", "book"]),
];
/// Whose icon says in an empty place what belongs there.
const HINTS: [(&str, &str); 7] = [
    ("hand", "sword"),
    ("other", "round-shield"),
    ("head", "helmet"),
    ("neck", "amulet"),
    ("back", "backpack"),
    ("feet", "boots"),
    ("ring", "ruby-ring"),
];

/// The page of the player: the hero with all that is worn, the bag, and a chest beside it. Call it in `ui`. It shows
/// nothing while the bag is shut:
/// `inventory::ui(&self.world, ui, &mut wishes); send.extend(wishes.into_iter().map(Command::Bag));`.
pub fn ui(world: &World, ui: &mut Ui, send: &mut Vec<Wish>) {
    let Some((who, bag)) = player(world) else { return };
    let items = items(world);
    let mut open = true;
    match &bag.open {
        Open::Shut => return,
        Open::Reads(name) => letter(ui, &items, name, &mut open),
        Open::Own => {
            let page = Page { world, items: &items, who, bag, other: None, side: side(ui) };
            let title = if bag.title.is_empty() { "Bag" } else { &bag.title };
            ui.id("bag").max_width(1240).modal(title, &mut open, |ui| {
                ui.gap(26).row(|ui| {
                    ui.gap(12).column(|ui| page.hero(ui, send));
                    ui.gap(10).column(|ui| page.things(ui, send));
                });
                page.belt(ui, send);
                if ui.pressed("bag") || matches!(bag.open, Open::With(_)) && is_shut_by_use(ui) {
                    ui.close();
                }
            });
        }
        Open::With(other) => {
            let Some(there) = world.get::<Bag>(*other) else { return };
            let page = Page { world, items: &items, who, bag, other: Some((*other, there)), side: side(ui) };
            let label = world.get::<Usable>(*other).map(|own| own.name.as_str()).filter(|name| !name.is_empty());
            let title = if there.title.is_empty() { label.unwrap_or("Chest") } else { &there.title };
            ui.id("bag").max_width(1240).modal(title, &mut open, |ui| {
                ui.gap(26).row(|ui| {
                    ui.gap(10).column(|ui| page.chest(ui, send));
                    ui.gap(10).column(|ui| page.things(ui, send));
                });
                page.belt(ui, send);
                if ui.pressed("bag") || matches!(bag.open, Open::With(_)) && is_shut_by_use(ui) {
                    ui.close();
                }
            });
        }
    }
    if !open {
        send.push(Wish::Shut);
    }
}
/// How large a place is: smaller in a small window, and for whoever has set a large interface.
/// The key that has opened a chest or a shop shuts it too. On a gamepad the same button is the menu of a thing there, and
/// another one goes back.
pub fn is_shut_by_use(ui: &mut Ui) -> bool {
    ui.device() != Device::Gamepad && ui.pressed("use")
}

fn side(ui: &Ui) -> f32 {
    if ui.size().x < 1000. || ui.size().y < 640. { 52. } else { 64. }
}

/// A text that one reads: a book, a letter, a map.
fn letter(ui: &mut Ui, items: &Items, of: &str, open: &mut bool) {
    let own = item(items, of);
    ui.id("letter").modal(name(items, of), open, |ui| {
        ui.width(480).gap(18).align(Align::Center).column(|ui| {
            ui.canvas(96., 96., |canvas, size| icon(canvas, own, Rect2::new(Vec2::ZERO, size), 1.));
            ui.width(440).text_size(19).paragraph(own.used.as_ref().map_or("", |used| &used.tells));
            if ui.width(160).primary().autofocus().button("Close").clicked() {
                ui.close();
            }
        });
    });
}

struct Page<'a> {
    world: &'a World,
    items: &'a Items,
    who: Entity,
    bag: &'a Bag,
    other: Option<(Entity, &'a Bag)>,
    side: f32,
}

impl Page<'_> {
    fn number(&self, at: &At) -> u64 {
        match at {
            At::Bag(place) => u64::from(*place),
            At::Other(place) => PLACES + u64::from(*place),
            At::Worn(place) => {
                2 * PLACES + self.bag.wears.iter().position(|own| own == place).unwrap_or_default() as u64
            }
            At::Quick(place) => 3 * PLACES + u64::from(*place),
        }
    }
    fn place(&self, number: u64) -> Option<At> {
        let place = (number % PLACES) as u32;
        Some(match number / PLACES {
            0 => At::Bag(place),
            1 => At::Other(place),
            2 => At::Worn(self.bag.wears.get(place as usize)?.clone()),
            3 => At::Quick(place),
            _ => return None,
        })
    }

    /// One place with what lies in it, and all that can be done with it.
    fn slot(&self, ui: &mut Ui, send: &mut Vec<Wish>, at: &At, thing: Option<&Thing>, hint: Option<&str>) {
        ui.stack(|ui| {
            let first = matches!(at, At::Bag(0)) && self.other.is_none() || matches!(at, At::Other(0));
            if first {
                ui.autofocus();
            }
            let slot = slot(ui, self.items, self.number(at), thing, self.side);
            if thing.is_none()
                && let Some(hint) = hint.and_then(|hint| self.items.get(hint))
            {
                ui.anchor(Anchor::Center);
                // Dark on a light place and light on a dark one.
                let text = ui.theme().colors.text;
                let tint = if text.r > 0.5 { text.with_alpha(0.13) } else { SHADE.with_alpha(0.24) };
                let side = f64::from(self.side) * 0.66;
                ui.canvas(side, side, |canvas, size| draw(canvas, hint, Rect2::new(Vec2::ZERO, size), tint));
            }
            if let Some(from) = slot.dropped().and_then(|number| self.place(number)) {
                send.push(Wish::Move { from, to: at.clone(), count: 0 });
            }
            if let Some(thing) = thing.filter(|thing| thing.count > 0 || matches!(at, At::Quick(_))) {
                self.does(ui, send, &slot, at, thing);
            }
        });
    }
    /// What one click, two clicks and the menu do, and what the thing is.
    fn does(&self, ui: &mut Ui, send: &mut Vec<Wish>, slot: &Response, at: &At, thing: &Thing) {
        let own = item(self.items, &thing.item);
        let quick = if self.other.is_some() && !matches!(at, At::Quick(_)) {
            Wish::Send(at.clone())
        } else {
            Wish::Use(at.clone())
        };
        if slot.double_clicked() {
            send.push(quick);
        }
        let worn = matches!(at, At::Worn(_));
        let is_wear = self.bag.place_for(self.items, &thing.item).is_some();
        let verb = match (at, own.used.as_ref()) {
            (At::Other(_), _) => "",
            (At::Worn(_), _) => "Take off",
            _ if is_wear => {
                if own.place == "hand" || own.place == "other" {
                    "Take in hand"
                } else {
                    "Wear"
                }
            }
            (_, Some(used)) if !used.tells.is_empty() => "Read",
            (_, Some(used)) if own.kind == "food" || used.sound == "eat" => "Eat",
            (_, Some(used)) if used.play == "drink" => "Drink",
            (_, Some(_)) => "Use",
            _ => "",
        };
        ui.context_menu(slot, |ui| {
            if !verb.is_empty() && ui.menu_item(verb).clicked() {
                send.push(Wish::Use(at.clone()));
            }
            match at {
                At::Other(_) => {
                    if ui.menu_item("Take").clicked() {
                        send.push(Wish::Send(at.clone()));
                    }
                }
                At::Bag(place) => {
                    if self.other.is_some() && ui.menu_item("Put in").clicked() {
                        send.push(Wish::Send(at.clone()));
                    }
                    if thing.count > 1 && ui.menu_item("Split").clicked() {
                        send.push(Wish::Split(*place));
                    }
                    let free = (0..9).find(|i| self.bag.quick.get(*i).is_none_or(String::is_empty));
                    let pinned = self.bag.quick.contains(&thing.item);
                    if !pinned && (is_wear || own.used.is_some()) && ui.menu_item("Keep at hand").clicked() {
                        let to = At::Quick(free.unwrap_or(8) as u32);
                        send.push(Wish::Move { from: at.clone(), to, count: 0 });
                    }
                }
                _ => {}
            }
            match at {
                At::Bag(_) | At::Worn(_) => {
                    if thing.count > 1 && ui.menu_item("Drop one").clicked() {
                        send.push(Wish::Drop { from: at.clone(), count: 1 });
                    }
                    if ui.menu_item(if thing.count > 1 { "Drop all" } else { "Drop" }).clicked() {
                        send.push(Wish::Drop { from: at.clone(), count: 0 });
                    }
                }
                At::Quick(_) => {
                    if ui.menu_item("Remove").clicked() {
                        send.push(Wish::Drop { from: at.clone(), count: 0 });
                    }
                }
                At::Other(_) => {}
            }
        });
        ui.width(290).tooltip(slot, |ui| {
            let beside = if worn { None } else { self.bag.rival(self.items, &thing.item) };
            describe(ui, self.items, thing, beside);
            if ui.device() == Device::Mouse {
                let does = match (at, self.other) {
                    (At::Other(_), _) => "take it",
                    (At::Bag(_), Some(_)) => "put it in",
                    _ => verb,
                };
                if !does.is_empty() {
                    ui.caption(format!("Double click: {}", does.to_lowercase()));
                }
            }
        });
    }
    /// The figure in the middle of all that it wears, and its numbers.
    fn hero(&self, ui: &mut Ui, send: &mut Vec<Wish>) {
        let half = self.bag.wears.len().div_ceil(2);
        let (left, right) = self.bag.wears.split_at(half);
        let name = self.world.name(self.who).filter(|_| moves::figure(self.world, self.who).is_some());
        let high = half as f64 * f64::from(self.side + 8.) - 8.;
        let is_low = ui.size().y < 560.;
        ui.gap(10).row(|ui| {
            if name.is_none() || is_low {
                // Without a figure, as in a flat world, the places need not stand around it.
                for places in self.bag.wears.chunks(self.bag.wears.len().div_ceil(4).max(1)) {
                    self.column(ui, send, places);
                }
                return;
            }
            self.column(ui, send, left);
            if let Some(name) = name {
                let file = alive(ui, &format!("figure:{name}@{}", self.bag.turned.round()));
                let wide = high * 0.75;
                ui.width(wide).height(high).stack(|ui| {
                    let image = Image::new(file.as_str(), (wide * 2.) as u32, (high * 2.) as u32);
                    ui.width(wide).height(high).image(&image);
                    let hold = ui.no_focus().surface("figure", wide, high, frame);
                    let at = hold.place().map(|at| at.x());
                    // It says nothing while the mouse holds it and rests.
                    if at.is_some() || hold.held().is_none() && self.bag.now.grip.is_some() {
                        send.push(Wish::Turn(at));
                    }
                });
            }
            self.column(ui, send, right);
        });
        self.strengths(ui);
    }
    fn column(&self, ui: &mut Ui, send: &mut Vec<Wish>, places: &[String]) {
        ui.gap(8).column(|ui| {
            for place in places {
                let kind = place.split_once('-').map_or(place.as_str(), |(kind, _)| kind);
                let known = HINTS.iter().find(|(own, _)| *own == kind).map(|(_, item)| *item);
                let first = || self.items.iter().find(|(_, own)| own.place == kind).map(|(name, _)| name.as_str());
                let hint = known.filter(|name| self.items.contains_key(*name)).or_else(first);
                self.slot(ui, send, &At::Worn(place.clone()), self.bag.worn.get(place), hint);
            }
        });
    }
    /// Life, harm, armour and pace, as they are with everything on.
    fn strengths(&self, ui: &mut Ui) {
        let read = |name: &str| {
            let weapon = self.bag.now.held.get("hand").and_then(|held| held.entity);
            let paths = paths(self.world, self.who, weapon, name);
            let path = if name == "speed" { paths.get(1).or(paths.first()) } else { paths.first() };
            path.and_then(|(entity, path)| number(self.world, *entity, path))
        };
        let health = self.world.get::<Health>(self.who);
        ui.gap(6).column(|ui| {
            if let Some(health) = health {
                ui.gap(10).align(Align::Center).row(|ui| {
                    ui.width(64).caption("Health");
                    ui.color(Tone::Bad).width(Length::Grow(1.)).height(16).progress("Health", health.share());
                    let left = format!("{} / {}", plain(f64::from(health.left().ceil())), plain(health.most.into()));
                    ui.strong().width(84).text_align(Align::End).label(left);
                });
            }
            ui.gap(18).row(|ui| {
                for (name, label) in [("harm", "Harm"), ("armour", "Armour"), ("guard", "Guard"), ("speed", "Speed")] {
                    let Some(value) = read(name).filter(|value| *value > 0. || name == "armour") else { continue };
                    ui.gap(6).align(Align::Center).row(|ui| {
                        ui.caption(label);
                        ui.strong().label(plain(value));
                    });
                }
            });
        });
    }

    /// The bag itself.
    fn things(&self, ui: &mut Ui, send: &mut Vec<Wish>) {
        let mut tab = self.bag.tab as usize;
        ui.gap(10).align(Align::Center).row(|ui| {
            let names = TABS.map(|(name, _)| name);
            if ui.tabs("kinds", &mut tab, &names) != self.bag.tab as usize {
                send.push(Wish::Tab(tab as u32));
            }
            ui.spacer();
            if ui.id("sort").button("Sort").clicked() {
                send.push(Wish::Sort);
            }
        });
        let kinds = TABS[tab].1;
        let columns = if ui.size().x < 860. { 6 } else { 7 };
        let each = self.side + 8.;
        let rows = (self.bag.places as usize).div_ceil(columns);
        let all = (rows as f32 * each).min((ui.size().y - if each > 70. { 400. } else { 376. }).max(2. * each));
        ui.height(all).width(columns as f32 * each + 6.).scroll(|ui| {
            ui.gap(8).padding_xy(3, 3).grid(columns, |ui| {
                for place in 0..self.bag.places {
                    let thing = self.bag.at(&At::Bag(place));
                    let kind = thing.map(|thing| item(self.items, &thing.item).kind.as_str());
                    if kinds.is_empty() || kind.is_some_and(|kind| kinds.contains(&kind)) {
                        self.slot(ui, send, &At::Bag(place), thing, None);
                    }
                }
            });
        });
        ui.gap(16).align(Align::Center).row(|ui| {
            money(ui, self.items, &self.bag.purse);
            ui.spacer();
            let weight = f64::from(self.bag.weight(self.items));
            let most = f64::from(self.bag.most_weight);
            if most > 0. {
                ui.caption("Weight");
                let tone = if weight > most * 0.9 { Tone::Bad } else { Tone::Accent };
                ui.color(tone).width(110).height(12).progress("Weight", weight / most);
                ui.label(format!("{} / {}", plain(weight), plain(most)));
            } else {
                let used = self.bag.things.iter().filter(|thing| !thing.is_empty()).count();
                ui.caption(format!("{used} of {} places", self.bag.places));
            }
        });
    }

    /// The bag beside it.
    fn chest(&self, ui: &mut Ui, send: &mut Vec<Wish>) {
        let Some((_, there)) = self.other else { return };
        let columns = 5;
        ui.gap(8).padding_xy(3, 3).grid(columns, |ui| {
            for place in 0..there.places {
                self.slot(ui, send, &At::Other(place), there.at(&At::Bag(place)), None);
            }
        });
        ui.gap(12).align(Align::Center).row(|ui| {
            money(ui, self.items, &there.purse);
            ui.spacer();
            if ui.id("all").primary().disabled(there.is_empty()).button("Take all").clicked() {
                send.push(Wish::TakeAll);
            }
        });
    }

    /// The quick places, a place to drop things, and what the buttons do.
    fn belt(&self, ui: &mut Ui, send: &mut Vec<Wish>) {
        ui.divider();
        ui.gap(8).align(Align::Center).row(|ui| {
            for number in 0..9u32 {
                let name = self.bag.quick.get(number as usize).filter(|name| !name.is_empty());
                let worn = |name: &String| u32::from(self.bag.wears_at(name).is_some());
                let thing = name.map(|name| Thing::new(name.clone(), self.bag.count(name) + worn(name)));
                ui.stack(|ui| {
                    self.slot(ui, send, &At::Quick(number), thing.as_ref(), None);
                    ui.anchor(Anchor::TopLeft).offset(5., 1.).on_picture().stack(|ui| {
                        ui.strong().text_size(14).color(Color::WHITE).label((number + 1).to_string());
                    });
                });
            }
            ui.spacer();
            let ground = ui.id("ground").drop_target().height(self.side).button("Drop here");
            if let Some(from) = ground.dropped().and_then(|number| self.place(number)) {
                send.push(Wish::Drop { from, count: 0 });
            } else if ground.clicked() {
                send.push(Wish::DropNothing);
            }
        });
        let does = if self.other.is_some() { "Take over" } else { "Use" };
        ui.id("keys").gap(22).row(|ui| {
            self.hints(ui, does);
            let refused = self.bag.told.iter().rev().find_map(|told| Some((told, told.no?)));
            if let Some((told, no)) = refused.filter(|(told, _)| told.ticks < 150) {
                ui.spacer();
                let own = if told.item.is_empty() { String::new() } else { name(self.items, &told.item) + ": " };
                ui.color(Tone::Bad).strong().text_size(15).label(own + no.text());
            }
        });
    }
    fn hints(&self, ui: &mut Ui, does: &str) {
        match ui.device() {
            Device::Gamepad => {
                ui.prompt(Key::Enter, Pad::A, format!("Take up, again: {}", does.to_lowercase()));
                ui.prompt(Key::Enter, Pad::X, "More");
                ui.prompt(Key::Escape, Pad::B, "Close");
            }
            Device::Mouse => {
                ui.caption(format!("Two clicks: {}", does.to_lowercase()));
                ui.caption("Right button: more");
                ui.caption("Drag: move");
                ui.prompt(Key::Escape, Pad::B, "Close");
            }
            Device::Keyboard => {
                ui.prompt(Key::Enter, Pad::A, format!("Take up, again: {}", does.to_lowercase()));
                ui.prompt(Key::Escape, Pad::B, "Close");
            }
        }
    }
}

/// A living picture, such as `figure:hero` or `face:bram`, before the color of a sunken field of the theme.
pub fn alive(ui: &Ui, picture: &str) -> String {
    let (back, ground) = (ui.theme().colors.sunken, ui.theme().colors.surface);
    let back = ground.lerp(Color { a: 1., ..back }, f64::from(back.a));
    let [r, g, b] = [back.r, back.g, back.b].map(|part| (part.clamp(0., 1.) * 255.).round() as u32);
    format!("{picture}#{:06x}", r << 16 | g << 8 | b)
}

/// A place with what lies in it, how rare it is and how many there are, for a page of your own. `number` is what it can
/// be dragged with, see [`Ui::slot`], and `side` how large it is, such as 64.
pub fn slot(ui: &mut Ui, items: &Items, number: u64, thing: Option<&Thing>, side: f32) -> Response {
    let own = thing.map(|thing| item(items, &thing.item));
    if let Some(own) = own.filter(|own| own.rank > 0) {
        let color = Color::hex(RANKS[own.rank.min(4) as usize].1);
        // A picture of a place is tinted, and a plain one would be nothing but that colour.
        let plain = ui.theme().pictures.image.is_empty();
        ui.color(if plain { color.lerp(ui.theme().colors.surface, 0.55) } else { color });
    }
    ui.width(side).height(side).slot(number, |ui| {
        let (Some(thing), Some(own)) = (thing, own) else { return };
        let faint = if thing.count == 0 { 0.3 } else { 1. };
        ui.anchor(Anchor::Center);
        let inside = f64::from(side) - 8.;
        ui.canvas(inside, inside, |canvas, size| icon(canvas, own, Rect2::new(Vec2::ZERO, size), faint));
        if thing.count > 1 {
            count(ui, thing.count);
        }
    })
}
/// How many, in the corner of a slot.
fn count(ui: &mut Ui, count: u32) {
    ui.anchor(Anchor::BottomRight).offset(5., 1.).on_picture().stack(|ui| {
        ui.strong().text_size(17).color(Color::WHITE).label(count.to_string());
    });
}
/// Coins and the like, each with its picture.
pub fn money(ui: &mut Ui, items: &Items, purse: &BTreeMap<String, u32>) {
    for (name, count) in purse {
        ui.gap(4).align(Align::Center).row(|ui| {
            let own = item(items, name);
            ui.canvas(30., 30., |canvas, size| icon(canvas, own, Rect2::new(Vec2::ZERO, size), 1.));
            ui.strong().text_size(19).label(count.to_string());
        });
    }
}
/// A number as people write it.
fn plain(value: f64) -> String {
    let short = (value * 10.).round() / 10.;
    if short.fract() == 0. { format!("{short:.0}") } else { format!("{short:.1}") }
}

/// The picture of a thing, for a page or a canvas of the game: `inventory::icon(canvas, own, rect, 1.)`.
pub fn icon(canvas: &mut Canvas, own: &Item, rect: Rect2, strength: f32) {
    let soft = Rect2::new(rect.position + Vec2::new(0., rect.size.y * 0.045), rect.size);
    draw(canvas, own, soft, SHADE.with_alpha(f64::from(0.34 * strength)));
    draw(canvas, own, rect, Color { a: strength, ..Color::WHITE });
}
/// Of a thing that is only an outline.
const SHADE: Color = Color::new(0.03, 0.02, 0.01, 1.);
fn draw(canvas: &mut Canvas, own: &Item, rect: Rect2, tint: Color) {
    let image = Image::new(own.icon.as_str(), 1, 1);
    match own.cell {
        Some([column, row]) => {
            let source = Rect2::new(Vec2::new(column as f32, row as f32) * 128., Vec2::splat(128.));
            canvas.draw_texture_rect_region(&image, rect, source, tint, false, true);
        }
        None if own.icon != ICONS => canvas.draw_texture_rect(&image, rect, false, tint, false),
        None => {
            // Without a picture it is a small parcel.
            let k = rect.size.x;
            let box_ = Rect2::new(rect.position + Vec2::splat(k * 0.2), Vec2::splat(k * 0.6));
            let brown = Color::hex(0xa9773fff);
            let color = Color::new(brown.r * tint.r, brown.g * tint.g, brown.b * tint.b, tint.a);
            canvas.draw_rect(box_, color, true, -1., true);
            let line = Color::new(color.r * 0.55, color.g * 0.55, color.b * 0.55, tint.a);
            let middle = box_.position + box_.size * 0.5;
            canvas.draw_line(
                Vec2::new(middle.x, box_.position.y),
                Vec2::new(middle.x, box_.end().y),
                line,
                k * 0.07,
                true,
            );
            canvas.draw_line(
                Vec2::new(box_.position.x, middle.y),
                Vec2::new(box_.end().x, middle.y),
                line,
                k * 0.07,
                true,
            );
        }
    }
}
/// The edge around the picture of the hero, and a floor for the feet.
fn frame(canvas: &mut Canvas, size: Vec2) {
    let dark = |a: f32| Color::new(0.05, 0.03, 0.02, a);
    let (low, wide) = (size.y * 0.16, size.x);
    let corners = [Vec2::new(0., size.y - low), Vec2::new(wide, size.y - low), size, Vec2::new(0., size.y)];
    canvas.draw_polygon(&corners, &[dark(0.), dark(0.), dark(0.4), dark(0.4)], &[], None);
    let top = [Vec2::ZERO, Vec2::new(wide, 0.), Vec2::new(wide, low), Vec2::new(0., low)];
    canvas.draw_polygon(&top, &[dark(0.35), dark(0.35), dark(0.), dark(0.)], &[], None);
    canvas.draw_rect(Rect2::new(Vec2::splat(1.), size - Vec2::splat(2.)), dark(0.55), false, 2., true);
}

/// One line of numbers: its label, the value as text, and how much more it is than something else.
struct Line {
    label: String,
    value: String,
    more: f64,
}
/// What a thing says about itself, compared with another one.
fn lines(items: &Items, own: &Item, beside: Option<&Item>) -> Vec<Line> {
    let mut all = Vec::new();
    let mut line = |label: &str, value: String, more: f64| all.push(Line { label: label.into(), value, more });
    if own.harm > 0. || beside.is_some_and(|other| other.harm > 0.) {
        let other = beside.map_or(own.harm, |other| other.harm);
        line("Harm", plain(own.harm.into()), f64::from(own.harm - other));
    }
    let names: BTreeSet<&String> =
        own.adds.keys().chain(beside.into_iter().flat_map(|other| other.adds.keys())).collect();
    for name in names {
        let value = |item: &Item| f64::from(item.adds.get(name).copied().unwrap_or(0.));
        let sign = if value(own) > 0. { "+" } else { "" };
        line(
            &title(name),
            format!("{sign}{}", plain(value(own))),
            beside.map_or(0., |other| value(own) - value(other)),
        );
    }
    let names: BTreeSet<&String> =
        own.times.keys().chain(beside.into_iter().flat_map(|other| other.times.keys())).collect();
    for name in names {
        let value = |item: &Item| (f64::from(item.times.get(name).copied().unwrap_or(1.)) - 1.) * 100.;
        let sign = if value(own) > 0. { "+" } else { "" };
        let more = beside.map_or(0., |other| value(own) - value(other));
        line(&title(name), format!("{sign}{} %", plain(value(own))), more);
    }
    if !own.ammo.is_empty() {
        line("Shoots", name(items, &own.ammo), 0.);
    }
    if let Some(used) = &own.used {
        if used.heal != 0. {
            line("Heals", plain(used.heal.into()), 0.);
        }
        for kind in &used.cures {
            line("Cures", title(kind), 0.);
        }
        for (name, by) in &used.adds {
            line(&title(name), format!("+{} for {} s", plain((*by).into()), plain(used.lasts.into())), 0.);
        }
        for (name, by) in &used.times {
            let part = (f64::from(*by) - 1.) * 100.;
            line(&title(name), format!("{part:+.0} % for {} s", plain(used.lasts.into())), 0.);
        }
        if !used.teaches.is_empty() {
            line("Teaches", title(&used.teaches), 0.);
        }
    }
    all
}
/// `most-weight` becomes `Most weight`, and names of numbers are words.
fn title(name: &str) -> String {
    let word = match name {
        "carries" => "Strength",
        "heals" => "Heals / s",
        "places" => "Places",
        other => other.rsplit('/').next().unwrap_or(other),
    };
    let mut word = word.replace(['-', '_'], " ");
    if let Some(first) = word.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    word
}

/// All about a thing, for a tooltip: `beside` is what is worn in its place now.
pub fn describe(ui: &mut Ui, items: &Items, thing: &Thing, beside: Option<&Thing>) {
    let own = item(items, &thing.item);
    ui.gap(5).column(|ui| {
        ui.gap(10).align(Align::Center).row(|ui| {
            ui.canvas(48., 48., |canvas, size| icon(canvas, own, Rect2::new(Vec2::ZERO, size), 1.));
            title_of(ui, items, thing);
        });
        details(ui, items, thing, beside);
    });
}
/// Its name in the colour of its rank, and what it is.
pub fn title_of(ui: &mut Ui, items: &Items, thing: &Thing) {
    let own = item(items, &thing.item);
    let (rank, color) = RANKS[own.rank.min(4) as usize];
    ui.gap(0).column(|ui| {
        if own.rank > 0 {
            ui.color(Color::hex(color));
        }
        ui.strong().text_size(19).label(name(items, &thing.item));
        let hands = if own.both { ", both hands" } else { "" };
        let kind = match (own.kind.as_str(), own.place.as_str()) {
            ("wear", "head") => "hat",
            ("wear", "neck") => "necklace",
            ("wear", "feet") => "shoes",
            ("wear", "ring") => "ring",
            ("wear", _) => "to wear",
            (kind, _) => kind,
        };
        let kind = if own.rank > 0 { format!("{rank} {kind}{hands}") } else { title(kind) + hands };
        ui.caption(kind);
    });
}
/// Its numbers, compared with what is worn, and its text.
pub fn details(ui: &mut Ui, items: &Items, thing: &Thing, beside: Option<&Thing>) {
    let own = item(items, &thing.item);
    ui.gap(5).column(|ui| {
        let other =
            beside.map(|other| item(items, &other.item)).filter(|_| beside.map(|b| &b.item) != Some(&thing.item));
        for line in lines(items, own, other) {
            ui.gap(8).align(Align::Center).row(|ui| {
                ui.width(110).caption(&line.label);
                ui.strong().label(&line.value);
                if line.more.abs() > 0.04 {
                    let (tone, sign) = if line.more > 0. { (Tone::Good, "+") } else { (Tone::Bad, "") };
                    ui.color(tone).strong().label(format!("({sign}{})", plain(line.more)));
                }
            });
        }
        if let Some(other) = beside.filter(|_| other.is_some()) {
            ui.caption(format!("Compared with {}", name(items, &other.item)));
        }
        if !own.text.is_empty() {
            ui.color(Tone::Muted).text_size(15).paragraph(&own.text);
        }
        if own.worth > 0 || own.weight > 0. {
            ui.gap(16).row(|ui| {
                if own.worth > 0 {
                    ui.caption(format!("Worth {}", own.worth * thing.count.max(1)));
                }
                if own.weight > 0. {
                    ui.caption(format!("Weighs {}", plain(f64::from(own.weight) * f64::from(thing.count.max(1)))));
                }
            });
        }
    });
}

// ----------------------------------------------------------------------------------------------------------- in play

/// How much of the height of the window the quick places need at the lower edge now, for whatever else stands there:
/// `hud.lift(inventory::room(&self.world))` with `ui/hud`, in each step.
pub fn room(world: &World) -> f32 {
    let shut = player(world).filter(|(_, bag)| bag.open == Open::Shut);
    let Some((_, bag)) = shut.filter(|(_, bag)| bag.quick.iter().any(|name| !name.is_empty())) else { return 0. };
    (if bag.lasting.is_empty() { 78. } else { 112. }) / 720.
}

/// The quick places at the lower edge, what still works, and what has just come in. Call it in `ui`, while the bag is
/// shut: `inventory::bar(&self.world, ui, &mut wishes)`.
pub fn bar(world: &World, ui: &mut Ui, send: &mut Vec<Wish>) {
    let Some((_, bag)) = player(world).filter(|(_, bag)| bag.open == Open::Shut) else { return };
    let items = items(world);
    let on_pad = ui.device() == Device::Gamepad;
    ui.hud(|ui| {
        let last = bag.quick.iter().rposition(|name| !name.is_empty()).map_or(0, |last| (last + 1).max(5));
        ui.anchor(Anchor::Bottom).offset(0., 14.).gap(6).id("belt").row(|ui| {
            for number in 0..last {
                let name = bag.quick.get(number).map_or("", String::as_str);
                let own = item(&items, name);
                let is_worn = bag.wears_at(name).is_some();
                let there = bag.count(name) + u32::from(is_worn);
                let doing = bag.doing.as_ref().filter(|doing| doing.item == name && !name.is_empty());
                let part = doing.map(|doing| {
                    let long = own.used.as_ref().map_or(1., |used| used.seconds.max(0.05));
                    (doing.ticks as f32 / 60. / long).min(1.)
                });
                ui.selected(is_worn || on_pad && bag.chosen == number as u32).width(54).height(54);
                let slot = ui.slot(number as u64, |ui| {
                    if name.is_empty() {
                        return;
                    }
                    let strength = if there == 0 { 0.3 } else { 1. };
                    ui.anchor(Anchor::Center);
                    ui.canvas(48., 48., |canvas, size| {
                        icon(canvas, own, Rect2::new(Vec2::ZERO, size), strength);
                        if let Some(part) = part {
                            let high = size.y * (1. - part);
                            let left = Rect2::new(Vec2::ZERO, Vec2::new(size.x, high));
                            canvas.draw_rect(left, Color::new(0., 0., 0., 0.45), true, -1., false);
                        }
                    });
                    if there > 1 || !own.ammo.is_empty() {
                        count(ui, if own.ammo.is_empty() { there } else { bag.count(&own.ammo) });
                    }
                    ui.anchor(Anchor::TopLeft).offset(5., 1.).on_picture().stack(|ui| {
                        ui.strong().text_size(13).color(Color::WHITE).label((number + 1).to_string());
                    });
                });
                if slot.clicked() {
                    send.push(Wish::Quick(number as u32));
                }
            }
        });
        // Above the shots of `ui/hud` and the sign of `system/saves`.
        ui.anchor(Anchor::BottomRight).offset(18., 92.).gap(4).align(Align::End).id("told").column(|ui| {
            for told in &bag.told {
                let part = (f64::from(told.ticks) / 8.).min(1.) * (f64::from(200 - told.ticks.min(200)) / 30.).min(1.);
                let own = item(&items, &told.item);
                let (text, tone) = match told.no {
                    Some(no) => (no.text().to_owned(), Color::hex(0xffa090ff)),
                    None if told.count > 1 => (format!("{} x{}", name(&items, &told.item), told.count), Color::WHITE),
                    None => (name(&items, &told.item), Color::WHITE),
                };
                ui.gap(8).padding_xy(12, 4).radius(18).align(Align::Center);
                ui.background(Color::hex(0x120e0ab8).with_alpha(0.72 * part)).justify(Justify::End).row(|ui| {
                    ui.canvas(30., 30., |canvas, size| icon(canvas, own, Rect2::new(Vec2::ZERO, size), part as f32));
                    ui.strong().text_size(17).color(tone.with_alpha(part)).label(text);
                });
            }
        });
        ui.anchor(Anchor::Bottom).offset(0., 78.).gap(10).id("lasting").row(|ui| {
            for one in &bag.lasting {
                let own = item(&items, &one.item);
                ui.gap(3).align(Align::Center).row(|ui| {
                    ui.canvas(28., 28., |canvas, size| icon(canvas, own, Rect2::new(Vec2::ZERO, size), 1.));
                    ui.strong().text_size(15).label(format!("{}", one.left.ceil()));
                });
            }
        });
    });
}

/// Whether the player holds something that shoots, for a game in which the same button strikes and shoots.
pub fn shoots(world: &World) -> bool {
    let hand = player(world).and_then(|(_, bag)| bag.now.held.get("hand")?.entity);
    hand.is_some_and(|hand| world.component(hand, "gun").is_some())
}
